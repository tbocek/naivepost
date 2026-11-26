//! F3.8 S5 `Forms are live`: the one door every effect form (and the F2.12 S5 Insert form) writes through. A
//! visit's first write takes one Undo step ([`record_edit`]); later ones amend it ([`amend_edit`]).

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::cut_insert;
use crate::effect_rules;
use crate::fx_band;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Target {
    /// The form's kind as its widgets are named (`volume`, `audioshift`, …).
    pub kind: String,
    /// A hint only: the record itself is what is looked for.
    pub index: Option<usize>,
    /// `None` for a new effect before its first valid answer.
    pub record: Option<cut::Fx>,
    /// The cut as this visit last wrote it; once anything else changed the page, the next answer takes its own step.
    pub written: Option<cut::Cut>,
    /// The Insert form's record (F2.12 S5); `None` for an effect form or before an insert's first answer lands.
    pub placed: Option<cut_insert::Placement>,
    /// The Insert form's cut without its record, which the next answer is placed into.
    pub base: Option<cut::Cut>,
}

fn set(target: Option<Target>) {
    CUT_PAGE.with(
        |CutPage {
             form_target: cell, ..
         }| *cell.borrow_mut() = target,
    );
}

pub fn target() -> Option<Target> {
    CUT_PAGE.with(
        |CutPage {
             form_target: cell, ..
         }| cell.borrow().clone(),
    )
}

/// A NEW record until [`aim_at`] says otherwise. One form at a time: any other open form goes, its pending
/// typing landing first while the target is still its own.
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

pub const INSERT: &str = "insert";

/// The record stays as last written; another kind's target is left alone. Says whether this visit wrote.
pub(crate) fn end(kind: &str) -> bool {
    let Some(target) = target().filter(|target| target.kind == kind) else {
        return false;
    };
    set(None);
    target.written.is_some()
}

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

/// ✕ and Esc share it, so the two closes cannot differ.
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
    /// Set while the open form writes its own answer, so [`follow`] does not take it for another hand's.
    static WRITING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// F3.8 S5: an edit from elsewhere (drag, nudge, trim, ⌦) moved the form's record; the form re-draws on it, or
/// closes when it is gone, so its next answer cannot write a second copy.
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

/// The remembered index first, then the same record anywhere, then one of its kind at its start.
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

/// Only the app's newest window owns the cut a form writes into; a late answer from an older window lands nothing.
fn answers_here(window: &adw::ApplicationWindow) -> bool {
    crate::ui::window_policy::built_window().is_none_or(|newest| &newest == window)
}

/// `effect` replaces the target's record, or is added when there is none yet. `false` when no such form is open.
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
            // Unchanged: nothing to write, the Undo entry stays unspent.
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
    // A held record is found by kind and start; keep the hand on it when an answer moves its start.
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

/// F2.12 S5: an Insert answer. `base` is `next` without it (what the next answer is placed into); the Undo rule
/// is [`land`]'s. `false` when no form of `kind` is open.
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
        // Unchanged: nothing to write, the Undo entry stays unspent.
        set(Some(target));
        show_note(window, kind);
        say(window, said);
        return true;
    }
    write(window, target, next, said);
    true
}

fn write(window: &adw::ApplicationWindow, mut target: Target, cut_: &cut::Cut, said: &str) {
    let ours = target.written.as_ref() == Some(&crate::ui::window_preview::newest_review_cut());
    if !ours {
        // Something else moved the cut since this form's last write (or it never wrote): take a step of its own.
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
        // One line per visit, not per pause.
        crate::ui::window_logs::log_line(said);
    }
}

/// Nothing is written; the reason replaces the footer note (error colour) and the form stays open.
pub(crate) fn refuse(window: &adw::ApplicationWindow, kind: &str, reason: &str) {
    if let Some(note) = footer(window, kind) {
        // Logged once per reason, not once per pause.
        if note.text().as_str() != reason {
            crate::ui::window_logs::log_line(reason);
        }
        note.set_text(reason);
        note.remove_css_class("dim-label");
        note.add_css_class("error");
    }
    say(window, reason);
}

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

pub fn refusal_shown(window: &adw::ApplicationWindow, kind: &str) -> Option<String> {
    footer(window, kind)
        .filter(|note| note.has_css_class("error"))
        .map(|note| note.text().to_string())
}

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

/// F3.8 S5: land every answer still inside its pause (fields and stepper), so what plays is what was typed;
/// every play start and ↶ call it first. Says whether anything was waiting.
pub fn flush(window: &adw::ApplicationWindow) -> bool {
    let fields = crate::ui::cut_form_buttons::flush_pending(window);
    let steppers = window
        .content()
        .is_some_and(|content| crate::ui::ms_stepper::flush_under(&content));
    fields || steppers
}

/// F3.8 S5: forget pending answers, so nothing lands after ↷ Redo or ⟲ Revert.
pub fn drop_pending(window: &adw::ApplicationWindow) -> bool {
    let fields = crate::ui::cut_form_buttons::drop_pending(window);
    let steppers = window
        .content()
        .is_some_and(|content| crate::ui::ms_stepper::drop_under(&content));
    fields || steppers
}
