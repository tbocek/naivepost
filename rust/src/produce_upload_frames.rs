//! F5.6 S4: the three frames that fill the image row when nothing was chosen, as moments on the produced clock.

use crate::cut::Seg;

pub const SPREAD_COUNT: usize = 3;

/// Rate applied once (`narration::output_seconds`' rule); the splice's explicit `dur` wins over the footage span.
fn output_length(seg: &Seg) -> f64 {
    let raw = if seg.dur > 0.0 {
        seg.dur
    } else {
        (seg.e - seg.s).max(0.0)
    };
    crate::narration::output_seconds(raw, seg.rate)
}

/// The middles of equal bands over the whole kept span, not per clip; empty when nothing was kept.
pub fn spread_moments(segs: &[Seg]) -> Vec<f64> {
    let kept: Vec<(&Seg, f64)> = segs
        .iter()
        .filter(|seg| seg.ins.is_empty())
        .map(|seg| (seg, output_length(seg)))
        .filter(|(_, len)| *len > 0.0)
        .collect();
    let total: f64 = kept.iter().map(|(_, len)| len).sum();
    if total <= 0.0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(SPREAD_COUNT);
    for band in 0..SPREAD_COUNT {
        let want = total * (2.0 * band as f64 + 1.0) / (2.0 * SPREAD_COUNT as f64);
        let mut walked = 0.0;
        for (seg, len) in &kept {
            if want < walked + len {
                let footage = (seg.e - seg.s).max(0.0);
                out.push(seg.s + (want - walked) * footage / len);
                break;
            }
            walked += len;
        }
    }
    out
}

/// §3.9's `get_frames`: with `at`, a window of the project's `P.project.frameInterval`; an unknown span answers all.
pub fn get_frames(moments: &[f64], from: f64, to: f64, at: Option<f64>, interval: f64) -> Vec<f64> {
    let inside = moments
        .iter()
        .copied()
        .filter(|at| *at >= from && *at < to)
        .collect::<Vec<f64>>();
    let Some(at) = at else {
        return inside;
    };
    let half = interval;
    let mut window = inside
        .into_iter()
        .filter(|moment| (moment - at).abs() <= half)
        .collect::<Vec<f64>>();
    window.sort_by(|a, b| {
        (a - at)
            .abs()
            .partial_cmp(&(b - at).abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    window.truncate(SPREAD_COUNT);
    window
}

pub fn row_entry(at: f64) -> String {
    format!("frame:{at:.1}")
}

pub fn spread_rows(segs: &[Seg]) -> Vec<String> {
    spread_moments(segs)
        .iter()
        .map(|at| row_entry(*at))
        .collect()
}
