//! F2.5 (Hush and mix — what the preview hears) — `spec/05-cut.md` F2.5. Computed, not played: see [`mix_at`].

use crate::cut::{Cut, Fx, Seg};

/// F2.5 S5 (`P.eng.maxGain`): the loudest gain the volume property takes.
pub const MAX_GAIN: f64 = 10.0;

/// F2.5 S1: the scene answering for second `t`; `None` for a removed second (the caller keeps its last answer).
pub fn scene_at(segs: &[Seg], t: f64) -> Option<usize> {
    segs.iter().position(|seg| t >= seg.s && t < seg.e)
}

pub fn footage_sound_heard(scene: &Seg) -> bool {
    !scene.mute
}

/// F2.5 S5: how much of `fx` is on at `t` (0..1), ramped over `trans`/`tout`; fades clamp to the effect's length.
pub fn envelope(fx: &Fx, t: f64) -> f64 {
    let (from, to) = fx.spans();
    if t < from || t >= to {
        return 0.0;
    }
    let length = to - from;
    let fin = fx.trans.clamp(0.0, length);
    let fout = fx.tout.clamp(0.0, length - fin);
    let mut alpha = 1.0;
    if fin > 0.0 && t < from + fin {
        alpha = (t - from) / fin;
    }
    if fout > 0.0 && t > to - fout {
        alpha = alpha.min((to - t) / fout);
    }
    alpha.clamp(0.0, 1.0)
}

/// F2.5 S5: every covering volume is multiplied in (`g *= 1 + (gain - 1) × envelope`), held to `0..=MAX_GAIN`.
pub fn gain_under(fx: &[Fx], t: f64) -> f64 {
    let mut gain = 1.0;
    for effect in fx {
        if effect.effect_kind() != Some(crate::cut::EffectKind::Volume) {
            continue;
        }
        let asked = effect.gain.clamp(0.0, crate::fx_record::gain_ceiling());
        gain *= 1.0 + (asked - 1.0) * envelope(effect, t);
    }
    gain.clamp(0.0, crate::fx_record::gain_ceiling())
}

/// F2.5 S5: the first speed covering `t`, flat, or 1; a stop reads 1. Flat over a ramp, since a rate change is a
/// flushing seek and a ramp's stairs would hang the window.
pub fn rate_under(fx: &[Fx], t: f64) -> f64 {
    for effect in fx {
        if effect.effect_kind() != Some(crate::cut::EffectKind::Speed) {
            continue;
        }
        let (from, to) = effect.spans();
        if t >= from && t < to {
            return if effect.rate == 0.0 { 1.0 } else { effect.rate };
        }
    }
    1.0
}

fn first_covering_speed(fx: &[Fx], t: f64) -> Option<&Fx> {
    fx.iter().find(|effect| {
        effect.effect_kind() == Some(crate::cut::EffectKind::Speed) && {
            let (from, to) = effect.spans();
            t >= from && t < to
        }
    })
}

/// §06-effects#2: whether the first Speed covering `t` mutes, silencing the whole bed as the render does.
pub fn bed_silenced_under(fx: &[Fx], t: f64) -> bool {
    first_covering_speed(fx, t)
        .is_some_and(|effect| crate::fx_lane::mute_silences_the_preview(&effect.snd))
}

/// §06-effects#2: whether the first Speed covering `t` wants sound on its own clock, which the preview fakes.
pub fn sound_needs_two_clocks_under(fx: &[Fx], t: f64) -> bool {
    first_covering_speed(fx, t)
        .is_some_and(|effect| !crate::fx_lane::previewable_sound(&effect.snd))
}

/// F2.5 S6: the slider is 0..100, the property 0..1.
pub const VOLUME_DEFAULT: f64 = 1.0;

pub const VOLUME_TIP: &str = "preview volume — the players only; nothing that is rendered, and the same setting wherever it is shown";

pub fn clamp_volume(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}

/// F2.5 S6: the app's one loudness setting, mirrored by every slider; no rendered byte changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreviewVolume {
    value: f64,
}

impl Default for PreviewVolume {
    fn default() -> Self {
        Self::new()
    }
}

impl PreviewVolume {
    pub fn new() -> Self {
        PreviewVolume {
            value: VOLUME_DEFAULT,
        }
    }

    pub fn set_percent(&mut self, percent: f64) {
        self.value = clamp_volume(percent / 100.0);
    }

    pub fn percent(&self) -> f64 {
        self.value * 100.0
    }

    pub fn value(&self) -> f64 {
        self.value
    }
}

pub fn mix_gain(volume: f64, fx_gain: f64) -> f64 {
    (clamp_volume(volume) * fx_gain).clamp(0.0, crate::fx_record::gain_ceiling())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mix {
    /// Muted by property, never by stopping a stream (S2).
    pub footage_muted: bool,
    pub gain: f64,
    pub rate: f64,
    /// The first speed over `t` asked for silence, which `gain` alone cannot tell from a slider at zero.
    pub bed_silenced: bool,
    /// The first speed over `t` wants its own clock; the preview cannot give it, so the caller owes a sentence.
    pub sound_needs_two_clocks: bool,
}

/// F2.5: the per-tick answer, in the spec's order; a removed second leaves `footage_muted` false.
pub fn mix_at(segs: &[Seg], fx: &[Fx], t: f64, volume: f64) -> Mix {
    // The whole bed goes silent through the gain; `footage_muted` is the scene's own mute property (S2).
    let silenced = bed_silenced_under(fx, t);
    let two_clocks = sound_needs_two_clocks_under(fx, t);
    let bed_gain = |volume: f64| -> f64 {
        if silenced {
            0.0
        } else {
            mix_gain(volume, gain_under(fx, t))
        }
    };
    let Some(scene) = scene_at(segs, t) else {
        return Mix {
            footage_muted: false,
            gain: bed_gain(volume),
            rate: rate_under(fx, t),
            bed_silenced: silenced,
            sound_needs_two_clocks: two_clocks,
        };
    };
    let deciding = &segs[scene];
    Mix {
        footage_muted: !footage_sound_heard(deciding),
        gain: bed_gain(volume),
        rate: rate_under(fx, t),
        bed_silenced: silenced,
        sound_needs_two_clocks: two_clocks,
    }
}

/// F2.5 S7: `0:40`, `12:05`; not the padded [`crate::tools::mm_ss`] a model is quoted.
pub fn scene_clock(t: f64) -> String {
    let whole = t.max(0.0) as u64;
    format!("{}:{:02}", whole / 60, whole % 60)
}

pub fn hush_status(base: &str, heard: bool, scene_start: f64) -> String {
    let word = if heard { "heard in" } else { "silent in" };
    format!("{base} is {word} the scene at {}", scene_clock(scene_start))
}

/// §05-cut §1's row sound switch: does any kept scene shown from `row` still play its footage sound?
pub fn row_is_heard_anywhere(cut: &Cut, row: i32) -> bool {
    cut.segs
        .iter()
        .any(|seg| seg.ins.is_empty() && seg.cam == row && footage_sound_heard(seg))
}

/// The row sound switch pressed: flip the footage sound of every kept scene shown from `row`, saying which.
pub fn toggle_row_all(cut: &mut Cut, row: i32, name: &str) -> String {
    let from_row = |seg: &Seg| seg.ins.is_empty() && seg.cam == row;
    if !cut.segs.iter().any(from_row) {
        return format!("{name} is in no scene yet \u{2014} cut something first");
    }
    let on = row_is_heard_anywhere(cut, row);
    let mut changed = 0usize;
    for seg in cut.segs.iter_mut().filter(|seg| from_row(seg)) {
        if seg.mute != on {
            seg.mute = on;
            changed += 1;
        }
    }
    if on {
        format!("{name} sound off for the whole cut \u{2014} {changed} scene(s) changed")
    } else {
        format!("{name} sound is on for the whole cut \u{2014} every scene plays it ({changed} changed)")
    }
}
