//! §06-effects#7-rules — the standing rules of the effects page, `spec/06-effects.md` §7 and
//! `spec/inventory/effects.md` §G.

use crate::cut::Fx;

pub const REACH_SECONDS: f64 = 0.001;

pub const GONE: &str = "that effect is no longer in the cut \u{2014} nothing was changed";

/// §F3.8 S4 (`Edit re-finds the effect by kind and start`): which record a form opened with ✎ Edit is talking about.
pub fn find_by_value(fx: &[Fx], kind: &str, t: f64) -> Option<usize> {
    fx.iter()
        .position(|effect| effect.kind == kind && (effect.t - t).abs() < REACH_SECONDS)
}

pub fn nudge(t: f64, delta: f64) -> f64 {
    t + delta
}
