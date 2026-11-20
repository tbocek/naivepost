//! The time stepper (F3.13 S3): a linked box of an entry showing time ("20ms" under 100 ms, else "0.12s") and
//! − and + buttons. The rules are [`crate::ms_stepper`]'s; this is only their widget.
//!
//! ↑ and ↓ step it, and so does the scroll wheel — the wheel only while the field has the focus, so scrolling
//! the column past it does not change it. Typing commits after the forms' pause, or at once on Enter; a
//! half-typed value that does not read as time keeps the last good one. Every commit hands the new value to
//! `on_change`.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;

use crate::ms_stepper::{banded_down, banded_up, clamp, format_ms, parse_ms, scroll_steps};

/// A stepper whose typed text waits: its entry, and what settles the text.
type Waiting = (glib::WeakRef<gtk::Entry>, Rc<dyn Fn(bool)>);

thread_local! {
    /// Steppers whose typed text is still inside its pause: the entry, and what to do with the text — land it now
    /// (`true`) or forget it (`false`). Either way its timer then lands nothing.
    static WAITING: std::cell::RefCell<Vec<Waiting>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Take every waiting stepper inside `root` off the list (and any whose entry is gone).
fn take_waiting_under(root: &gtk::Widget) -> Vec<Rc<dyn Fn(bool)>> {
    WAITING.with(|waiting| {
        let mut taken = Vec::new();
        waiting
            .borrow_mut()
            .retain(|(entry, settle)| match entry.upgrade() {
                Some(entry) if entry.is_ancestor(root) => {
                    taken.push(settle.clone());
                    false
                }
                Some(_) => true,
                None => false,
            });
        taken
    })
}

/// F3.8 S5 (`a play press lands what is pending`): a time typed into any stepper under `root` and still inside its
/// pause lands now, as the pause would have landed it. Says whether one was waiting.
pub fn flush_under(root: &gtk::Widget) -> bool {
    let taken = take_waiting_under(root);
    for settle in &taken {
        settle(true);
    }
    !taken.is_empty()
}

/// F3.8 S5: forget the typed time of every stepper under `root` that is still inside its pause.
pub fn drop_under(root: &gtk::Widget) -> bool {
    let taken = take_waiting_under(root);
    for settle in &taken {
        settle(false);
    }
    !taken.is_empty()
}

/// An entry's own padding either side of its text, and room for the caret.
const FIELD_PADDING: i32 = 22;

/// The widest a short value shows, for the field's floor: three digits and the unit.
const FLOOR_TEXT: &str = "000ms";

/// Keep an entry as wide as the text in it, never narrower than [`FLOOR_TEXT`]: measured in pixels, because
/// GTK sizes a character as a digit and the "m" of "ms" is wider.
fn fit_to_text(entry: &gtk::Entry) {
    entry.set_width_chars(0);
    entry.set_max_width_chars(0);
    let fit = |entry: &gtk::Entry| {
        let width = |sample: &str| entry.create_pango_layout(Some(sample)).pixel_size().0;
        let wanted = width(entry.text().as_str()).max(width(FLOOR_TEXT)) + FIELD_PADDING;
        entry.set_size_request(wanted, -1);
    };
    fit(entry);
    entry.connect_changed(fit);
}

/// The stepper: `name` names the entry `<name>-entry` and the buttons `<name>-minus` and `<name>-plus`, so a
/// test or a reader finds them. `value` is whole milliseconds, held within `lower..=upper`.
pub fn ms_stepper(
    name: &str,
    value: i64,
    lower: i64,
    upper: i64,
    tooltip: &str,
    on_change: impl Fn(i64) + 'static,
) -> gtk::Box {
    let current = Rc::new(Cell::new(clamp(value, lower, upper)));
    let on_change: Rc<dyn Fn(i64)> = Rc::new(on_change);
    // Bumped by every keystroke, so only the timer of the last one acts: a debounce, not a write per character.
    let typed_generation = Rc::new(Cell::new(0u64));
    // Set while a step writes the text, so the write is not taken for typing.
    let writing = Rc::new(Cell::new(false));

    let entry = gtk::Entry::new();
    entry.set_widget_name(&format!("{name}-entry"));
    entry.set_text(&format_ms(current.get()));
    entry.set_tooltip_text(Some(&format!(
        "{tooltip}\n\u{2191} \u{2193} or scroll to step"
    )));
    entry.set_valign(gtk::Align::Center);
    EditableExt::set_alignment(&entry, 1.0);
    fit_to_text(&entry);

    // What the field says right now, for a step to start from: the typed text when it reads, the last good value
    // when it does not.
    let read = {
        let entry = entry.clone();
        let current = current.clone();
        move || {
            parse_ms(entry.text().as_str())
                .map(|typed| clamp(typed, lower, upper))
                .unwrap_or_else(|| current.get())
        }
    };
    let commit = {
        let entry = entry.clone();
        let current = current.clone();
        let on_change = on_change.clone();
        let writing = writing.clone();
        let typed_generation = typed_generation.clone();
        move |next: i64| {
            let next = clamp(next, lower, upper);
            current.set(next);
            // A pending typed commit is overtaken by this one.
            typed_generation.set(typed_generation.get() + 1);
            writing.set(true);
            entry.set_text(&format_ms(next));
            entry.set_position(-1);
            writing.set(false);
            on_change(next);
        }
    };

    // The typed text, landed: only a value that reads and lies in range lands; a half-typed one waits for more typing.
    let land_typed: Rc<dyn Fn()> = {
        let entry = entry.clone();
        let current = current.clone();
        let on_change = on_change.clone();
        Rc::new(move || {
            if let Some(typed) = parse_ms(entry.text().as_str()) {
                if clamp(typed, lower, upper) == typed && typed != current.get() {
                    current.set(typed);
                    on_change(typed);
                }
            }
        })
    };
    // What a play press (land) or ↶ (forget) does with text still inside its pause: either way the timer is overtaken.
    let settle_typed: Rc<dyn Fn(bool)> = {
        let typed_generation = typed_generation.clone();
        let land_typed = land_typed.clone();
        Rc::new(move |land: bool| {
            typed_generation.set(typed_generation.get() + 1);
            if land {
                land_typed();
            }
        })
    };
    {
        let writing = writing.clone();
        let typed_generation = typed_generation.clone();
        entry.connect_changed(move |entry| {
            if writing.get() {
                return;
            }
            let generation = typed_generation.get() + 1;
            typed_generation.set(generation);
            WAITING.with(|waiting| {
                let mut waiting = waiting.borrow_mut();
                let listed = waiting
                    .iter()
                    .any(|(listed, _)| listed.upgrade().as_ref() == Some(entry));
                if !listed {
                    waiting.push((entry.downgrade(), settle_typed.clone()));
                }
            });
            let entry = entry.clone();
            let typed_generation = typed_generation.clone();
            let land_typed = land_typed.clone();
            glib::timeout_add_local_once(
                std::time::Duration::from_millis(crate::fx_band::DEBOUNCE_MS as u64),
                move || {
                    if typed_generation.get() != generation {
                        return;
                    }
                    WAITING.with(|waiting| {
                        waiting
                            .borrow_mut()
                            .retain(|(listed, _)| listed.upgrade().as_ref() != Some(&entry))
                    });
                    land_typed();
                },
            );
        });
    }
    {
        let read = read.clone();
        let commit = commit.clone();
        entry.connect_activate(move |_| commit(read()));
    }

    // Captured before the text inside the entry sees them, which would take ↑ and ↓ as a request to move focus.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let read = read.clone();
        let commit = commit.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            use gtk::gdk::Key;
            if key == Key::Up || key == Key::KP_Up {
                commit(banded_up(read()));
                return glib::Propagation::Stop;
            }
            if key == Key::Down || key == Key::KP_Down {
                commit(banded_down(read()));
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }
    entry.add_controller(keys);

    // A touchpad scrolls in fractions of a notch; the fractions add up to whole steps.
    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    {
        let read = read.clone();
        let commit = commit.clone();
        let entry_for_focus = entry.clone();
        let carried = Cell::new(0.0);
        wheel.connect_scroll(move |_, _dx, dy| {
            if !entry_for_focus
                .state_flags()
                .contains(gtk::StateFlags::FOCUS_WITHIN)
            {
                // The column's scroll, not ours.
                return glib::Propagation::Proceed;
            }
            let (steps, left) = scroll_steps(carried.get(), dy);
            carried.set(left);
            for _ in 0..steps.unsigned_abs() {
                commit(if steps > 0 {
                    banded_up(read())
                } else {
                    banded_down(read())
                });
            }
            glib::Propagation::Stop
        });
    }
    entry.add_controller(wheel);

    let minus = gtk::Button::with_label("\u{2212}");
    minus.set_widget_name(&format!("{name}-minus"));
    minus.set_tooltip_text(Some(tooltip));
    {
        let read = read.clone();
        let commit = commit.clone();
        minus.connect_clicked(move |_| commit(banded_down(read())));
    }
    let plus = gtk::Button::with_label("+");
    plus.set_widget_name(&format!("{name}-plus"));
    plus.set_tooltip_text(Some(tooltip));
    plus.connect_clicked(move |_| commit(banded_up(read())));

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("linked");
    row.set_valign(gtk::Align::Center);
    row.set_widget_name(name);
    row.append(&entry);
    row.append(&minus);
    row.append(&plus);
    row
}
