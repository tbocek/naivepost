//! F3.8 S1/S2 — the middle of an effect's bar on the band: a click until it travels past the slop, then it picks
//! the effect up and slides it, snapped, one ↶ per drag. Rules live in [`crate::fx_band`]; the ends are
//! `cut_effect_edge`'s.

use crate::cut_select;
use crate::fx_band;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::cut_select_press::Geometry;
use crate::ui::{cut_trim_press, cut_view, window as ui};

/// GTK gives `drag_begin` the absolute press and the others only the offset, so the press must survive.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BarDrag {
    index: usize,
    press_x: f64,
    bar_x_px: f64,
    width_px: f64,
    /// Until then a release is a click.
    took_hold: bool,
    /// Every tick measures the hand's travel from here.
    anchor_t: f64,
}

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

pub(crate) fn held() -> bool {
    CUT_PAGE.with(
        |CutPage {
             band_press_drags, ..
         }| band_press_drags.borrow().is_some(),
    )
}

/// Past the slop the effect is picked up and slides with the hand. Answers whether the press is a move now, so
/// the gesture claims it and the click that would open the form is not one.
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

/// S2: folds and gaps counted as the band draws them, snapped against the band's marks.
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

/// A move gets the file's one write (§7) and one log line; the hand keeps its hold (S2: it drops when the line walks
/// off the effect, or Esc).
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

/// F3.8 S2: the selection drag's marks plus the marked selection's edges, minus the effect's own two ends (an effect
/// snapping to itself cannot be dragged). The move and its ends ask the same list.
pub(crate) fn effect_snap_marks(own: &crate::cut::Fx) -> Vec<f64> {
    span_snap_marks(
        &crate::ui::window_preview::newest_review_cut(),
        own.t,
        own.t + own.dur,
    )
}

pub(crate) fn span_snap_marks(cut_: &crate::cut::Cut, from: f64, to: f64) -> Vec<f64> {
    let playhead = ui::preview_playhead();
    let mut marks = cut_select::snap_marks(cut_, playhead);
    if let Some(marked) = ui::selection() {
        marks.push(marked.start);
        marks.push(marked.end);
    }
    marks.retain(|mark| (*mark - from).abs() > 1e-9 && (*mark - to).abs() > 1e-9);
    marks.sort_by(f64::total_cmp);
    marks.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    marks
}

// §7: the first real move of a hold spends the history entry; later ticks ride on it.

pub fn band_drag_in_flight() -> bool {
    CUT_PAGE.with(
        |CutPage {
             in_flight: cell, ..
         }| cell.get(),
    )
}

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
