//! F3.3 (the arithmetic after S4) — the render's pass over the segments, cut where the clock changes.

use crate::cut::{Cut, Fx, Seg};
use crate::cut_speed::{self, Span};
use crate::tools::cutpass::MIN_CLIP_SECONDS;

/// §F3.3 / §08 S3: the render's segments, split at every rate boundary and stamped with its rate.
pub fn sped_segs(segs: &[Seg], fx: &[Fx]) -> Vec<Seg> {
    let spans = cut_speed::rate_spans(fx);
    if spans.is_empty() {
        return segs.to_vec();
    }
    let mut out: Vec<Seg> = Vec::with_capacity(segs.len());
    for seg in segs {
        if !seg.ins.is_empty() || seg.e <= seg.s {
            out.push(seg.clone());
            continue;
        }
        for piece in pieces(seg, &spans) {
            if on_screen(&piece) < MIN_CLIP_SECONDS - 1e-9 {
                continue;
            }
            out.push(piece);
        }
    }
    out
}

pub fn sped_cut(cut_: &Cut) -> Vec<Seg> {
    sped_segs(&cut_.segs, &cut_.fx)
}

/// One segment cut by the spans; a second no span covers stays unstamped, which is ×1.
fn pieces(seg: &Seg, spans: &[Span]) -> Vec<Seg> {
    let mut marks: Vec<f64> = vec![seg.s, seg.e];
    for span in spans {
        for edge in [span.from, span.to] {
            if edge > seg.s && edge < seg.e {
                marks.push(edge);
            }
        }
    }
    marks.sort_by(f64::total_cmp);
    marks.dedup_by(|a, b| (*a - *b).abs() < 1e-9);

    let mut out = Vec::with_capacity(marks.len().saturating_sub(1));
    for pair in marks.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        if to - from < 1e-9 {
            continue;
        }
        let mut piece = seg.clone();
        piece.s = from;
        piece.e = to;
        piece.rate = rate_over(spans, from, to);
        out.push(piece);
    }
    out
}

/// The span covering the piece's middle; every boundary came from the spans, so one middle answers for the piece.
fn rate_over(spans: &[Span], from: f64, to: f64) -> f64 {
    let mid = (from + to) / 2.0;
    spans
        .iter()
        .find(|span| mid >= span.from && mid < span.to)
        .map(|span| span.rate)
        .unwrap_or(1.0)
}

fn on_screen(piece: &Seg) -> f64 {
    (piece.e - piece.s) / cut_speed::applied_rate(piece.rate)
}
