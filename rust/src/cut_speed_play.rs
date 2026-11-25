//! F3.3 — the preview's reading of a speed, apart from the render's: one flat rate per second (§06 §2), and for a
//! stop two seconds per moment, the clock's and the frame's.

use crate::cut::{EffectKind, Fx};
use crate::cut_speed;

/// §2: the mean rate of every ⏩ Speed covering `t`, as stored; not [`crate::cut_speed::rate_at`]'s stairs, each of
/// which would be a flushing seek. A stop contributes 0, which [`crate::cut_speed::applied_rate`] reads back to 1.
pub fn flat_rate_at(fx: &[Fx], t: f64) -> f64 {
    let covering: Vec<f64> = bands(fx)
        .filter(|(from, to, rate)| *from <= t && t < *to && *rate > 0.0)
        .map(|(_, _, rate)| rate)
        .collect();
    if covering.is_empty() {
        return cut_speed::applied_rate(stop_mean(fx, t));
    }
    cut_speed::applied_rate(covering.iter().sum::<f64>() / covering.len() as f64)
}

/// §F3.3 S4: the stop covering `t`; the earliest wins when two overlap, as everywhere here.
pub fn still_band_at(fx: &[Fx], t: f64) -> Option<(f64, f64)> {
    bands(fx)
        .filter(|(from, to, rate)| *rate <= 0.0 && *from <= t && t < *to)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(from, to, _)| (from, to))
}

/// The second whose frame belongs on the panel: inside a stop its first second, else `t`.
pub fn picture_second(fx: &[Fx], clock: f64) -> f64 {
    match still_band_at(fx, clock) {
        Some((start, _)) => start,
        None => clock,
    }
}

/// One tick's advance at `from`'s flat rate; here so `preview` stays cut-agnostic, and never a backwards step.
pub fn advance(fx: &[Fx], from: f64, elapsed: f64) -> f64 {
    from + elapsed * flat_rate_at(fx, from).max(0.0)
}

/// Every speed record as `(start, end, rate)`, so both doors share one idea of what a speed covers.
fn bands(fx: &[Fx]) -> impl Iterator<Item = (f64, f64, f64)> + '_ {
    fx.iter()
        .filter(|effect| effect.effect_kind() == Some(EffectKind::Speed))
        .filter(|effect| effect.dur > 0.0)
        .map(|effect| (effect.t, effect.t + effect.dur, effect.rate))
}

/// 0 when a stop covers `t` (so [`crate::cut_speed::applied_rate`] answers 1), 1 when nothing covers it.
fn stop_mean(fx: &[Fx], t: f64) -> f64 {
    if still_band_at(fx, t).is_some() {
        0.0
    } else {
        1.0
    }
}
