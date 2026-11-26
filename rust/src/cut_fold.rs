//! F2.11 (Folds and rows) — `spec/05-cut.md` F2.11; `spec/inventory/cut.md` §B says what a fold is.

use crate::cut::{Cut, Seg};
use crate::cut_hear;
use crate::timeline::{self, Recording, Span};

/// A gap too narrow to draw the − in gets none (§D's `foldMin 20`).
pub const FOLD_MIN_PX: f64 = 20.0;

/// How far inside the neighbouring bar the tape's head and tail badges sit (§D's `killIn 16`), at most its middle.
pub const BADGE_INSIDE_PX: f64 = 16.0;

/// How close to either end of the tape a badge may come: its radius plus pad (§D's `segKill radius 4 pad 3`).
pub const BADGE_PLATE_PX: f64 = 7.0;

/// Folds only hide what the cut dropped: after seconds are given back, a fold keeps only what is still dropped.
pub fn sync_folds(cut: &mut Cut, runs: &[(f64, f64)]) {
    let gaps = dropped_gaps(runs, &cut.segs);
    let mut kept: Vec<[f64; 2]> = Vec::new();
    for fold in &cut.folds {
        for (from, to) in &gaps {
            let (start, end) = (fold[0].max(*from), fold[1].min(*to));
            if end > start && !kept.contains(&[start, end]) {
                kept.push([start, end]);
            }
        }
    }
    kept.sort_by(|a, b| a[0].total_cmp(&b[0]));
    cut.folds = kept;
}

pub fn dropped_gaps(runs: &[(f64, f64)], segs: &[Seg]) -> Vec<(f64, f64)> {
    let mut gaps = Vec::new();
    for (from, to) in runs {
        let mut clips: Vec<(f64, f64)> = segs
            .iter()
            // A spliced card holds no session time; anything else with a length covers footage it did not drop.
            .filter(|seg| seg.e > seg.s && seg.e > *from && seg.s < *to)
            .map(|seg| (seg.s.max(*from), seg.e.min(*to)))
            .collect();
        clips.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut at = *from;
        for (start, end) in clips {
            if start > at {
                gaps.push((at, start));
            }
            at = at.max(end);
        }
        if at < *to {
            gaps.push((at, *to));
        }
    }
    gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
    gaps
}

/// F2.11 S1: a stored fold that overlaps it, not one whose ends match.
pub fn is_folded(folds: &[[f64; 2]], gap: (f64, f64)) -> bool {
    folds.iter().any(|fold| fold[0] < gap.1 && fold[1] > gap.0)
}

/// F2.11 S1: a filmed run with nothing kept in it, which is never folded (that would hide a whole recording).
pub fn whole_run(gap: (f64, f64), runs: &[(f64, f64)], segs: &[Seg]) -> bool {
    runs.iter().any(|(from, to)| {
        let covers = gap.0 <= from + 0.01 && gap.1 >= to - 0.01;
        let kept_here = segs
            .iter()
            .any(|seg| seg.ins.is_empty() && seg.e > *from && seg.s < *to);
        covers && !kept_here
    })
}

/// F2.11 S1: − folds the stretch to a seam, + opens it; returns the status.
pub fn toggle_fold(cut: &mut Cut, gap: (f64, f64)) -> String {
    if is_folded(&cut.folds, gap) {
        // Drop every fold overlapping the gap: one press cannot be expected to leave a second seam behind.
        cut.folds
            .retain(|fold| !(fold[0] < gap.1 && fold[1] > gap.0));
        return unfold_status(gap);
    }
    cut.folds.push([gap.0, gap.1]);
    fold_status(gap)
}

pub fn fold_status(gap: (f64, f64)) -> String {
    span_status("folded", gap)
}

pub fn unfold_status(gap: (f64, f64)) -> String {
    span_status("unfolded", gap)
}

fn span_status(verb: &str, gap: (f64, f64)) -> String {
    format!(
        "{verb} {} \u{2013} {} ({:.1} s)",
        cut_hear::scene_clock(gap.0),
        cut_hear::scene_clock(gap.1),
        gap.1 - gap.0
    )
}

/// F2.11 S1: the gutter badge folds or opens every gap; `runs` tells a hole from a recording nobody cut.
pub fn fold_all(cut: &mut Cut, gaps: &[(f64, f64)], runs: &[(f64, f64)], segs: &[Seg]) -> String {
    if !cut.folds.is_empty() {
        let n = cut.folds.len();
        cut.folds.clear();
        return seams_status("unfolded", n);
    }
    for gap in gaps {
        if !whole_run(*gap, runs, segs) {
            cut.folds.push([gap.0, gap.1]);
        }
    }
    seams_status("folded", cut.folds.len())
}

fn seams_status(verb: &str, n: usize) -> String {
    let word = if n == 1 { "seam" } else { "seams" };
    format!("{verb} {n} {word}")
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Badge {
    pub gap: (f64, f64),
    pub x: f64,
    pub folded: bool,
}

/// F2.11 S1: the badges, x resolved against the laid-out [`Span`]; `folds` says whether a gap wears − or +.
pub fn badges(folds: &[[f64; 2]], runs: &[(f64, f64)], segs: &[Seg], span: &Span) -> Vec<Badge> {
    let bars: Vec<(f64, f64)> = segs
        .iter()
        .filter(|seg| seg.ins.is_empty())
        .map(|seg| (seg.s, seg.e))
        .collect();
    let mut out = Vec::new();
    for gap in dropped_gaps(runs, segs) {
        let folded = is_folded(folds, gap);
        if folded {
            // The seam is where the tape resumes; clamped so the + stays pressable at the front edge.
            let seam = span.x_of(gap.0).clamp(
                BADGE_PLATE_PX,
                (span.total_px() - BADGE_PLATE_PX).max(BADGE_PLATE_PX),
            );
            out.push(Badge {
                gap,
                x: seam,
                folded,
            });
            continue;
        }
        let (x0, x1) = (span.x_of(gap.0), span.x_of(gap.1));
        if x1 - x0 < FOLD_MIN_PX {
            continue;
        }
        // Mid-gap in seconds, not pixels, so a fold elsewhere does not shift the badge.
        let mut x = span.x_of((gap.0 + gap.1) / 2.0);
        // The tape's head or tail sit inside the bar beside them instead, never past its middle.
        if let Some(bar) = opening_bar(&bars, gap) {
            let step = inside_seconds(bar, span.pps);
            x = span.x_of(bar.0 + step);
        } else if let Some(bar) = closing_bar(&bars, gap) {
            let step = inside_seconds(bar, span.pps);
            x = span.x_of(bar.1 - step);
        }
        x = x.clamp(
            BADGE_PLATE_PX,
            (span.total_px() - BADGE_PLATE_PX).max(BADGE_PLATE_PX),
        );
        out.push(Badge { gap, x, folded });
    }
    out
}

/// [`BADGE_INSIDE_PX`] in the clip's seconds, or its middle if nearer, so a badge never passes the far grip.
fn inside_seconds(bar: (f64, f64), pps: f64) -> f64 {
    (BADGE_INSIDE_PX / pps).min((bar.1 - bar.0) / 2.0)
}

/// The first bar, when no kept clip lies before this gap (asked of the footage, not of which side is bigger).
fn opening_bar(bars: &[(f64, f64)], gap: (f64, f64)) -> Option<(f64, f64)> {
    let first = bars.iter().map(|bar| bar.0).fold(f64::INFINITY, f64::min);
    (gap.1 <= first + 0.01)
        .then(|| bars.iter().find(|bar| (bar.0 - gap.1).abs() < 0.01))
        .flatten()
        .copied()
}

/// …or the last bar, when no kept clip lies after it.
fn closing_bar(bars: &[(f64, f64)], gap: (f64, f64)) -> Option<(f64, f64)> {
    let last = bars
        .iter()
        .map(|bar| bar.1)
        .fold(f64::NEG_INFINITY, f64::max);
    (gap.0 >= last - 0.01)
        .then(|| bars.iter().find(|bar| (bar.1 - gap.0).abs() < 0.01))
        .flatten()
        .copied()
}

/// F2.11 S2: nothing coloured on the row and no kept scene shown from it.
pub fn row_is_empty(row: usize, recordings: &[Recording], rows: &[usize], segs: &[Seg]) -> bool {
    let coloured = recordings
        .iter()
        .zip(rows)
        .any(|(_, placed)| *placed == row);
    let shown = segs
        .iter()
        .any(|seg| seg.ins.is_empty() && seg.cam as usize == row);
    !coloured && !shown
}

/// F2.11 S2: take the row away; the rows above come down one, and every scene keeps its `cam`.
pub fn kill_row(
    cut: &mut Cut,
    row: usize,
    recordings: &[Recording],
    rows: &[usize],
) -> Option<String> {
    let drawn = timeline::row_count(recordings, cut);
    // Only an empty row the page draws has a ✕; anything else would spend a floor that held nothing.
    if drawn <= 1 || row >= drawn || !row_is_empty(row, recordings, rows, &cut.segs) {
        return None;
    }
    // The pins above the row come down with it; a pin below it names a row that did not move.
    for placed in cut.rows.values_mut() {
        if *placed > row as i32 {
            *placed -= 1;
        }
    }
    cut.nrows = (drawn - 1) as i32;
    Some(format!("removed the empty row {}", row + 1))
}
