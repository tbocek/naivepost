//! F2.11 what the session filmed, and its folds drawn as buttons — the page half of the flow.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut::Cut;
use crate::cut_fold;
use crate::cut_screen;
use crate::ui::cut_cameras::refresh_camera_rows;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window::{
    self as window, find_status, find_widget_by_name, newest_review_cut, record_edit,
    seed_review_cut,
};

pub fn page_recordings() -> Vec<crate::timeline::Recording> {
    CUT_PAGE.with(
        |CutPage {
             session_recordings: slots,
             ..
         }| {
            slots
                .borrow()
                .last()
                .map(|slot| slot.borrow().clone())
                .unwrap_or_default()
        },
    )
}

/// A worker's own copy of the page's recordings: [`page_recordings`] reads a thread-local that is empty on any other
/// thread. Only the slot: nothing is repainted from a worker.
pub(crate) fn hold_on_this_thread(recordings: Vec<crate::timeline::Recording>) {
    CUT_PAGE.with(
        |CutPage {
             session_recordings: slots,
             ..
         }| slots.borrow_mut().push(Rc::new(RefCell::new(recordings))),
    );
}

pub fn set_session_recordings(recordings: &[crate::timeline::Recording]) {
    // Spans handed in carry no clip placement; a caller that laid them out says so after (`laid_with`).
    crate::ui::cut_clip_place::laid_with(&std::collections::BTreeMap::new());
    let held = CUT_PAGE.with(
        |CutPage {
             session_recordings: slots,
             ..
         }| slots.borrow().last().cloned(),
    );
    match held {
        Some(slot) => *slot.borrow_mut() = recordings.to_vec(),
        None => CUT_PAGE.with(
            |CutPage {
                 session_recordings: slots,
                 ..
             }| {
                slots
                    .borrow_mut()
                    .push(Rc::new(RefCell::new(recordings.to_vec())))
            },
        ),
    }
    // The borrow ends before the push, or the `None` arm's `borrow_mut` panics "already borrowed".
    let declared = CUT_PAGE.with(
        |CutPage {
             session_declared: flags,
             ..
         }| {
            flags.borrow().last().map(|flag| {
                flag.set(true);
            })
        },
    );
    if declared.is_none() {
        CUT_PAGE.with(
            |CutPage {
                 session_declared: flags,
                 ..
             }| flags.borrow_mut().push(std::cell::Cell::new(true)),
        );
    }
    crate::ui::narrate_picture::repaint_landed();
    crate::ui::narrate_page::recordings_landed();
}

/// Moved where the cut on screen places its clips (`cut_clip_place::follow`); the session is neither declared nor
/// undeclared by it.
pub(crate) fn move_session_recordings(recordings: &[crate::timeline::Recording]) {
    let held = CUT_PAGE.with(
        |CutPage {
             session_recordings: slots,
             ..
         }| slots.borrow().last().cloned(),
    );
    if let Some(slot) = held {
        *slot.borrow_mut() = recordings.to_vec();
    }
    crate::ui::narrate_picture::repaint_landed();
    crate::ui::narrate_page::recordings_landed();
}

pub(crate) fn push_session_recordings(recordings: Vec<crate::timeline::Recording>) {
    crate::ui::cut_clip_place::laid_with(&std::collections::BTreeMap::new());
    CUT_PAGE.with(
        |CutPage {
             session_recordings: slots,
             ..
         }| {
            slots.borrow_mut().push(Rc::new(RefCell::new(recordings)));
        },
    );
    CUT_PAGE.with(
        |CutPage {
             session_declared: flags,
             ..
         }| flags.borrow_mut().push(std::cell::Cell::new(false)),
    );
}

pub(crate) fn session_declared() -> bool {
    CUT_PAGE
        .with(
            |CutPage {
                 session_declared: flags,
                 ..
             }| flags.borrow().last().map(|flag| flag.get()),
        )
        .unwrap_or(false)
}

const FOLD_GLYPH: &str = "\u{2212}";
const UNFOLD_GLYPH: &str = "+";
pub(crate) const CROSS_GLYPH: &str = "\u{2715}";

pub fn fold_badges_box(window: &adw::ApplicationWindow) -> Option<gtk::Box> {
    let content = window.content()?;
    find_widget_by_name(&content, "fold-all-holder")?
        .downcast()
        .ok()
}

pub fn folded_gap_at(index: usize) -> Option<(f64, f64)> {
    CUT_PAGE.with(
        |CutPage {
             fold_tables: slots, ..
         }| {
            slots
                .borrow()
                .last()
                .and_then(|table| table.borrow().get(index).copied())
        },
    )
}

pub fn fold_gaps() -> Vec<(f64, f64)> {
    CUT_PAGE.with(
        |CutPage {
             fold_tables: slots, ..
         }| {
            slots
                .borrow()
                .last()
                .map(|t| t.borrow().clone())
                .unwrap_or_default()
        },
    )
}

/// Scoped to this window: a closed window's tree lives on, and a name search from the window can land in it.
pub fn fold_overlay(window: &adw::ApplicationWindow) -> Option<gtk::Box> {
    let content = window.content()?;
    find_widget_by_name(&content, "fold-badges")?
        .downcast()
        .ok()
}

/// The filmed runs cut at this cut's folds, at the band's zoom, after the gutter: badge x and painted x both ask it.
pub fn band_fold_span(cut_: &Cut) -> crate::timeline::Span {
    crate::timeline::Span::new(
        crate::timeline::cells(
            &crate::timeline::filmed_runs(&page_recordings()),
            &cut_.folds,
        ),
        // The badge row shares the strip's fixed geometry (`strip_pps`, as F2.8's press uses), not `cut_view::pps`,
        // which cannot be measured before the band is mapped.
        window::strip_pps(),
        cut_screen::GUTTER_PX,
    )
}

pub fn refresh_fold_badges(window: &adw::ApplicationWindow) {
    // Two holders: the gutter box keeps only `fold-all-button` (§B), the band's overlay the per-gap badges.
    let holder = fold_badges_box(window);
    let Some(band) = fold_overlay(window) else {
        return;
    };
    let cut_ = newest_review_cut();
    let recordings = page_recordings();
    let runs = crate::timeline::filmed_runs(&recordings);
    let span = band_fold_span(&cut_);
    let shown = cut_fold::badges(&cut_.folds, &runs, &cut_.segs, &span);
    remember_fold_gaps(shown.iter().map(|badge| badge.gap).collect());

    // A gap that moved off, shrank under `FOLD_MIN_PX` or was removed must not keep a live button at its old x.
    let mut stale: Vec<gtk::Widget> = Vec::new();
    if let Some(gutter) = holder.as_ref() {
        stale.extend(
            gutter
                .observe_children()
                .iter::<glib::Object>()
                .flatten()
                .filter_map(|child| child.downcast::<gtk::Widget>().ok())
                .filter(|child| child.widget_name().starts_with("fold-button-")),
        );
    }
    stale.extend(
        band.observe_children()
            .iter::<glib::Object>()
            .flatten()
            .filter_map(|child| child.downcast::<gtk::Widget>().ok())
            .filter(|child| child.widget_name().starts_with("fold-button-")),
    );
    for old in stale {
        if let Some(parent) = old
            .parent()
            .and_then(|node| node.downcast::<gtk::Box>().ok())
        {
            parent.remove(&old);
        }
    }
    for (index, badge) in shown.iter().enumerate() {
        let button = gtk::Button::new();
        button.set_widget_name(&format!("fold-button-{}", index + 1));
        button.set_label(match badge.folded {
            true => UNFOLD_GLYPH,
            false => FOLD_GLYPH,
        });
        button.set_tooltip_text(Some(&format!(
            "{} {}",
            if badge.folded { "unfold" } else { "fold" },
            cut_fold::fold_status(badge.gap)
                .replace("folded ", "")
                .as_str()
        )));
        button.set_halign(gtk::Align::Start);
        button.set_valign(gtk::Align::Start);
        button.set_margin_start(badge.x.round() as i32);
        // §B puts the badges in the selection band, pinned to the band's top, so the ruler's height is paid here.
        button.set_margin_top(crate::cut_trim::RULER_H as i32 + 1);
        let win = window.clone();
        button.connect_clicked(move |_| {
            press_fold_gap(&win, index);
        });
        band.append(&button);
    }
}

fn remember_fold_gaps(gaps: Vec<(f64, f64)>) {
    CUT_PAGE.with(
        |CutPage {
             fold_tables: slots, ..
         }| {
            let held = slots.borrow().last().cloned();
            match held {
                Some(table) => *table.borrow_mut() = gaps,
                None => slots.borrow_mut().push(Rc::new(RefCell::new(gaps))),
            }
        },
    );
}

/// F2.11 S1: saves the cut afterwards, because a fold is a view but is kept in `cut.json`.
#[expect(
    clippy::question_mark,
    reason = "no badge at that index means nothing to fold, and no status line"
)]
pub fn press_fold_gap(window: &adw::ApplicationWindow, index: usize) -> Option<String> {
    let Some(gap) = folded_gap_at(index) else {
        return None;
    };
    press_fold_at(window, gap)
}

pub fn press_fold_at(window: &adw::ApplicationWindow, gap: (f64, f64)) -> Option<String> {
    let mut cut_ = newest_review_cut();
    let said = cut_fold::toggle_fold(&mut cut_, gap);
    seed_review_cut(&cut_);
    save_folds(&cut_);
    refresh_fold_badges(window);
    if let Some(status) = find_status(window.upcast_ref()) {
        status.set_text(&said);
    }
    Some(said)
}

pub fn unfold_fold_for_playback(window: &adw::ApplicationWindow, index: usize) -> Option<String> {
    let mut cut_ = newest_review_cut();
    let [start, _] = *cut_.folds.get(index)?;
    cut_.folds.remove(index);
    seed_review_cut(&cut_);
    save_folds(&cut_);
    refresh_fold_badges(window);
    // §B's sentence for this event is preview's wording: the person was watching, not folding.
    Some(crate::preview::unfolded_status(start))
}

/// F2.11 S1: the gutter badge folds/unfolds all; `cut_fold::fold_all` answers which way it went.
pub fn press_fold_all(window: &adw::ApplicationWindow) -> String {
    let cut_now = newest_review_cut();
    let recordings = page_recordings();
    let runs = crate::timeline::filmed_runs(&recordings);
    let gaps = cut_fold::dropped_gaps(&runs, &cut_now.segs);
    let segs = cut_now.segs.clone();
    let mut cut_ = cut_now;
    let said = cut_fold::fold_all(&mut cut_, &gaps, &runs, &segs);
    seed_review_cut(&cut_);
    save_folds(&cut_);
    refresh_fold_badges(window);
    if let Some(status) = find_status(window.upcast_ref()) {
        status.set_text(&said);
    }
    said
}

pub fn save_folds(cut_: &Cut) {
    crate::ui::window_logs::save_cut_or_say(cut_);
}

pub fn press_row_cross(window: &adw::ApplicationWindow, row: usize) -> Option<String> {
    let cut_ = newest_review_cut();
    // The same spans the row list colours with, so "is this row empty?" has one answer.
    let recordings = crate::ui::cut_cameras::row_spans(&cut_);
    let placed = crate::timeline::rows_for(&recordings, &cut_);
    let mut cut_ = cut_;
    let said = cut_fold::kill_row(&mut cut_, row, &recordings, &placed)?;
    record_edit(window, &cut_);
    save_folds(&cut_);
    refresh_camera_rows(window);
    refresh_fold_badges(window);
    if let Some(status) = find_status(window.upcast_ref()) {
        status.set_text(&said);
    }
    Some(said)
}

pub(crate) fn sync_page_folds(cut: &mut crate::cut::Cut) {
    let mut spans = page_recordings();
    spans.extend(crate::timeline::kept_footage_recordings(cut));
    let runs = crate::timeline::filmed_runs(&spans);
    crate::cut_fold::sync_folds(cut, &runs);
}
