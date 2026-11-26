//! F3.12 — Clamp to the cut as applied (`spec/06-effects.md` §F3.12, S1..S5).

use crate::cut::{self, Cut, EffectKind, Fx};
use crate::cut_speed;
use crate::fx_record;

/// P.eng.effectMinSurvivingSeconds: a clamped band shorter than this is dropped.
pub const MIN_SURVIVING_SECONDS: f64 = 1.0;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Clamped {
    pub kept: Vec<Fx>,
    /// Point effects with no footage under them, bands under the floor, labels over an insert only.
    pub dropped: usize,
    /// One note per dropped effect, in cut order ([`crate::cut_clamp_line::note`]).
    pub dropped_lines: Vec<String>,
    /// Stops left with no frame to hold, counted in `dropped` too: §9 refuses a stop rather than trimming it.
    pub(crate) dropped_stops: Vec<Fx>,
}

pub fn clamp_to_cut(cut: &Cut) -> Clamped {
    let mut out = Clamped::default();
    for fx in &cut.fx {
        // F3.13: an audio shift names a camera, not footage seconds, so the cut never leaves it homeless.
        if crate::fx_audio_shift::is_shift(fx) {
            out.kept.push(fx.clone());
            continue;
        }
        let Some(kept) = clamp_one(fx, &cut.segs) else {
            out.dropped += 1;
            out.dropped_lines.push(crate::cut_clamp_line::describe(fx));
            if fx_record::is_stop(fx) {
                out.dropped_stops.push(fx.clone());
            }
            continue;
        };
        out.kept.push(kept);
    }
    out
}

/// §9: the seconds of stops the clamp left without a frame, for the caller to refuse.
pub fn refused_stops(clamped: &Clamped) -> Vec<f64> {
    clamped
        .dropped_stops
        .iter()
        .map(|stopped| stopped.t)
        .collect()
}

/// S5's line, verbatim from §F3.12 (em dash U+2014).
pub fn log_line(dropped: usize) -> String {
    format!(
        ">>> {dropped} effect(s) pointed at footage the final cut does not keep \u{2014} dropped"
    )
}

fn clamp_one(fx: &Fx, segs: &[cut::Seg]) -> Option<Fx> {
    let (t0, t1) = fx.spans();

    if t1 <= t0 {
        let inside = segs
            .iter()
            .any(|s| !s.is_insert() && s.s <= t0 && t0 <= s.e);
        return inside.then(|| fx.clone());
    }

    let mut stretches: Vec<(f64, f64)> = segs
        .iter()
        .filter(|seg| !seg.is_insert())
        .map(|seg| (t0.max(seg.s), t1.min(seg.e)))
        .filter(|(from, to)| to > from)
        .collect();
    stretches.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (first, last) = (
        stretches.first()?.0,
        stretches.iter().map(|s| s.1).fold(t0, f64::max),
    );
    let mut kept_seconds = 0.0;
    let mut reached = first;
    for (from, to) in stretches {
        kept_seconds += (to - from.max(reached)).max(0.0);
        reached = reached.max(to);
    }

    let was = t1 - t0; // the band before the cut took a piece off it: the fades are shrunk against this
    if kept_seconds >= was - 1e-9 {
        return Some(fx.clone());
    }
    if kept_seconds < MIN_SURVIVING_SECONDS {
        return None; // S3: too little of it survives to be the effect that was meant
    }
    let (nt0, nt1) = (first, last);

    let mut kept = fx.clone();
    kept.t = nt0;
    kept.dur = nt1 - nt0;
    match fx.effect_kind() {
        Some(
            EffectKind::Zoom
            | EffectKind::Text
            | EffectKind::Svg
            | EffectKind::Volume
            | EffectKind::Label
            | EffectKind::AudioShift,
        ) => {}
        Some(EffectKind::Speed) => {
            if !fx_record::is_stop(fx) {
                let (rate, dur) = cut_speed::clamp_speed(kept.rate, kept.dur);
                kept.rate = rate;
                kept.dur = dur;
            }
        }
        // Nothing this build knows how to trim: leave it where it was rather than lose it.
        None => return Some(fx.clone()),
    }
    let (trans, tout) = shrink_fades(kept.trans, kept.tout, kept.dur, was);
    kept.trans = trans;
    kept.tout = tout;
    Some(kept)
}

/// S4: each fade keeps its share of the band, then [`cut_speed::clamp_fades`] fits both inside (§06-effects §7).
fn shrink_fades(trans: f64, tout: f64, dur: f64, was: f64) -> (f64, f64) {
    let (trans, tout) = if was > 0.0 && dur < was {
        let share = dur / was;
        (trans * share, tout * share)
    } else {
        (trans, tout)
    };
    cut_speed::clamp_fades(trans, tout, dur)
}
