//! F3.8 S2 on the PAINTED band (2026-11-20): the two ends of an effect's bar on the band's effects lane are its
//! resize grips (the reach and width of [`fx_band::grab_at`]; its middle moves it, `cut_band_press`). A drag on one
//! moves that end ([`fx_band::resize_end`]: the other end holds, at least [`crate::fx_lane::MIN_BAND_SECONDS`]
//! long), snapping within 8 px to a scene border, the selection's edges, another effect's end or the red line, as a
//! moved effect does; an effect does not touch the scenes, so it runs across section boundaries and gaps alike. One ↶ takes
//! the whole drag back. Before, the band's bars could be clicked, hovered and right-clicked but not resized: the
//! user's full-frame ▨ Image (a screenshot over 13:39–13:48) could only be resized in the strip under the preview,
//! which is gone since 2026-11-20.
//!
//! The reach is the strip's ([`crate::cut_select::GRIP_PX`] each side of an end), offered on a bar at least
//! [`fx_band::GRIP_MIN_PX`] wide ([`fx_band::grips_open`]): a narrower bar is a click target only. A badge (a point
//! in time, [`crate::fx_lane::drawn_as_badge`]) has no ends.

use adw::prelude::*;

use crate::cut::Cut;
use crate::cut_select;
use crate::fx_band;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::cut_select_press::Geometry;
use crate::ui::{cut_tracks, cut_tracks_draw, cut_view, window};

/// One effect end in hand: which record, which end (`true` the end, `false` the start), the press, and the cut it
/// was taken from (every move is laid into that cut, so a drag back and forth leaves nothing behind).
#[derive(Debug, Clone)]
pub(crate) struct EffectEdge {
    index: usize,
    end: bool,
    press_x: f64,
    base: Cut,
    pushed: bool,
}

/// The effect-bar end within reach of band pixel `(x, y)`, nearest first: the record's index in `fx` and whether it
/// is the bar's end (`true`) or its start. The bars are the ones the band paints ([`cut_tracks_draw::effect_bar_boxes`]).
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

/// A press took an effect's end: hold it. That effect's form, if it stands open on it, closes first (as a
/// right-click closes it): its next answer would put the effect back where the drag took it from.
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

/// Whether an effect's end is in hand.
pub(crate) fn held() -> bool {
    CUT_PAGE.with(|CutPage { effect_edge, .. }| effect_edge.borrow().is_some())
}

/// The second the end lands on when the hand moved `dx` from its press: the end where the press found it, moved by
/// the seconds the hand crossed (so a press a few pixels inside the bar does not make the end jump to the pointer),
/// pulled onto a scene border, the selection's edge or another landmark within [`cut_select::SNAP_PX`] as a moved
/// effect is ([`crate::ui::cut_band_press::effect_snap_marks`]), kept on the tape.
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

/// The end in hand moved `dx` from its press (`last`: the release): the effect's start or length rewritten, the
/// first move spending the drag's one ↶, every later one amending it.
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
    // The fades fit inside the new length, shared as a form shares them (§A.2), and come back as the end is
    // dragged out again: they are taken from the record as the drag found it (first rewrite: a bar shortened
    // under its fades kept fades longer than itself).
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
    // A press that never moved the effect says nothing.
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
