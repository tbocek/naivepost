//! F3.8 S5 (`Forms are live`): the one door every effect form writes through. There is no Apply: each answer —
//! an entry after its pause, a toggle, a dropdown or a step at once — lands in the cut. A form opened on a placed
//! effect rewrites THAT record in place; a form opened for a new one creates the record on its first valid answer
//! and rewrites it from then on. The first write of a visit takes one Undo step through [`record_edit`]; every
//! later one rides on that step through [`amend_edit`] (the band drag's write-without-push), so one ↶ takes the
//! whole edit back. A refused answer writes nothing and says why inside the form, where the footer note stood.
//!
//! F2.12 S5 (2026-11-19): the Insert form writes through this door too. Its record is not one effect but whatever
//! its mode makes — a spliced card, pieces laid over the footage, a lane, an \u{25a8} Image overlay — so its answers
//! land the whole cut through [`land_placed`], with the same one-step-per-visit rule.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::cut_insert;
use crate::effect_rules;
use crate::fx_band;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

/// What the open form writes into.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Target {
    /// The form's kind as its widgets are named (`volume`, `audioshift`, …): an answer from another form's
    /// widgets never lands here.
    pub kind: String,
    /// Where the record sat when it was last seen; a hint only, the record itself is what is looked for.
    pub index: Option<usize>,
    /// The record as it stands in the cut: the one the form was opened on, then what the latest answer wrote.
    /// `None` for a new effect before its first valid answer.
    pub record: Option<cut::Fx>,
    /// The whole cut as this visit's latest write left it. While the page still shows exactly that, a further
    /// answer rides on the visit's Undo step; once anything else changed it (↶, a drag, a cut) the next answer
    /// takes a step of its own, so no write ever folds into a step that is not this form's.
    pub written: Option<cut::Cut>,
    /// The Insert form's record (F2.12 S5): where its file stands — segments, a lane or an overlay. `None` for an
    /// effect form, and for an insert none of whose answers has landed yet.
    pub placed: Option<cut_insert::Placement>,
    /// The Insert form's cut without its record, as the visit's latest write found it: while the page still shows
    /// `written`, the next answer is placed into this rather than into a cut the record was taken out of again.
    pub base: Option<cut::Cut>,
}

fn set(target: Option<Target>) {
    CUT_PAGE.with(
        |CutPage {
             form_target: cell, ..
         }| *cell.borrow_mut() = target,
    );
}

/// The open form's target, if an effect form is open. What a widget test reads.
pub fn target() -> Option<Target> {
    CUT_PAGE.with(
        |CutPage {
             form_target: cell, ..
         }| cell.borrow().clone(),
    )
}

/// A form of `kind` was drawn in `window`: it writes a NEW record until [`aim_at`] says otherwise. The visit's Undo
/// entry is not spent yet. One form at a time: an Insert form left standing goes, or its widgets would stay on screen
/// with nothing behind them (its answers land through this target, which is the new form's now).
///
/// An effect form of another kind goes too (first rewrite: it stayed on screen, and everything typed into it after
/// was lost without a word, as its answers looked for a target that was no longer its own). What it still had inside
/// its typing pause lands first, while the target is still that form's.
pub(crate) fn begin(window: &adw::ApplicationWindow, kind: &str) {
    if target().is_some_and(|target| target.kind != kind) {
        flush(window);
    }
    if kind != INSERT && crate::ui::window_insert::insert_open().is_some() {
        crate::ui::window_insert::drop_insert_form(window);
    }
    crate::ui::window_selection::close_effect_forms_but(window, kind);
    set(Some(Target {
        kind: kind.to_string(),
        ..Target::default()
    }));
    WINDOW_PAGE.with(
        |WindowPage {
             live_form: cell, ..
         }| *cell.borrow_mut() = fx_band::LiveForm::default(),
    );
}

/// The form just drawn was opened on the placed record at `index`: its answers rewrite that record in place.
pub(crate) fn aim_at(index: usize, record: &cut::Fx) {
    CUT_PAGE.with(
        |CutPage {
             form_target: cell, ..
         }| {
            if let Some(target) = cell.borrow_mut().as_mut() {
                target.index = Some(index);
                target.record = Some(record.clone());
            }
        },
    );
}

/// The Insert form just drawn was opened on the insert placed at `placed` (a click on its plate, ✎ Edit): its
/// answers take that one out and land in its place.
pub(crate) fn aim_at_placed(placed: cut_insert::Placement) {
    CUT_PAGE.with(
        |CutPage {
             form_target: cell, ..
         }| {
            if let Some(target) = cell.borrow_mut().as_mut() {
                target.placed = Some(placed);
            }
        },
    );
}

/// The Insert form's kind, as its widgets are named (`insert-form-footer`, `insert-field-*`).
pub const INSERT: &str = "insert";

/// The `kind` form closed: the record stays as last written. Another kind's target is left alone, so a press that
/// closes a form that was never open cannot cut the open one off from its record. Says whether this visit wrote.
pub(crate) fn end(kind: &str) -> bool {
    let Some(target) = target().filter(|target| target.kind == kind) else {
        return false;
    };
    set(None);
    target.written.is_some()
}

/// What a form kind is called in a sentence.
pub fn noun(kind: &str) -> &'static str {
    match kind {
        "zoom" => "zoom",
        "speed" => "speed",
        "text" => "caption",
        "svg" => "drawing",
        "volume" => "volume",
        "label" => "label",
        "audioshift" => "audio shift",
        INSERT => "insert",
        _ => "effect",
    }
}

/// The sentence a closing form leaves on the status line: ✕ and Esc share it, so the two closes cannot differ.
pub fn closed_words(kind: &str) -> String {
    let noun = noun(kind);
    match target().filter(|target| target.kind == kind) {
        Some(target) if target.written.is_some() => {
            format!("{noun} kept \u{2014} \u{21b6} Undo takes the whole edit back")
        }
        Some(target) if target.record.is_some() || target.placed.is_some() => {
            format!("{noun} form closed \u{2014} left as it was")
        }
        _ => format!("{noun} form closed \u{2014} nothing placed"),
    }
}

thread_local! {
    /// Set while the open form writes its own answer, so [`follow`] does not take that write for another hand's.
    static WRITING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// F3.8 S5: an edit that did not come from the open form (a drag or a nudge of the bar, a trim that slid it, ⌦ on
/// it) moved the form's record from `before` to `after`. The form follows it: re-drawn on the record where it now
/// stands, so its fields say the new start and length, or closed when the record is gone. First rewrite: the form
/// kept the old record, so its next answer found nothing at the old start and added a second copy there, or brought
/// a removed effect back.
pub(crate) fn follow(window: &adw::ApplicationWindow, before: &cut::Cut, after: &cut::Cut) {
    if WRITING.with(std::cell::Cell::get) {
        return;
    }
    let Some(target) = target().filter(|target| target.kind != INSERT) else {
        return;
    };
    let Some(record) = target.record.clone() else {
        return;
    };
    if after.fx.contains(&record) {
        return;
    }
    let Some(index) = locate(&before.fx, &target) else {
        return;
    };
    let moved = (after.fx.len() == before.fx.len())
        .then(|| after.fx.get(index))
        .flatten()
        .filter(|now| now.kind == record.kind)
        .cloned();
    match moved {
        Some(now) => {
            crate::ui::window_selection::open_effect_form(window, &now);
        }
        None => {
            if let Some(kind) = record.effect_kind() {
                crate::ui::window_selection::close_effect_form_of(window, kind);
            }
        }
    }
}

/// Where the target's record is in `fx` now, and whether it is there unchanged: the remembered index first, then
/// the same record anywhere, then a record of its kind at its start (moved by a drag or taken back by ↶).
fn locate(fx: &[cut::Fx], target: &Target) -> Option<usize> {
    let record = target.record.as_ref()?;
    if let Some(index) = target.index.filter(|&i| fx.get(i) == Some(record)) {
        return Some(index);
    }
    if let Some(index) = fx.iter().position(|effect| effect == record) {
        return Some(index);
    }
    effect_rules::find_by_value(fx, &record.kind, record.t)
}

/// Whether an answer from `window`'s form may land: only the app's newest window owns the cut a form writes into.
/// An answer still inside its typing pause when Open or New built another window lands nothing (first rewrite: it
/// landed in the new window's cut, through a target the new window's own form had not set yet, and the new form's
/// first answer then added a second copy).
fn answers_here(window: &adw::ApplicationWindow) -> bool {
    crate::ui::window_policy::built_window().is_none_or(|newest| &newest == window)
}

/// Land one valid answer of the `kind` form: `effect` replaces the target's record, or is added when the form has
/// none yet. `said` goes on the status line. Returns `false` when no form of that kind is open.
pub(crate) fn land(
    window: &adw::ApplicationWindow,
    kind: &str,
    effect: cut::Fx,
    said: &str,
) -> bool {
    if !answers_here(window) {
        return false;
    }
    let Some(mut target) = target().filter(|target| target.kind == kind) else {
        return false;
    };
    let mut cut_ = crate::ui::window_preview::newest_review_cut();
    let index = match locate(&cut_.fx, &target) {
        Some(index) if cut_.fx[index] == effect => {
            // The answer is what the record already says: nothing to write, and the Undo entry stays unspent.
            show_note(window, kind);
            say(window, said);
            return true;
        }
        Some(index) => {
            cut_.fx[index] = effect.clone();
            index
        }
        None => {
            cut_.fx.push(effect.clone());
            cut_.fx.len() - 1
        }
    };
    // A record in hand is found by kind and start; keep the hand on it when an answer moves its start.
    if let (Some(held), Some(before)) = (crate::ui::cut_hand::held_effect(), &target.record) {
        if held.kind == before.kind && held.t == before.t {
            crate::ui::set_held_effect(Some(effect.clone()));
        }
    }
    target.index = Some(index);
    target.record = Some(effect);
    write(window, target, &cut_, said);
    true
}

/// F2.12 S5 (2026-11-19): land one valid answer of the Insert form, whose record is whatever its mode makes. `next`
/// is the cut with the answer placed, `base` the same cut without it (what the visit's next answer is placed into
/// while the page still shows this write) and `placed` where the record now stands. The Undo rule is [`land`]'s: the
/// visit's first write takes ONE step, every later one rides on it. Returns `false` when no form of `kind` is open.
pub(crate) fn land_placed(
    window: &adw::ApplicationWindow,
    kind: &str,
    next: &cut::Cut,
    base: cut::Cut,
    placed: cut_insert::Placement,
    said: &str,
) -> bool {
    if !answers_here(window) {
        return false;
    }
    let Some(mut target) = target().filter(|target| target.kind == kind) else {
        return false;
    };
    target.base = Some(base);
    target.placed = Some(placed);
    if &crate::ui::window_preview::newest_review_cut() == next {
        // The answer is what the cut already says: nothing to write, and the Undo entry stays unspent.
        set(Some(target));
        show_note(window, kind);
        say(window, said);
        return true;
    }
    write(window, target, next, said);
    true
}

/// The write both landings share: one Undo step for the visit's first write (or the first after something else
/// moved the cut), an amend of it for every later one; then the page shows it and the note comes back.
fn write(window: &adw::ApplicationWindow, mut target: Target, cut_: &cut::Cut, said: &str) {
    let ours = target.written.as_ref() == Some(&crate::ui::window_preview::newest_review_cut());
    if !ours {
        // Something other than this form moved the cut since its last write (or it never wrote): the step it
        // spent is not the present one, so this answer takes its own.
        WINDOW_PAGE.with(
            |WindowPage {
                 live_form: cell, ..
             }| *cell.borrow_mut() = fx_band::LiveForm::default(),
        );
    }
    let pushes = crate::ui::live_form_answer_is_undo(window);
    WRITING.with(|cell| cell.set(true));
    if pushes {
        crate::ui::window::record_edit(window, cut_);
    } else {
        crate::ui::window_history_zoom::amend_edit(window, cut_);
    }
    WRITING.with(|cell| cell.set(false));
    target.written = Some(crate::ui::window_preview::newest_review_cut());
    let kind = target.kind.clone();
    set(Some(target));
    crate::ui::refresh_effects_lane(window);
    crate::ui::cut_view::repaint_page(window);
    show_note(window, &kind);
    say(window, said);
    if pushes {
        // One line per visit, not one per pause: the log keeps what changed, the status line the latest value.
        crate::ui::window_logs::log_line(said);
    }
}

/// A refused answer: nothing is written, the reason replaces the footer note inside the form (in the error
/// colour) and goes on the status line; the form stays open to be corrected.
pub(crate) fn refuse(window: &adw::ApplicationWindow, kind: &str, reason: &str) {
    if let Some(note) = footer(window, kind) {
        // Logged once per reason, not once per pause while the same wrong number stands.
        if note.text().as_str() != reason {
            crate::ui::window_logs::log_line(reason);
        }
        note.set_text(reason);
        note.remove_css_class("dim-label");
        note.add_css_class("error");
    }
    say(window, reason);
}

/// The form's footer: the note while answers land, the refusal while one does not.
fn footer(window: &adw::ApplicationWindow, kind: &str) -> Option<gtk::Label> {
    let content = window.content()?;
    crate::ui::window::find_widget_by_name(&content, &format!("{kind}-form-footer"))?
        .downcast::<gtk::Label>()
        .ok()
}

fn show_note(window: &adw::ApplicationWindow, kind: &str) {
    if let Some(note) = footer(window, kind) {
        note.set_text(fx_band::KEPT_AS_YOU_TYPE);
        note.remove_css_class("error");
        note.add_css_class("dim-label");
    }
}

fn say(window: &adw::ApplicationWindow, words: &str) {
    if let Some(status) = crate::ui::find_status(window.upcast_ref()) {
        status.set_text(words);
    }
}

/// Is the form's footer showing a refusal right now? What a widget test reads.
pub fn refusal_shown(window: &adw::ApplicationWindow, kind: &str) -> Option<String> {
    footer(window, kind)
        .filter(|note| note.has_css_class("error"))
        .map(|note| note.text().to_string())
}

/// Wire a dropdown so a pick lands at once.
pub(crate) fn on_pick(
    window: &adw::ApplicationWindow,
    drop: &gtk::DropDown,
    answer: fn(&adw::ApplicationWindow) -> String,
) {
    let win = window.clone();
    drop.connect_selected_notify(move |_| {
        let _ = answer(&win);
    });
}

/// F3.8 S5 (`a play press lands what is pending`): every answer typed into `window`'s open form and still inside
/// its pause — a field's ([`crate::ui::cut_form_buttons::flush_pending`]) and the stepper's
/// ([`crate::ui::ms_stepper::flush_under`]) — lands now, through this door, so what plays is what was typed. Every
/// way playback starts on the Cut page calls it first, and so does ↶ (the pending answer joins the visit's step,
/// which ↶ then takes back whole). Says whether anything was waiting.
pub fn flush(window: &adw::ApplicationWindow) -> bool {
    let fields = crate::ui::cut_form_buttons::flush_pending(window);
    let steppers = window
        .content()
        .is_some_and(|content| crate::ui::ms_stepper::flush_under(&content));
    fields || steppers
}

/// F3.8 S5: forget every answer of `window`'s forms still inside its pause, so nothing lands after the press that
/// called it (↷ Redo and ⟲ Revert: an answer landing after either would bring back what they walked away from).
pub fn drop_pending(window: &adw::ApplicationWindow) -> bool {
    let fields = crate::ui::cut_form_buttons::drop_pending(window);
    let steppers = window
        .content()
        .is_some_and(|content| crate::ui::ms_stepper::drop_under(&content));
    fields || steppers
}
