//! §06-effects §1 — the effect record's field table.

use crate::cut::{EffectKind, Fx};
use crate::cut_hear;

/// One row of §1's table; `Words` and `Source` are the file's `text` and `src` keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// Total length including the fades: the bar's width.
    Dur,
    Trans,
    Tout,
    Ease,
    Cx,
    Cy,
    Hf,
    Wf,
    Stay,
    Rate,
    Snd,
    Gain,
    Words,
    Source,
    Cam,
}

/// §1 transcribed once, so a form never disagrees with the render.
pub fn uses(kind: EffectKind, field: Field) -> bool {
    use EffectKind as K;
    use Field as F;
    match field {
        // `t` needs no row: every effect happens at a session second.
        F::Dur => true,
        F::Trans | F::Tout | F::Ease => !matches!(kind, K::Label | K::AudioShift),
        F::Cx | F::Cy | F::Hf => matches!(kind, K::Zoom | K::Text | K::Svg),
        F::Wf => matches!(kind, K::Text | K::Svg),
        F::Stay => matches!(kind, K::Zoom),
        F::Rate | F::Snd => matches!(kind, K::Speed),
        F::Gain => matches!(kind, K::Volume),
        F::Words => matches!(kind, K::Text | K::Label),
        F::Source => matches!(kind, K::Svg),
        F::Cam => matches!(kind, K::Zoom | K::AudioShift),
    }
}

/// Linear is the empty string, so a file this build touched reads as one it never wrote.
pub const LINEAR_EASE: &str = "";

/// §1: a stop is a speed of rate nought, not a seventh kind.
pub fn is_stop(fx: &Fx) -> bool {
    fx.effect_kind() == Some(EffectKind::Speed) && fx.rate == 0.0
}

/// `P.eng.maxGain`, read from [`crate::cut_hear`]: playbin's own ceiling.
pub fn gain_ceiling() -> f64 {
    cut_hear::MAX_GAIN
}

/// Every volume does; another kind rides nothing.
pub fn rides_whole_bed(fx: &Fx) -> bool {
    fx.effect_kind() == Some(EffectKind::Volume)
}

pub const NEW_EFFECT_SECONDS: f64 = 2.0;

/// `"speed"`, never `"stop"`: `parse` folds both into Speed, and a second name for one kind would drift.
fn spell(kind: EffectKind) -> &'static str {
    match kind {
        EffectKind::Zoom => "zoom",
        EffectKind::Speed => "speed",
        EffectKind::Text => "text",
        EffectKind::Svg => "svg",
        EffectKind::Volume => "volume",
        EffectKind::Label => "label",
        EffectKind::AudioShift => crate::fx_audio_shift::KIND,
    }
}

/// The words the `EFFECT_ITEMS` labels carry, so status line and dropdown agree.
pub fn label_of(kind: EffectKind) -> &'static str {
    match kind {
        EffectKind::Zoom => "Zoom",
        EffectKind::Speed => "Speed",
        EffectKind::Text => "Text",
        EffectKind::Svg => "Image",
        EffectKind::Volume => "Volume",
        EffectKind::Label => "Label",
        EffectKind::AudioShift => "Audio shift",
    }
}

pub fn blank(kind: EffectKind, at: f64, dur: f64) -> Fx {
    Fx {
        kind: spell(kind).to_string(),
        t: at,
        dur,
        ..Default::default()
    }
}

pub fn record_into(cut: &mut crate::cut::Cut, kind: EffectKind, at: f64, dur: f64) -> Fx {
    let made = blank(kind, at, dur);
    cut.fx.push(made.clone());
    made
}

/// Recording goes through `ui::record_edit`, so the undo clause holds (F2.13).
pub fn recorded_status(kind: EffectKind) -> String {
    format!(
        "{} recorded \u{2014} \u{21b6} Undo takes it back",
        label_of(kind)
    )
}
