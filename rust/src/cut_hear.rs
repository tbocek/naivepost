//! F2.5 (Hush and mix — what the preview hears) — `spec/05-cut.md` F2.5.
//!
//! The scene under the line decides whether its camera's own sound is heard, the effects over it how loud and at what
//! rate; a row's gutter switch turns that camera's sound off for the whole cut (F2.10). [`mix_at`] answers a whole
//! tick. The mix is computed, not played: what is testable is the arithmetic the player is handed. (Cut lanes, a
//! file's window on a row of its own with a sound pipeline each, are gone, 2026-11-22.)

use crate::cut::{Cut, Fx, Seg};

/// F2.5 S5 (`P.eng.maxGain`): the loudest any gain may be asked for; what the volume property will take.
pub const MAX_GAIN: f64 = 10.0;

/// F2.5 S1: the scene whose hearing answers for session second `t`, or `None` for a removed second
/// (the caller keeps its previous answer).
pub fn scene_at(segs: &[Seg], t: f64) -> Option<usize> {
    segs.iter().position(|seg| t >= seg.s && t < seg.e)
}

/// F2.5 S2: is the picture's own sound heard in this scene?
pub fn footage_sound_heard(scene: &Seg) -> bool {
    !scene.mute
}

/// F2.5 S5: how much of `fx` is doing its thing at `t`, as 0..1, with a straight ramp over `trans` in
/// and `tout` out; a fade of 0 is a hard cut.
///
/// Each fade is clamped to what is left of the effect, so overlong fades still read 1 in the middle.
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

/// F2.5 S5: how loud second `t` is, as a linear gain: every covering volume effect is MULTIPLIED in
/// (`g *= 1 + (gain - 1) × envelope`), never leaving `0..=MAX_GAIN`. Rates average instead ([`rate_under`]).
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

/// F2.5 S5: the rate the PREVIEW runs at `t`: the first speed effect covering it, flat, or 1.
///
/// - A stop (`rate` 0) reads 1: ×0 is not a clip any encoder can build.
/// - Overlapping speeds take the FIRST here (the render averages); it stays flat over a ramp because a
///   rate change is a flushing seek and a ramp's stairs ten times a second hang the window.
///
/// [`crate::cut::Seg::rate`] is the render planner's answer (F5.2) and is not asked here.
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

/// §06-effects#2 (`mute mutes the preview`): is the FIRST Speed covering `t` one whose sound answer is
/// `mute`? Rule: [`crate::fx_lane::mute_silences_the_preview`]. It silences THE WHOLE BED, separate
/// recordings included, as [`crate::render_fx::mute_expr`] does in the render.
/// The first Speed covering `t`, if any: the one walk [`rate_under`] and [`bed_silenced_under`] share (§A.3).
fn first_covering_speed(fx: &[Fx], t: f64) -> Option<&Fx> {
    fx.iter().find(|effect| {
        effect.effect_kind() == Some(crate::cut::EffectKind::Speed) && {
            let (from, to) = effect.spans();
            t >= from && t < to
        }
    })
}

pub fn bed_silenced_under(fx: &[Fx], t: f64) -> bool {
    first_covering_speed(fx, t)
        .is_some_and(|effect| crate::fx_lane::mute_silences_the_preview(&effect.snd))
}

/// §06-effects#2 (`the two 1× sound answers cannot be previewed`): is the FIRST Speed covering `t` one
/// whose sound needs a clock of its own? Rule: [`crate::fx_lane::previewable_sound`]; lets the preview
/// say it is faking.
pub fn sound_needs_two_clocks_under(fx: &[Fx], t: f64) -> bool {
    first_covering_speed(fx, t)
        .is_some_and(|effect| !crate::fx_lane::previewable_sound(&effect.snd))
}

/// F2.5 S6: how loud the players are when nothing has been said. The slider is 0..100, the property 0..1.
pub const VOLUME_DEFAULT: f64 = 1.0;

/// F2.5 S6: the control's tooltip, `spec/inventory/cut.md` verbatim.
pub const VOLUME_TIP: &str = "preview volume — the players only; nothing that is rendered, and the same setting wherever it is shown";

/// F2.5 S6: the slider's 0..100 held to what a gain means.
pub fn clamp_volume(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}

/// F2.5 S6: the app's one loudness setting, mirrored by every slider, never copied into a preview.
///
/// It changes no rendered byte: the render mixes at recorded levels (`spec/08-produce.md`).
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

    /// A slider's value (0..100, step 1) written as the one number.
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

/// F2.5 S6: the gain one pipeline is asked for: slider and cut's own, multiplied and held to [`MAX_GAIN`].
pub fn mix_gain(volume: f64, fx_gain: f64) -> f64 {
    (clamp_volume(volume) * fx_gain).clamp(0.0, crate::fx_record::gain_ceiling())
}

/// F2.5: everything one tick of the preview asks its players to do, in one value.
///
#[derive(Debug, Clone, PartialEq)]
pub struct Mix {
    /// The footage's own sound at this second: muted BY PROPERTY, never by stopping a stream (S2).
    pub footage_muted: bool,
    /// The gain every pipeline is asked for: slider × the cut's own (S5 + S6), capped at [`MAX_GAIN`].
    pub gain: f64,
    /// The rate the preview runs at (S5): the first speed effect over `t`, or 1.
    pub rate: f64,
    /// Whether the first speed effect over `t` asked for silence ([`bed_silenced_under`]); `gain` alone
    /// cannot tell that from a slider turned to zero.
    pub bed_silenced: bool,
    /// Whether the first speed effect over `t` asked for sound on its own clock
    /// ([`sound_needs_two_clocks_under`]); the preview cannot give it, so the caller owes a sentence.
    pub sound_needs_two_clocks: bool,
}

/// F2.5: the whole per-tick answer, composed in the spec's order.
///
/// A removed second (`scene_at` is `None`) changes nothing: `footage_muted` stays false. `volume` is the app's ONE
/// preview volume ([`PreviewVolume::value`]).
pub fn mix_at(segs: &[Seg], fx: &[Fx], t: f64, volume: f64) -> Mix {
    // The whole bed goes silent together via the gain. `footage_muted` is NOT set: it is the scene's own
    // mute property (S2) and `preview_sound::report_mute_change` logs per change of it.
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

/// F2.5 S7: a session second the way the Cut page writes one — `0:40`, `12:05`.
///
/// Not [`crate::tools::mm_ss`], the padded form a model is quoted; the two spellings are on purpose.
pub fn scene_clock(t: f64) -> String {
    let whole = t.max(0.0) as u64;
    format!("{}:{:02}", whole / 60, whole % 60)
}

/// F2.10 S2's wording: the status a scene's sound badge leaves behind, e.g. "2026-09-16 17-26-20 is silent in the
/// scene at 0:40".
pub fn hush_status(base: &str, heard: bool, scene_start: f64) -> String {
    let word = if heard { "heard in" } else { "silent in" };
    format!("{base} is {word} the scene at {}", scene_clock(scene_start))
}

/// §05-cut §1's per-row sound switch: does any kept scene shown from `row` still play that row's own
/// footage sound? That is the scene's `mute` property (S2), not a listed lane.
pub fn row_is_heard_anywhere(cut: &Cut, row: i32) -> bool {
    cut.segs
        .iter()
        .any(|seg| seg.ins.is_empty() && seg.cam == row && footage_sound_heard(seg))
}

/// §05-cut §1's per-row sound switch, pressed: silence the footage's own sound in every kept scene shown
/// from `row`, or bring it back, and say which happened.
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
