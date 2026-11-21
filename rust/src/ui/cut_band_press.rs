//! F3.8 Hold, move, resize, edit, remove — `spec/06-effects.md` F3.8 S1/S2, the middle of an effect's bar on the
//! BAND (2026-11-20; until then on the bar's own widget in the strip under the preview, which is gone).
//!
//! The rules live in [`crate::fx_band`] and the writes behind [`crate::ui::window`]'s seams (`press_effect_bar`,
//! `drag_held_band`). This file is the press's memory between the band gesture's three signals
//! (`cut_band_trim`): a press on a bar's middle is a click until it travels past the slop
//! ([`cut_select::is_drag`]) — the click opens the form through the band's mark — and from there it picks the effect
//! up and slides it, snapped, one ↶ for the whole drag. The bar's two ends are `cut_effect_edge`'s.

use crate::cut_select;
use crate::fx_band;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::cut_select_press::Geometry;
use crate::ui::{cut_trim_press, cut_view, window as ui};

/// One press on one bar's middle, remembered between the gesture's signals. GTK gives `drag_begin` the absolute
/// press and the others only the OFFSET, so the press must survive.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BarDrag {
    /// Which record the bar stands for (its index in `fx`).
    index: usize,
    /// The band pixel the press landed on.
    press_x: f64,
    /// Where inside the bar the press landed, px from its left edge, and the bar's drawn width.
    bar_x_px: f64,
    width_px: f64,
    /// Has the press picked the effect up yet? Until then a release is a click.
    took_hold: bool,
    /// The effect's start when it was picked up: every tick measures the hand's travel from there.
    anchor_t: f64,
}

/// The effect bar whose MIDDLE is under band pixel `(x, y)` (its ends are `cut_effect_edge`'s, its ✕ a badge's):
/// the record's index, where in the bar the press is, and the bar's width.
pub(crate) fn middle_under(x: f64, y: f64) -> Option<(usize, f64, f64)> {
    let scene = cut_view::band_scene_for();
    let rows = crate::ui::cut_tracks::rows_for_press(&scene);
    if crate::ui::cut_effect_edge::edge_under(x, y).is_some() {
        return None;
    }
    match crate::ui::cut_band_marks::mark_at(&scene, rows, x, y) {
        Some(crate::ui::cut_band_marks::Mark::Bar(index)) => {
            let tape_x = x + scene.origin;
            crate::ui::cut_tracks_draw::effect_bar_boxes(&scene, rows)
                .into_iter()
                .find(|(found, _)| *found == index)
                .map(|(_, (left, _, width, _))| (index, tape_x - left, width))
        }
        _ => None,
    }
}

/// A press landed on a bar's middle: remember it. Nothing is taken yet; a release without travel is a click.
pub(crate) fn begin(index: usize, press_x: f64, bar_x_px: f64, width_px: f64) {
    CUT_PAGE.with(
        |CutPage {
             band_press_drags, ..
         }| {
            *band_press_drags.borrow_mut() = Some(BarDrag {
                index,
                press_x,
                bar_x_px,
                width_px,
                took_hold: false,
                anchor_t: 0.0,
            })
        },
    );
}

/// Whether a press on a bar's middle is remembered (a click or a move in progress).
pub(crate) fn held() -> bool {
    CUT_PAGE.with(
        |CutPage {
             band_press_drags, ..
         }| band_press_drags.borrow().is_some(),
    )
}

/// The hand moved `(dx, dy)` from the press. Under the slop nothing happens (it may still be a click); past it the
/// effect is picked up ([`ui::press_effect_bar`]) and slides with the hand. Answers whether the press is a move now,
/// so the gesture claims it (the click that would open the form is then not one).
pub(crate) fn update(window: &adw::ApplicationWindow, dx: f64, dy: f64) -> bool {
    let Some(mut drag) = CUT_PAGE.with(
        |CutPage {
             band_press_drags, ..
         }| *band_press_drags.borrow(),
    ) else {
        return false;
    };
    if !drag.took_hold {
        let travel = (dx * dx + dy * dy).sqrt();
        if !cut_select::is_drag(travel) {
            return false;
        }
        // The one door that answers click-vs-pick-up; past the slop it puts the effect in hand and the line on its
        // start.
        let answer = ui::press_effect_bar(
            window,
            drag.index,
            drag.bar_x_px,
            drag.width_px,
            travel,
            false,
        );
        let fx_band::Press::Hold { t, .. } = answer else {
            return false;
        };
        drag.took_hold = true;
        drag.anchor_t = t;
        begin_in_flight();
    }
    CUT_PAGE.with(
        |CutPage {
             band_press_drags, ..
         }| *band_press_drags.borrow_mut() = Some(drag),
    );
    move_held(window, dx, drag);
    true
}

/// S2: carry the held effect with the pointer: its start where it was picked up plus the seconds the hand crossed on
/// the band (folds and gaps counted as the band draws them), snapped against the band's marks.
fn move_held(window: &adw::ApplicationWindow, dx: f64, drag: BarDrag) {
    let Some(held) = crate::ui::cut_hand::held_effect() else {
        return;
    };
    let geo = Geometry::of();
    let to = drag.anchor_t + geo.second_at(drag.press_x + dx) - geo.second_at(drag.press_x);
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let session_end = crate::ui::window_trim_strip::session_wall().max(
        cut_.segs
            .iter()
            .map(|seg| seg.e)
            .fold(held.t + held.dur, f64::max),
    );
    let marks = effect_snap_marks(&held);
    ui::drag_held_band(window, to, &marks, geo.pps, session_end, None);
    cut_view::repaint_page(window);
}

/// The release: a press that never travelled was a click (its mark opened the form) and leaves nothing; a move gets
/// the file's ONE write (§7's one writer; mid-drag ticks were refused) and one log line. The hand keeps its hold (S2:
/// it drops only when the line walks off the effect, or Esc).
pub(crate) fn end(window: &adw::ApplicationWindow) {
    let Some(drag) = CUT_PAGE.with(
        |CutPage {
             band_press_drags, ..
         }| band_press_drags.take(),
    ) else {
        return;
    };
    if !drag.took_hold {
        return;
    }
    end_in_flight();
    if let Some(held) = crate::ui::cut_hand::held_effect() {
        let label =
            crate::fx_record::label_of(held.effect_kind().unwrap_or(crate::cut::EffectKind::Zoom));
        ui::log_line(&fx_band::moved(label));
    }
    ui::refresh_effects_lane(window);
    cut_view::repaint_page(window);
}

/// F3.8 S2 (`both ends offered to snap marks ... 8 px`): the landmarks a moved effect, or one end of it, lands on —
/// the selection drag's (every scene border, every lane's ends, every other effect's ends, the red line) and the
/// marked selection's two edges (2026-11-20: "it does not snap to selection borders") — minus the effect's OWN two
/// ends: an effect snapping to itself cannot be dragged (`fx_band::move_whole`). The band's move and its ends
/// (`cut_effect_edge`) ask the same list.
pub(crate) fn effect_snap_marks(own: &crate::cut::Fx) -> Vec<f64> {
    span_snap_marks(
        &crate::ui::window_preview::newest_review_cut(),
        own.t,
        own.t + own.dur,
    )
}

/// The marks an edge of the item over `from..to` snaps to on `cut_`: scene and effect ends, lanes, the red line and
/// the marked selection's two edges, never the item's own two ends. An effect's end and an insert laid over the
/// footage share it (F3.8 S2, F2.8 S3; first rewrite: an insert's edges never snapped).
pub(crate) fn span_snap_marks(cut_: &crate::cut::Cut, from: f64, to: f64) -> Vec<f64> {
    let playhead = ui::preview_playhead();
    let mut marks = cut_select::snap_marks(cut_, &cut_.lanes, playhead);
    if let Some(marked) = ui::selection() {
        marks.push(marked.start);
        marks.push(marked.end);
    }
    marks.retain(|mark| (*mark - from).abs() > 1e-9 && (*mark - to).abs() > 1e-9);
    marks.sort_by(f64::total_cmp);
    marks.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    marks
}

// --- one Undo per drag ---------------------------------------------------------------------------------------
// §7's rule (`fx_band::undo_pushed` / `cut_trim::pushes_undo`): the FIRST real move of a hold spends the history entry
// and later ticks ride on it. A direct call to `ui::drag_held_band` (no gesture) records every time.

/// Is a bar drag in flight? Read by `ui::drag_held_band`.
pub fn band_drag_in_flight() -> bool {
    CUT_PAGE.with(
        |CutPage {
             in_flight: cell, ..
         }| cell.get(),
    )
}

/// Does THIS tick take the drag's single Undo entry? True the first time, false after.
pub fn take_history_step() -> bool {
    CUT_PAGE.with(
        |CutPage {
             history_spent: cell,
             ..
         }| {
            if cell.get() {
                return false;
            }
            cell.set(true);
            true
        },
    )
}

/// The move begins: `cut.json` waits for the release, and the history starts unspent.
fn begin_in_flight() {
    crate::cut_save::begin_gesture();
    CUT_PAGE.with(
        |CutPage {
             in_flight: cell, ..
         }| cell.set(true),
    );
    CUT_PAGE.with(
        |CutPage {
             history_spent: cell,
             ..
         }| cell.set(false),
    );
}

/// Release: allow writes again and let the file have the state the hand LEFT, via the trim release's door
/// (`end_release` = `cut_save::end_gesture()` + one `save_insert_cut`).
fn end_in_flight() {
    CUT_PAGE.with(
        |CutPage {
             in_flight: cell, ..
         }| cell.set(false),
    );
    CUT_PAGE.with(
        |CutPage {
             history_spent: cell,
             ..
         }| cell.set(false),
    );
    cut_trim_press::end_release();
}
