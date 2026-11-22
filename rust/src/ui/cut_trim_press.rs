//! F2.8 S1 — the Cut page's trim PRESS half. `cut_trim` holds the RULES; this holds what only the page can
//! supply: what gets persisted and pushed to history, and the live re-seek that scrubs the picture.

use crate::cut::Cut;
use crate::cut_trim;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window;
use adw::prelude::*;

/// The placeholder strip's recorders' row height: one lane row, short because it carries a plate, not pictures.
pub const LANE_H: f64 = 18.0;
/// The placeholder strip's wave row height (§27 Tracks: "each row's first audio track as a strip below it").
pub const WAVE_H: f64 = 18.0;

/// The strip's TOTAL height when every row is drawn. `window.rs` sizes the drawing area with this.
pub const STRIP_H: f64 = cut_trim::RULER_H + cut_trim::BAR_H + LANE_H + WAVE_H;

/// [`paint_laid_pieces`] with the caller's bar geometry (`top`, and `plate_from_top` as the bar's height), so
/// the placeholder strip and the PAINTED band show the same pieces.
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

/// §7 bullet 7 / F2.8 S1: the trim's release. The drag only updates state; THIS door writes `cut.json`, so
/// the file holds the edge the hand left.
pub fn end_release() {
    // The gesture ends HERE, so the write below is the first one the hold is allowed.
    crate::cut_save::end_gesture();
    window::save_insert_cut(&window::newest_review_cut());
    land_trim(&window::main_window());
}

/// S1 on release: what a trim settles once the hand lets go. A neighbour landed against within a frame joins,
/// and effects over what the trim took away are clamped. Mid-drag a join would lose the far side of a border.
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

/// F2.8 S1: where the border the hand just landed on actually is in the cut, so the page asks the PLAYER for
/// the second the picture must show rather than trusting the pointer's pixel. Reading the segment back after
/// the write keeps a scrub past the recording's end or a neighbour from showing a picture the cut lacks.
pub fn edge_second(index: usize, border: cut_trim::Border) -> f64 {
    let cut_ = crate::ui::window::newest_review_cut();
    match cut_.segs.get(index) {
        Some(seg) => match border {
            cut_trim::Border::Start => seg.s,
            cut_trim::Border::End => seg.e,
        },
        // The segment went away (a release that joined two scenes) or the index is stale; 0.0 is never asked for.
        None => 0.0,
    }
}

/// How far before an end edge a paused picture is shown: inside the last frame the scene keeps, not on the first one
/// cut away (and the red line inside the scene, so the preview shows the scene's own camera).
pub const END_PICTURE_LEAD_S: f64 = 0.01;

/// F2.8 S1: the picture follows the dragged edge, playing or paused. Playing, the preview is re-sought to the edge;
/// paused, the red line goes to it and the still shows that frame, a start its first frame and an end its last kept
/// one. `false` when the scene is gone (a release that joined two scenes) or nothing could be shown.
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

/// F2.8 S1: the picture to `at_secs`. A RUNNING preview is re-sought there in the built-in player the footage plays
/// through; a paused one (2026-11-22, the person: "it follows the drag") gets the red line there and shows that
/// second's still, as a frame step does. The release calls this too, so the LAST edge always reaches the picture
/// despite the [`crate::cut_trim::SCRUB_MS`] throttle. Answers whether the picture was moved.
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

/// F2.8 S1 with the drag in hand remembered: `first` says whether THIS move is the hold's first, the only one
/// that spends an Undo step (§7; [`cut_trim::pushes_undo`], `cut_rules::picking_up_edits`). Mid-drag updates
/// write and persist the cut but leave history alone, so one ↶ takes back a whole drag.
pub fn press_border_move(
    window: &adw::ApplicationWindow,
    index: usize,
    border: cut_trim::Border,
    to: f64,
    first: bool,
) -> f64 {
    let mut cut_ = crate::ui::window::newest_review_cut();
    // An insert has no clip border (rule 8): moved as a clip's, an over-insert's edge left the seconds it uncovered
    // as a hole in the cut, the footage under it lost (2026-11-19). Its edges resize it through
    // `cut_insert_edge`; whatever route reached here with one changes nothing.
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
        // The drag's own Undo step is amended.
        crate::ui::window_history_zoom::amend_edit(window, &cut_);
    }
    // S1: a playing picture follows the edge, at the second the cut now holds (a clamp may stop short of the
    // pointer). A paused one is moved by the drag's own callers: a nudge of a held edge never moves the line (F2.4 S2).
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
