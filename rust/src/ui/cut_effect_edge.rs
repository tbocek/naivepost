//! F3.8 S2 on the PAINTED band: an effect bar's two ends are its resize grips ([`fx_band::grab_at`],
//! [`fx_band::grips_open`]); a drag moves one end ([`fx_band::resize_end`]), snapping as a moved effect does.

use adw::prelude::*;

use crate::cut::Cut;
use crate::cut_select;
use crate::fx_band;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::cut_select_press::Geometry;
use crate::ui::{cut_tracks, cut_tracks_draw, cut_view, window};

/// `end`: `true` the end, `false` the start. Every move is laid into `base`, so a drag back and forth leaves nothing.
#[derive(Debug, Clone)]
pub(crate) struct EffectEdge {
    index: usize,
    end: bool,
    press_x: f64,
    base: Cut,
    pushed: bool,
}

/// Nearest first, over the bars the band paints ([`cut_tracks_draw::effect_bar_boxes`]); `true` = the bar's end.
pub(crate) fn edge_under(x: f64, y: f64) -> Option<(usize, bool)> {
    let scene = cut_view::band_scene_for();
    let rows = cut_tracks::rows_for_press(&scene);
    let tape_x = x + scene.origin;
    let mut best: Option<(f64, usize, bool)> = None;
    for (index, (left, top, width, height)) in cut_tracks_draw::effect_bar_boxes(&scene, rows) {
        if y < top || y >= top + height || !fx_band::grips_open(width) {
            continue;
        }
        for (edge, end) in [(left, false), (left + width, true)] {
            let near = (tape_x - edge).abs();
            if near <= cut_select::GRIP_PX && best.is_none_or(|(d, _, _)| near < d) {
                best = Some((near, index, end));
            }
        }
    }
    best.map(|(_, index, end)| (index, end))
}

/// That effect's open form closes first: its next answer would put the effect back where the drag took it from.
pub(crate) fn take(window: &adw::ApplicationWindow, index: usize, end: bool, press_x: f64) {
    let base = window::newest_review_cut();
    if let Some(fx) = base.fx.get(index) {
        let aimed = crate::ui::cut_form_live::target()
            .and_then(|target| target.record)
            .is_some_and(|record| record == *fx);
        if let (true, Some(kind)) = (aimed, fx.effect_kind()) {
            crate::ui::window_selection::close_effect_form_of(window, kind);
        }
    }
    CUT_PAGE.with(|CutPage { effect_edge, .. }| {
        *effect_edge.borrow_mut() = Some(EffectEdge {
            index,
            end,
            press_x,
            base,
            pushed: false,
        })
    });
}

pub(crate) fn held() -> bool {
    CUT_PAGE.with(|CutPage { effect_edge, .. }| effect_edge.borrow().is_some())
}

/// Moved by the seconds the hand crossed (no jump to the pointer), snapped within [`cut_select::SNAP_PX`] as a
/// moved effect is, kept on the tape.
fn landed_second(base: &Cut, index: usize, end: bool, press_x: f64, dx: f64) -> Option<f64> {
    let fx = base.fx.get(index)?;
    let geo = Geometry::of();
    let moved = geo.second_at(press_x + dx) - geo.second_at(press_x);
    let edge = if end { fx.t + fx.dur } else { fx.t };
    let marks = crate::ui::cut_band_press::effect_snap_marks(fx);
    let snapped = cut_select::snap(edge + moved, &marks, geo.pps);
    let wall = crate::ui::window_trim_strip::session_wall().max(edge);
    Some(snapped.clamp(0.0, wall))
}

/// `last`: the release. The first move spends the drag's one ↶, every later one amends it.
pub(crate) fn drag_to(window: &adw::ApplicationWindow, dx: f64, last: bool) {
    let Some(mut drag) = CUT_PAGE.with(|CutPage { effect_edge, .. }| {
        if last {
            effect_edge.borrow_mut().take()
        } else {
            effect_edge.borrow().clone()
        }
    }) else {
        return;
    };
    let Some(to) = landed_second(&drag.base, drag.index, drag.end, drag.press_x, dx) else {
        return;
    };
    let fx = &drag.base.fx[drag.index];
    let (t, dur) = fx_band::resize_end(fx, drag.end, to);
    let mut next = drag.base.clone();
    next.fx[drag.index].t = t;
    next.fx[drag.index].dur = dur;
    // Fades fit the new length (§A.2), taken from the record as the drag found it so they come back on the way out.
    let (trans, tout) = crate::cut_speed::clamp_fades(fx.trans, fx.tout, dur);
    next.fx[drag.index].trans = trans;
    next.fx[drag.index].tout = tout;
    if next != window::newest_review_cut() {
        if drag.pushed {
            crate::ui::window_history_zoom::amend_edit(window, &next);
        } else {
            window::record_edit(window, &next);
            drag.pushed = true;
        }
    }
    if !last {
        CUT_PAGE.with(|CutPage { effect_edge, .. }| *effect_edge.borrow_mut() = Some(drag.clone()));
    }
    if drag.pushed {
        let label =
            crate::fx_record::label_of(fx.effect_kind().unwrap_or(crate::cut::EffectKind::Svg));
        if let Some(status) = window::find_status(window.upcast_ref()) {
            status.set_text(&fx_band::resized(label));
        }
    }
    if last {
        crate::ui::refresh_effects_lane(window);
    }
    cut_view::repaint_page(window);
}
