//! F2.12 S5 + F2.8 on the PAINTED band (2026-11-19): the two outer edges of an insert laid OVER the footage are its
//! resize grips. A drag on one lays the insert over new seconds through [`cut_over_span::relay`] — taken out with
//! its footage given back to the camera it stood in for, laid over the new span — so the footage it uncovers comes
//! back and the footage it now covers gives way, across scene boundaries and gaps alike. One ↶ takes the whole drag
//! back. Before, the band's trim took these edges as a clip's and a drag inward dropped the uncovered seconds from
//! the cut (the user's 45 s, 2026-11-19).

use adw::prelude::*;

use crate::cut::Cut;
use crate::cut_over_span::{self, Span};
use crate::cut_trim::{self, Border};
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::cut_select_press::Geometry;
use crate::ui::{cut_tracks_draw, cut_view, window};

/// One over-insert edge in hand: the insert as the press found it, which of its edges, and the cut it was taken
/// from (every move is laid into that cut, so a drag back and forth leaves nothing behind).
#[derive(Debug, Clone)]
pub(crate) struct InsertEdge {
    span: Span,
    border: Border,
    press_x: f64,
    base: Cut,
    pushed: bool,
}

/// The over-insert edge within reach ([`cut_trim::EDGE_GRAB_PX`]) of band pixel `x`, nearest first: a picture's
/// span ([`cut_over_span::resizable`]) and which of its two outer edges.
pub(crate) fn edge_under(geo: &Geometry, x: f64) -> Option<(Span, Border)> {
    let scene = cut_view::band_scene_for();
    let tape_x = x + geo.origin;
    let mut best: Option<(f64, Span, Border)> = None;
    for (index, left, width) in cut_tracks_draw::insert_boxes(&scene) {
        let Some(span) = cut_over_span::span_of(&scene.segs, index) else {
            continue;
        };
        if !cut_over_span::resizable(&scene.segs, &span) {
            continue;
        }
        for (edge, border) in [(left, Border::Start), (left + width, Border::End)] {
            let near = (tape_x - edge).abs();
            if near <= cut_trim::EDGE_GRAB_PX && best.as_ref().is_none_or(|(d, _, _)| near < *d) {
                best = Some((near, span.clone(), border));
            }
        }
    }
    best.map(|(_, span, border)| (span, border))
}

/// A press took an over-insert's edge: hold it. An Insert form standing on that insert closes first, as a
/// right-click closes it: its next answer would put the insert back where the drag took it from.
pub(crate) fn take(window: &adw::ApplicationWindow, span: Span, border: Border, press_x: f64) {
    let base = window::newest_review_cut();
    crate::ui::window_insert::close_insert_form_on_segs(window, &span.placement(&base.segs));
    CUT_PAGE.with(|CutPage { insert_edge, .. }| {
        *insert_edge.borrow_mut() = Some(InsertEdge {
            span,
            border,
            press_x,
            base,
            pushed: false,
        })
    });
}

/// Whether an over-insert edge is in hand.
pub(crate) fn held() -> bool {
    CUT_PAGE.with(|CutPage { insert_edge, .. }| insert_edge.borrow().is_some())
}

/// The edge in hand moved `dx` from its press (`last`: the release): the insert laid over its new seconds, the
/// first move spending the drag's one ↶, every later one amending it. A span that would keep no footage, or fall
/// under a scene's length, is not written; the insert stays at its last good place.
pub(crate) fn drag_to(window: &adw::ApplicationWindow, dx: f64, last: bool) {
    let Some(mut drag) = CUT_PAGE.with(|CutPage { insert_edge, .. }| {
        if last {
            insert_edge.borrow_mut().take()
        } else {
            insert_edge.borrow().clone()
        }
    }) else {
        return;
    };
    let geo = Geometry::of();
    let marks =
        crate::ui::cut_band_press::span_snap_marks(&drag.base, drag.span.from, drag.span.to);
    let t = crate::cut_select::snap(geo.second_at(drag.press_x + dx), &marks, geo.pps);
    let wall = crate::ui::window_trim_strip::session_wall();
    let floor = cut_over_span::MIN_SECONDS;
    // Bounds that never cross (`clamp` asks min <= max): a span near the tape's start or its end keeps its edge.
    let (from, to) = match drag.border {
        Border::Start => (t.clamp(0.0, (drag.span.to - floor).max(0.0)), drag.span.to),
        Border::End => {
            let least = drag.span.from + floor;
            (drag.span.from, t.clamp(least, wall.max(least)))
        }
    };
    let mut next = drag.base.clone();
    let path = drag.base.segs[drag.span.first()].ins.clone();
    let said = match cut_over_span::relay(&mut next, &drag.span, from, to) {
        Ok(landed) => {
            if next != window::newest_review_cut() {
                if drag.pushed {
                    crate::ui::window_history_zoom::amend_edit(window, &next);
                } else {
                    window::record_edit(window, &next);
                    drag.pushed = true;
                }
            }
            // A press that never moved the insert says nothing.
            drag.pushed
                .then(|| cut_over_span::resized_status(&path, landed.from, landed.to))
        }
        Err(reason) => Some(reason),
    };
    if !last {
        CUT_PAGE.with(|CutPage { insert_edge, .. }| *insert_edge.borrow_mut() = Some(drag.clone()));
    }
    if let (Some(said), Some(status)) = (&said, window::find_status(window.upcast_ref())) {
        status.set_text(said);
    }
    // No log line: a resize is a trim of the insert, and a trim is said on the status line alone.
    if last {
        crate::ui::cut_folds::refresh_fold_badges(window);
        crate::ui::cut_cameras::refresh_camera_rows(window);
        crate::ui::refresh_effects_lane(window);
    }
    cut_view::repaint_page(window);
}
