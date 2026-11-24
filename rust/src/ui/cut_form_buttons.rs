//! F3.8 S5: what every effect form — and the Insert form (F2.12 S4, 2026-11-19) — shares: no Apply and no Cancel
//! (2026-11-19: they are gone; every answer lands through [`crate::ui::cut_form_live`]), only the note under the
//! fields, "Kept as you type — ↶ Undo takes the whole edit back.", the debounce that lands a typed field after its
//! pause, and the Esc door.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut_speed;
use crate::fx_band;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window::{find_status, find_widget_by_name, selection};
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

/// The line, known only if this session ever placed one.
pub(crate) fn known_line() -> Option<f64> {
    let known = WINDOW_PAGE.with(
        |WindowPage {
             window_insert_place_known: cell,
             ..
         }| *cell.borrow(),
    ) == Some(true);
    known.then(crate::ui::cut_paste_line::paste_line)
}

/// The marked stretch; a band under every effect's floor for "marked" is not a band at all, exactly as F3.3 reads it.
pub(crate) fn marked_band() -> Option<(f64, f64)> {
    selection()
        .filter(|band| band.length() >= cut_speed::MIN_MARKED_SECONDS)
        .map(|band| (band.start, band.end))
}

/// Does `window` own the live form, as `owner` last drew it? Two windows both holding one would put an answer's write
/// into whichever tree the reader reached first.
pub(crate) fn owns_form(
    owner: &Option<adw::ApplicationWindow>,
    window: &adw::ApplicationWindow,
) -> bool {
    owner
        .as_ref()
        .map(|w| w.as_ptr() == window.as_ptr())
        .unwrap_or(false)
}

/// Esc goes to `press`, wired after `set_content` like every other control. It claims the key only when `press`
/// answers; otherwise the key travels on.
pub(crate) fn wire_esc(
    window: &adw::ApplicationWindow,
    press: fn(&adw::ApplicationWindow) -> Option<String>,
) {
    let controller = gtk::EventControllerKey::new();
    let win = window.clone();
    controller.connect_key_pressed(move |_ctrl, key, _code, _mods| {
        if key != gtk::gdk::Key::Escape {
            return glib::Propagation::Proceed;
        }
        match press(&win) {
            Some(said) => {
                if let Some(status_line) = find_status(win.upcast_ref()) {
                    status_line.set_text(&said);
                }
                glib::Propagation::Stop
            }
            None => glib::Propagation::Proceed,
        }
    });
    window.add_controller(controller);
}

/// F3.8 S5: every `<kind>-field-*` entry (and the caption's words box) lands through `commit` after the pause
/// ([`fx_band::DEBOUNCE_MS`]) — a burst of keystrokes is ONE answer, and that answer writes the cut.
pub fn wire_live_fields(
    window: &adw::ApplicationWindow,
    kind: &str,
    commit: impl Fn(&adw::ApplicationWindow) + Clone + 'static,
) {
    let Some(content) = window.content() else {
        return;
    };
    let prefix = format!("{kind}-field-");
    for name in entry_names_under(&content, &prefix) {
        let Some(widget) = find_widget_by_name(&content, &name) else {
            continue;
        };
        let typed = debounced(window, kind, commit.clone());
        if let Some(entry) = widget.downcast_ref::<gtk::Entry>() {
            entry.connect_changed(move |_| typed());
        } else if let Some(view) = widget.downcast_ref::<gtk::TextView>() {
            view.buffer().connect_changed(move |_| typed());
        }
    }
}

/// F3.8 S5: one more entry of the `kind` form that lands through `commit` after the same pause, sharing the form's
/// one pending answer — for an entry not named `<kind>-field-*` (the Insert form's `insert-seconds`, F2.12 S4).
pub fn wire_live_entry(
    window: &adw::ApplicationWindow,
    kind: &str,
    entry: &gtk::Entry,
    commit: impl Fn(&adw::ApplicationWindow) + Clone + 'static,
) {
    let typed = debounced(window, kind, commit);
    entry.connect_changed(move |_| typed());
}

thread_local! {
    /// F3.8 S5: the commit each waiting pause will run, by the same `<kind>@<window>` key as `form_stamps`, so a play
    /// press can land it now ([`flush_pending`]) and ↶ can take it with the edit ([`drop_pending`]).
    static WAITING: std::cell::RefCell<std::collections::HashMap<String, std::rc::Rc<dyn Fn()>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// The keys of `window`'s pauses that are still waiting, each marked as no longer waiting (so its timer lands
/// nothing), with the commit it would have run.
fn take_waiting(window: &adw::ApplicationWindow) -> Vec<std::rc::Rc<dyn Fn()>> {
    let suffix = format!("@{:p}", window.as_ptr());
    let keys: Vec<String> = CUT_PAGE.with(
        |CutPage {
             form_stamps: cell, ..
         }| {
            cell.borrow_mut()
                .iter_mut()
                .filter(|(key, slot)| key.ends_with(&suffix) && slot.1)
                .map(|(key, slot)| {
                    slot.1 = false;
                    key.clone()
                })
                .collect()
        },
    );
    WAITING.with(|waiting| {
        let mut waiting = waiting.borrow_mut();
        keys.iter().filter_map(|key| waiting.remove(key)).collect()
    })
}

/// F3.8 S5 (`a play press lands what is pending`): every typed field of `window`'s forms still inside its pause
/// lands NOW, as its pause would have landed it, and its timer then lands nothing. Says whether any did.
pub fn flush_pending(window: &adw::ApplicationWindow) -> bool {
    let waiting = take_waiting(window);
    for commit in &waiting {
        commit();
    }
    !waiting.is_empty()
}

/// F3.8 S5: forget `window`'s waiting pauses without landing them; their timers land nothing.
pub fn drop_pending(window: &adw::ApplicationWindow) -> bool {
    !take_waiting(window).is_empty()
}

/// One keystroke's worth of the debounce: restamp, and arm the timer unless one is already waiting.
fn debounced(
    window: &adw::ApplicationWindow,
    kind: &str,
    commit: impl Fn(&adw::ApplicationWindow) + Clone + 'static,
) -> impl Fn() + 'static {
    // One pause per form kind AND window: a timer still waiting for another window's form must not swallow
    // this window's keystrokes and then fire into the other window's form.
    let stamp_key = format!("{kind}@{:p}", window.as_ptr());
    let fire = window.clone();
    move || {
        // What this pause will land, kept where a play press or ↶ can reach it before the pause runs out.
        let now_win = fire.clone();
        let now_commit = commit.clone();
        WAITING.with(|waiting| {
            waiting.borrow_mut().insert(
                stamp_key.clone(),
                std::rc::Rc::new(move || now_commit(&now_win)) as std::rc::Rc<dyn Fn()>,
            )
        });
        let pending = CUT_PAGE.with(
            |CutPage {
                 form_stamps: cell, ..
             }| {
                let mut map = cell.borrow_mut();
                let slot = map
                    .entry(stamp_key.clone())
                    .or_insert((std::time::Instant::now(), false));
                // Restamp first: the timer, when it fires, measures the PAUSE since the most recent keystroke.
                slot.0 = std::time::Instant::now();
                std::mem::replace(&mut slot.1, true)
            },
        );
        if pending {
            // A timer is already on its way; the restamp above is all the restart it needs — that is the whole
            // difference between a debounce and a per-character write.
            return;
        }
        let fired_key = stamp_key.clone();
        let fired_win = fire.clone();
        let on_fired = commit.clone();
        glib::timeout_add_local(
            std::time::Duration::from_millis(fx_band::DEBOUNCE_MS as u64),
            move || {
                // A play press landed this pause already, or ↶ dropped it: nothing is waiting any more.
                let still_waiting = CUT_PAGE.with(
                    |CutPage {
                         form_stamps: cell, ..
                     }| {
                        cell.borrow().get(&fired_key).is_some_and(|slot| slot.1)
                    },
                );
                if !still_waiting {
                    return glib::ControlFlow::Break;
                }
                let elapsed_ms = CUT_PAGE.with(
                    |CutPage {
                         form_stamps: cell, ..
                     }| {
                        cell.borrow()
                            .get(&fired_key)
                            .map(|(since, _)| since.elapsed().as_secs_f64() * 1000.0)
                            .unwrap_or(fx_band::DEBOUNCE_MS)
                    },
                );
                // The gate itself, not a guess: a keystroke that arrived during the wait pushes the stamp forward,
                // so `keystroke_lands` says no and the timer waits one more pause.
                if !fx_band::keystroke_lands(elapsed_ms, fx_band::DEBOUNCE_MS) {
                    return glib::ControlFlow::Continue;
                }
                CUT_PAGE.with(
                    |CutPage {
                         form_stamps: cell, ..
                     }| {
                        if let Some(slot) = cell.borrow_mut().get_mut(&fired_key) {
                            slot.1 = false;
                        }
                    },
                );
                WAITING.with(|waiting| waiting.borrow_mut().remove(&fired_key));
                on_fired(&fired_win);
                glib::ControlFlow::Break
            },
        );
    }
}

/// The names of every `gtk::Entry` (or `gtk::TextView`) under `root` whose widget name starts with `prefix` — the
/// form's own typed fields, found by the naming rule the forms already keep rather than a hand-written list per kind.
pub(crate) fn entry_names_under(root: &gtk::Widget, prefix: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(widget) = stack.pop() {
        let name = widget.widget_name().to_string();
        // An entry that carries a `<kind>-field-` name is one of the form's number fields; anything else with that
        // prefix (a label, a dropdown) is not this timer's business.
        let typed = widget.downcast_ref::<gtk::Entry>().is_some()
            || widget.downcast_ref::<gtk::TextView>().is_some();
        if name.starts_with(prefix) && typed {
            found.push(name);
        }
        if let Some(child) = widget.first_child() {
            let mut cursor = child;
            loop {
                stack.push(cursor.clone());
                match cursor.next_sibling() {
                    Some(next) => cursor = next,
                    None => break,
                }
            }
        }
    }
    found
}

/// The note S5 puts under the fields, as one label with the form's own name. A refused answer takes its place
/// until the next answer lands ([`crate::ui::cut_form_live::refuse`]).
pub fn form_note(kind: &str) -> gtk::Label {
    let note = gtk::Label::new(Some(crate::fx_band::KEPT_AS_YOU_TYPE));
    note.set_xalign(0.0);
    note.add_css_class("dim-label");
    note.set_widget_name(&format!("{kind}-form-footer"));
    note
}
