//! F2.8 S1 — the Cut page's trim press: what gets persisted and pushed to history, and the live re-seek.

use crate::cut::Cut;
use crate::cut_trim;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window;
use adw::prelude::*;

/// One lane row: short, it carries a plate, not pictures.
pub const LANE_H: f64 = 18.0;
pub const WAVE_H: f64 = 18.0;

pub const STRIP_H: f64 = cut_trim::RULER_H + cut_trim::BAR_H + LANE_H + WAVE_H;

/// [`paint_laid_pieces`] with the caller's bar geometry (`plate_from_top` is the bar's height).
pub fn paint_laid_pieces_in(
    cr: &cairo::Context,
    w: f64,
    cut_: &Cut,
    pps: f64,
    top: f64,
    plate_from_top: f64,
) {
    for seg in cut_.segs.iter().filter(|seg| !seg.lane.is_empty()) {
        let x = seg.s.max(0.0) * pps;
        if x > w {
            continue;
        }
        let wide = ((seg.e - seg.s).max(0.0) * pps).min((w - x).max(0.0));
        if wide <= 0.0 {
            continue;
        }
        cr.set_source_rgba(0.15, 0.32, 0.66, 0.85);
        cr.rectangle(x, top + plate_from_top - 7.0, wide, 6.0);
        let _ = cr.fill();
        if wide < 34.0 {
            continue;
        }
        cr.set_source_rgb(0.98, 0.98, 1.0);
        cr.set_font_size(8.0);
        cr.move_to(x + 2.0, top + plate_from_top - 9.0);
        let _ = cr.show_text(&seg.lane);
    }
}

/// F2.8 S1: the trim's release; the drag only updates state, this writes `cut.json`.
pub fn end_release() {
    // The gesture ends here, so the write below is the first the hold allows.
    crate::cut_save::end_gesture();
    window::save_insert_cut(&window::newest_review_cut());
    land_trim(&window::main_window());
}

/// S1 on release: a neighbour within a frame joins and effects are clamped (mid-drag a join loses the far side).
pub fn land_trim(window: &adw::ApplicationWindow) {
    let Some((index, border)) = CUT_PAGE.with(|page| page.trimmed.take()) else {
        return;
    };
    let mut cut_ = window::newest_review_cut();
    if let Some(held) = cut_trim::merge_at_border(&mut cut_.segs, index, border) {
        crate::ui::window_history_zoom::amend_edit(window, &cut_);
        if let (Some(seg), Some(status)) = (
            cut_.segs.get(held),
            window::find_status(window.upcast_ref()),
        ) {
            status.set_text(&cut_trim::joined_status(seg.s, seg.e));
        }
        crate::ui::cut_folds::refresh_fold_badges(window);
    }
    window::clamp_effects_to_cut(window);
}

/// How far before an end edge a paused picture is shown: inside the last kept frame, not the first cut one.
pub const END_PICTURE_LEAD_S: f64 = 0.01;

/// F2.8 S1: the picture follows the dragged edge. `false` when the scene is gone or nothing could be shown.
pub fn scrub_edge(index: usize, border: cut_trim::Border) -> bool {
    let Some(seg) = crate::ui::window::newest_review_cut()
        .segs
        .get(index)
        .cloned()
    else {
        return false;
    };
    let shown = match border {
        cut_trim::Border::Start => seg.s,
        cut_trim::Border::End if crate::ui::window::preview_player().transport.playing => seg.e,
        cut_trim::Border::End => (seg.e - END_PICTURE_LEAD_S).max(seg.s),
    };
    scrub_picture(shown)
}

/// F2.8 S1: a running preview is re-sought; a paused one gets the red line and that second's still. The release
/// calls this too, so the last edge reaches the picture despite the [`crate::cut_trim::SCRUB_MS`] throttle.
pub fn scrub_picture(at_secs: f64) -> bool {
    let Some(window) = crate::ui::window_policy::built_window() else {
        return false;
    };
    if !crate::ui::window::preview_player().transport.playing {
        crate::ui::window_line_step::move_line_and_save(
            &window,
            crate::cut_line::LinePos { t: at_secs },
            crate::ui::window_line_step::now_ms(),
        );
        crate::ui::cut_picture::note_line_moved(&window, at_secs);
        return true;
    }
    if crate::play_built_in::file().is_none() {
        return false;
    }
    crate::ui::cut_record_play::follow_in_video(&window, at_secs)
}

/// `first`: this move is the hold's first, the only one that spends an Undo step (§7), so one ↶ takes a whole drag.
pub fn press_border_move(
    window: &adw::ApplicationWindow,
    index: usize,
    border: cut_trim::Border,
    to: f64,
    first: bool,
) -> f64 {
    let mut cut_ = crate::ui::window::newest_review_cut();
    // An insert has no clip border (rule 8): its edges resize it through `cut_insert_edge`, here it changes nothing.
    if let Some(card) = cut_.segs.get(index).filter(|seg| !cut_trim::trimmable(seg)) {
        return match border {
            cut_trim::Border::Start => card.s,
            cut_trim::Border::End => card.e,
        };
    }
    let (rec_start, rec_end) = cut_
        .segs
        .get(index)
        .map_or((0.0, window::TRACK_REC_END), |seg| {
            crate::ui::window_trim_strip::clip_wall(seg.s, seg.e)
        });
    let clamped = cut_trim::clamp_edge(&cut_.segs, index, border, to, rec_start, rec_end);
    match border {
        cut_trim::Border::Start => {
            if let Some(seg) = cut_.segs.get_mut(index) {
                seg.s = clamped;
            }
        }
        cut_trim::Border::End => {
            if let Some(seg) = cut_.segs.get_mut(index) {
                seg.e = clamped;
            }
        }
    }
    CUT_PAGE.with(|CutPage { trimmed: held, .. }| held.set(Some((index, border))));
    let status = cut_
        .segs
        .get(index)
        .map(|seg| cut_trim::trim_status(index + 1, seg.s, seg.e))
        .unwrap_or_default();
    if crate::cut_rules::picking_up_edits(first) {
        window::record_edit(window, &cut_);
    } else {
        crate::ui::window_history_zoom::amend_edit(window, &cut_);
    }
    // A playing picture follows the edge at the second the cut holds (a clamp may stop short of the pointer); a
    // paused one is moved by the drag's callers, as a nudge never moves the line (F2.4 S2).
    if crate::ui::window::preview_player().transport.playing {
        scrub_edge(index, border);
    }
    if !status.is_empty() {
        if let Some(status_line) = window::find_status(window.upcast_ref()) {
            status_line.set_text(&status);
        }
    }
    clamped
}
