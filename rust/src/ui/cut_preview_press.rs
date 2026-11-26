//! F3.4 S5 (`a press without travel toggles play/pause wherever it lands`): the preview panel's button-1 doors.
//! Only presses on a text or svg box are claimed; the rules live in `fx_lane`, `cut_preview_caption`, `window`.

use crate::cut::{Cut, EffectKind};
use crate::fx_text;
use crate::fx_zoom;
use crate::timeline;
use crate::ui::{cut_preview_caption, cut_svg, cut_text_hand, window};

/// Text and svg only (§06: those have a box ON the output frame), filtered by `fx_lane::drawn_paused`.
pub fn overlay_under_pointer(
    cut_: &Cut,
    at: f64,
    fit: (f64, f64),
    at_px: (f64, f64),
) -> Option<usize> {
    cut_.fx
        .iter()
        .enumerate()
        .find(|(_, effect)| {
            let Some(kind) = effect.effect_kind() else {
                return false;
            };
            if kind != EffectKind::Text && kind != EffectKind::Svg {
                return false;
            }
            if effect.t > at || at >= effect.t + effect.dur {
                return false;
            }
            if kind == EffectKind::Text && effect.text.trim().is_empty() {
                return false;
            }
            let (x, y, w, h) = box_of(effect, kind, fit);
            // GROWN by `EDGE_GRIP_PX`: §F3.4 S5 lets a press just outside an edge resize rather than play/pause.
            let grip = fx_text::EDGE_GRIP_PX;
            at_px.0 >= x - grip
                && at_px.0 <= x + w + grip
                && at_px.1 >= y - grip
                && at_px.1 <= y + h + grip
        })
        .map(|(index, _)| index)
}

type PxBox = (f64, f64, f64, f64);

/// The grabbed caption or drawing: index into `cut.fx`, kind and box in picture px (§F3.4 S5, §F3.5).
fn box_under(
    cut_: &Cut,
    at: f64,
    fit: (f64, f64),
    at_px: (f64, f64),
) -> Option<(usize, EffectKind, PxBox)> {
    let index = overlay_under_pointer(cut_, at, fit, at_px)?;
    let effect = cut_.fx.get(index)?;
    let kind = effect.effect_kind()?;
    Some((index, kind, box_of(effect, kind, fit)))
}

/// The box a gesture leaves (`fx_text::grab_edge` / `move_box` / `resize_box`, clamped): near an edge the edge
/// travels, inside the box the box does. Returns the edge taken, `None` for a move.
fn edited_box(
    effect: &crate::cut::Fx,
    from: (f64, f64),
    to: (f64, f64),
    fit: (f64, f64),
) -> (fx_text::Box_, Option<fx_text::Edge>) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let box_ = record_box(effect);
    let box_px = box_.to_px(fit.0, fit.1);
    let (x, y, w, h) = box_px;
    match fx_text::grab_edge(box_px, from) {
        Some(edge) => {
            let to_px = match edge {
                fx_text::Edge::Left => x + dx,
                fx_text::Edge::Right => x + w + dx,
                fx_text::Edge::Top => y + dy,
                fx_text::Edge::Bottom => y + h + dy,
            };
            (fx_text::resize_box(box_, edge, to_px, fit), Some(edge))
        }
        None => (fx_text::move_box(box_, (dx, dy), fit), None),
    }
}

/// §F3.4 S5 / §F3.5 / §F3.8 S3: the release that edits a PLACED caption or drawing. `None` when armed, holding an
/// effect, or under `fx_zoom::DRAG_MIN_PX` travel. Lands through the record's open form if any, else as a step.
pub fn box_edit_on_release(
    win: &adw::ApplicationWindow,
    at: f64,
    fit: (f64, f64),
    from: (f64, f64),
    to: (f64, f64),
) -> Option<String> {
    if window::zoom_armed() || cut_text_hand::text_armed() || cut_svg::svg_armed() {
        return None;
    }
    if crate::ui::cut_hand::held_effect().is_some() {
        return None;
    }
    // The travel floor is asked on EACH axis (§F3.1): an edge drag or straight slide travels on one axis only.
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    if !fx_zoom::travel_one_axis(dx.abs(), dy.abs()) {
        return None;
    }
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let (index, kind, _) = box_under(&cut_, at, fit, from)?;
    let mut record = cut_.fx.get(index)?.clone();
    let (edited, edge) = edited_box(&record, from, to, fit);
    let (cx, cy, hf, wf) = edited.stored();
    record.cx = Some(cx);
    record.cy = Some(cy);
    record.hf = Some(hf);
    record.wf = Some(wf);
    match kind {
        EffectKind::Svg => cut_svg::write_svg_record(win, index, &record),
        _ => cut_text_hand::write_text_record(win, index, &record),
    }
    let label = crate::fx_record::label_of(kind);
    let said = match edge {
        Some(_) => crate::fx_band::resized(label),
        None => crate::fx_band::moved(label),
    };
    crate::ui::window_logs::log_line(&said);
    Some(said)
}

/// What the drag-update shows (snapped), without writing; same refusals as [`box_edit_on_release`].
pub fn box_edit_preview(
    at: f64,
    fit: (f64, f64),
    from: (f64, f64),
    to: (f64, f64),
) -> Option<(f64, f64, f64, f64)> {
    if window::zoom_armed() || cut_text_hand::text_armed() || cut_svg::svg_armed() {
        return None;
    }
    if crate::ui::cut_hand::held_effect().is_some() {
        return None;
    }
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    if !fx_zoom::travel_one_axis(dx.abs(), dy.abs()) {
        return None;
    }
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let (index, _, _) = box_under(&cut_, at, fit, from)?;
    Some(
        edited_box(cut_.fx.get(index)?, from, to, fit)
            .0
            .to_px(fit.0, fit.1),
    )
}

/// A caption's is where `cut_preview_caption` fitted its words; a drawing's is its fractions of the frame (§06#1).
fn box_of(effect: &crate::cut::Fx, kind: EffectKind, fit: (f64, f64)) -> (f64, f64, f64, f64) {
    if kind == EffectKind::Text {
        return cut_preview_caption::box_of(effect, fit);
    }
    record_box(effect).to_px(fit.0, fit.1)
}

/// A missing fraction is the lower third's, as the painter reads it.
fn record_box(effect: &crate::cut::Fx) -> fx_text::Box_ {
    let (cx, cy) = effect.centre();
    let default = fx_text::LOWER_THIRD;
    fx_text::Box_ {
        cx,
        cy,
        wf: effect.wf.unwrap_or(default.wf),
        hf: effect.hf.unwrap_or(default.hf),
    }
}

/// The click on the picture (§05-cut F2.1 S2, §06 F3.1, F3.4 S5): plays or pauses whatever is under it through
/// the picture button's door, so every click moves ONE transport. `None` while anything is armed.
pub fn play_toggle_on_click(win: &adw::ApplicationWindow) -> Option<String> {
    // An effect in hand is no arm: the click still plays and pauses.
    if window::zoom_armed() || cut_text_hand::text_armed() || cut_svg::svg_armed() {
        return None;
    }
    let runs = timeline::filmed_runs(&crate::ui::page_recordings())
        .iter()
        .map(|(start, end)| (*start, *end))
        .collect::<Vec<_>>();
    let _said = window::press_play_recording(win, &runs);
    crate::ui::cut_picture::refresh(win);
    // Which way it went comes from the transport AFTER the press (§D).
    let playing = window::preview_player().transport.playing;
    let shown = crate::preview::clock(window::preview_player().playhead);
    Some(if playing {
        format!(
            "{shown} \u{b7} the red line, session time \u{2014} a click on the picture plays it"
        )
    } else {
        format!("paused at {shown} \u{2014} a click on the picture again plays it")
    })
}
