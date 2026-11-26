//! §06-effects §2 — the lane and the preview: colours, rows, alphas and the debt tail, composed per surface.

use crate::cut::{EffectKind, Fx};
use crate::cut_screen;
use crate::fx_record;
use crate::timeline;

/// Cairo's three components, 0..1 each.
pub type Rgb = (f64, f64, f64);

/// Verbatim from §2's list.
pub fn bar_colour(kind: EffectKind, staying: bool) -> Rgb {
    match kind {
        EffectKind::Zoom if staying => (0.95, 0.62, 0.15),
        EffectKind::Zoom => (0.25, 0.72, 0.82),
        // Drawn at alpha 0.4 (inventory §A): a wash over the lane, not a solid block.
        EffectKind::Speed => (0.92, 0.42, 0.6),
        EffectKind::Text => (0.6, 0.55, 0.95),
        EffectKind::Svg => (0.4, 0.8, 0.5),
        EffectKind::Volume => (0.95, 0.85, 0.2),
        // Near-white is ours (§2 says "grey-white"): a label changes nothing and must not read as important.
        EffectKind::Label => (0.92, 0.92, 0.92),
        // F3.13: ours, apart from volume's yellow and the staying zoom's orange.
        EffectKind::AudioShift => (0.85, 0.45, 0.3),
    }
}

pub fn staying_is_a_different_effect(kind: EffectKind) -> bool {
    matches!(kind, EffectKind::Zoom)
}

/// `effects.washAlpha` (no `P.` id).
pub const WASH_ALPHA: f64 = 0.4;

/// `effects.labelTagAlpha`: paler than every real effect, since a label changes nothing in the video.
pub const LABEL_TAG_ALPHA: f64 = 0.22;

pub fn bar_wash_alpha(kind: EffectKind) -> f64 {
    match kind {
        EffectKind::Label => LABEL_TAG_ALPHA,
        _ => WASH_ALPHA,
    }
}

/// Top to bottom as `spec/img/06-effect-menu.png` shows them, F3.13's Audio shift under them.
pub const MENU_ORDER: [EffectKind; 7] = [
    EffectKind::Zoom,
    EffectKind::Text,
    EffectKind::Svg,
    EffectKind::Speed,
    EffectKind::Volume,
    EffectKind::Label,
    EffectKind::AudioShift,
];

/// `effects.packMinSeconds`: a narrower bar is drawn on the lane without claiming a row.
pub const PACK_MIN_SECONDS: f64 = 0.4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Packed {
    pub row: usize,
    pub reserves_a_row: bool,
}

/// §2: first-fit by seconds, one entry per effect, in the order given.
pub fn pack(fx: &[Fx]) -> Vec<Packed> {
    let mut taken: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut packed = Vec::with_capacity(fx.len());

    for effect in fx {
        // An audio shift stands on its camera's row of the band, not on the effects lane.
        if effect.dur < PACK_MIN_SECONDS || effect.effect_kind() == Some(EffectKind::AudioShift) {
            packed.push(Packed {
                row: 0,
                reserves_a_row: false,
            });
            continue;
        }
        let span = effect.spans();
        let free = taken
            .iter()
            .position(|busy| !busy.iter().any(|held| timeline::spans_overlap(*held, span)));
        let row = free.unwrap_or_else(|| {
            taken.push(Vec::new());
            taken.len() - 1
        });
        taken[row].push(span);
        packed.push(Packed {
            row,
            reserves_a_row: true,
        });
    }
    packed
}

pub fn rows_for_effects(fx: &[Fx]) -> Vec<usize> {
    pack(fx).iter().map(|placed| placed.row).collect()
}

/// One row deep even when empty.
pub fn row_count(fx: &[Fx]) -> usize {
    let rows = rows_for_effects(fx);
    1 + rows.iter().copied().max().unwrap_or(0)
}

/// Only a point in time (an audio shift) is a badge; a span is always a bar. `width_px` no longer decides.
pub fn drawn_as_badge(effect: &Fx, _width_px: f64) -> bool {
    effect.effect_kind() == Some(EffectKind::AudioShift)
}

/// `effects.barMinPx`: drawn, pressed and hovered at least this wide, so a short stretch stays a thing to take.
pub const BAR_MIN_PX: f64 = 12.0;

pub fn drawn_width(width_px: f64) -> f64 {
    width_px.max(BAR_MIN_PX)
}

pub fn lane_height_px(rows: usize) -> f64 {
    rows.max(1) as f64 * cut_screen::EFFECT_ROW_PX
}

/// Enough to read the framing, not enough to lose what is there.
pub const DIM_ALPHA: f64 = 0.45;

pub const RECT_STROKE_PX: f64 = 1.5;

pub const HELD_OUTLINE: [f64; 3] = [0.62, 0.44, 0.86];

/// Nought outside its span, ramping in across `trans`, out across `tout`, full between.
pub fn visibility_at(fx: &Fx, t: f64) -> f64 {
    let (from, to) = fx.spans();
    if t < from || t >= to {
        return 0.0;
    }
    // A kind with no fades (a label, §06#1) is simply there for its seconds.
    let Some(kind) = fx.effect_kind() else {
        return 1.0;
    };
    if !fx_record::uses(kind, fx_record::Field::Ease) {
        return 1.0;
    }
    if t < from + fx.trans {
        return (t - from) / fx.trans;
    }
    if t > to - fx.tout && fx.tout > 0.0 {
        return (to - t) / fx.tout;
    }
    1.0
}

pub fn drawn_paused(kind: EffectKind) -> bool {
    matches!(kind, EffectKind::Text | EffectKind::Svg | EffectKind::Label)
}

/// The overlay in hand is judged, not watched, so full alpha whatever its fades say.
pub fn held_drawn_full(held: bool) -> bool {
    held
}

pub fn held_outline_dashed(held: bool) -> bool {
    held
}

pub fn box_being_drawn_dashed(drawing: bool) -> bool {
    drawing
}

/// §2 (`plus titles`): a caption and a drawing are in the finished frame; the rest is the mask or invisible.
pub fn drawn_while_playing(kind: EffectKind) -> bool {
    matches!(kind, EffectKind::Text | EffectKind::Svg)
}

/// On [`crate::preview::live_clock`], not the playhead that moves once a tick, or the framing would shimmer.
pub fn camera_clock_is_smoothed() -> bool {
    true
}

/// `own` and `scene` need the sound on another clock than the picture, which one player cannot do.
pub fn previewable_sound(snd: &str) -> bool {
    !matches!(snd, "own" | "scene")
}

pub fn mute_silences_the_preview(snd: &str) -> bool {
    snd == "mute"
}

/// `effects.debtTailMinSeconds`: a smaller debt is rounding, and its tail would be longer than what it explains.
pub const DEBT_TAIL_MIN_SECONDS: f64 = 0.05;

/// `effects.plateMinPx`: a narrower plate is an unreadable smudge.
pub const PLATE_MIN_PX: f64 = 60.0;

/// `dur − Σ on-screen seconds`; positive: sound behind.
pub fn debt(dur: f64, on_screen: f64) -> f64 {
    dur - on_screen
}

/// `scene` only, a debt worth a line, and only while the scene runs on: past the cut it would point at nothing.
pub fn draws_debt_tail(snd: &str, debt: f64, scene_runs_on: bool) -> bool {
    snd == "scene" && debt.abs() >= DEBT_TAIL_MIN_SECONDS && scene_runs_on
}

// The surfaces composed here, one call each, so no rule is re-derived inside a draw callback.

#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub index: usize,
    pub row: usize,
    pub kind: EffectKind,
    pub staying: bool,
    pub colour: Rgb,
    pub reserves_a_row: bool,
}

pub fn lane_layout(fx: &[Fx]) -> Vec<Bar> {
    let packed = pack(fx);
    fx.iter()
        .zip(packed)
        .enumerate()
        .filter_map(|(index, (effect, placed))| {
            let kind = effect.effect_kind()?;
            // Staying is only a zoom's field (§06#1), so a stray `stay: true` on a caption cannot make it orange.
            let staying = fx_record::uses(kind, fx_record::Field::Stay) && effect.stay;
            Some(Bar {
                index,
                row: placed.row,
                kind,
                staying,
                colour: bar_colour(kind, staying),
                reserves_a_row: placed.reserves_a_row,
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct PausedScene {
    pub dim_alpha: f64,
    pub rect_stroke_px: f64,
    /// `(index, kind, alpha)` per drawn overlay.
    pub overlays: Vec<(usize, EffectKind, f64)>,
    pub held_full: bool,
    pub held_outline_dashed: bool,
    pub box_dashed: bool,
}

pub fn paused_scene(
    fx: &[Fx],
    t: f64,
    held_index: Option<usize>,
    drawing_box: bool,
) -> PausedScene {
    let overlays = fx
        .iter()
        .enumerate()
        .filter(|(index, effect)| {
            Some(*index) != held_index && effect.effect_kind().is_some_and(drawn_paused)
        })
        .map(|(index, effect)| {
            (
                index,
                effect.effect_kind().expect("filtered above"),
                visibility_at(effect, t),
            )
        })
        .collect();
    PausedScene {
        dim_alpha: DIM_ALPHA,
        rect_stroke_px: RECT_STROKE_PX,
        overlays,
        held_full: held_drawn_full(held_index.is_some()),
        held_outline_dashed: held_outline_dashed(held_index.is_some()),
        box_dashed: box_being_drawn_dashed(drawing_box),
    }
}

pub fn playing_scene(fx: &[Fx], t: f64) -> Vec<(usize, EffectKind, f64)> {
    fx.iter()
        .enumerate()
        .filter(|(_, effect)| effect.effect_kind().is_some_and(drawn_while_playing))
        .map(|(index, effect)| {
            (
                index,
                effect.effect_kind().expect("filtered above"),
                visibility_at(effect, t),
            )
        })
        .collect()
}

pub fn plate_for(debt: f64, width_px: f64) -> Option<String> {
    if !plate_shown(width_px) {
        return None;
    }
    let text = plate_text(debt);
    (!text.is_empty()).then_some(text)
}

pub fn plate_text(debt: f64) -> String {
    if debt == 0.0 {
        return String::new();
    }
    let seconds = debt.abs();
    let side = if debt > 0.0 { "behind" } else { "ahead" };
    format!("sound {seconds:.1} s {side}")
}

pub fn plate_shown(width_px: f64) -> bool {
    width_px > PLATE_MIN_PX
}

pub fn room_px(allocated: f64, requested: f64) -> f64 {
    allocated.max(requested)
}

/// How far the sound under the red line is from where the picture is.
pub fn plate_debt_at(fx: &[Fx], t: f64) -> f64 {
    let Some(winner) = fx
        .iter()
        .filter(|effect| {
            effect
                .effect_kind()
                .is_some_and(|kind| fx_record::uses(kind, fx_record::Field::Snd))
        })
        .filter(|effect| !effect.snd.is_empty())
        .filter(|effect| {
            let (from, to) = effect.spans();
            t >= from && t < to
        })
        .min_by(|a, b| a.t.total_cmp(&b.t))
    else {
        return 0.0;
    };
    debt(winner.dur, (t - winner.t).clamp(0.0, winner.dur))
}

/// The rejoin fade: short enough not to hear, long enough not to click (inventory §A.3).
pub const SOUND_DIP_SECONDS: f64 = 0.15;

/// `P.eng.effectMinSeconds`: the shortest an effect band may be dragged down to.
pub const MIN_BAND_SECONDS: f64 = 0.1;

/// §7 (`effects cannot leave the timeline`): where a band lands when one end is dragged to `to`.
pub fn drag_end(t: f64, dur: f64, end: bool, to: f64) -> (f64, f64) {
    if end {
        (t, (to - t).max(MIN_BAND_SECONDS))
    } else {
        // Leading end: the stop holds and the START is what moves.
        let stop = t + dur;
        let start = to.min(stop - MIN_BAND_SECONDS).max(0.0);
        (start, stop - start)
    }
}
