//! F2.14 Suggest a cut as plain data, guards in, segments and sentences out; the caller persists (F2.13).

use crate::cut::{Cut, Fx, Seg};
use crate::cut_clamp;
use crate::cut_effect_decisions::{self as decisions, Candidate};
pub use crate::cut_suggest_passes::order as passes_switched_on;
use crate::decision_audit;
use crate::timeline;
use crate::tools::{self, cutpass};

// S1: three questions in a fixed order before any model is asked; each refusal is printed verbatim.

/// The spec says only "refused"; a busy bar gets its own sentence saying what to do.
pub const BUSY: &str = "a run is already going \u{2014} stop it before asking for a new cut";
pub const HAND_EDITS: &str =
    "you have hand edits \u{2014} press Revert first for a fresh suggestion";
pub const NO_TIMELINE: &str =
    "run Describe first \u{2014} the suggestion reads the session timeline, and there is none";
pub const NO_VALID_CUT: &str = "no valid cut after 3 attempts";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refuse {
    Busy,
    HandEdits,
    NoTimeline,
}

impl Refuse {
    pub fn said(&self) -> &'static str {
        match self {
            Refuse::Busy => BUSY,
            Refuse::HandEdits => HAND_EDITS,
            Refuse::NoTimeline => NO_TIMELINE,
        }
    }
}

/// The first "no" wins: busy → hand edits → timeline (a run may be about to write the timeline).
pub fn refuse(busy: bool, hand_edits: bool, has_timeline: bool) -> Option<Refuse> {
    if busy {
        return Some(Refuse::Busy);
    }
    if hand_edits {
        return Some(Refuse::HandEdits);
    }
    if !has_timeline {
        return Some(Refuse::NoTimeline);
    }
    None
}

/// A longer silence inside a kept clip is cut out (`P.policy.deadAirMaxSeconds`).
pub const DEAD_AIR_MAX_SECONDS: f64 = 8.0;
pub const DEAD_AIR_KEEP_SECONDS: f64 = 0.5;
/// How far past the first and last word the trimmed span may reach (S2a "within 0.4 s").
pub const TRIM_REACH_SECONDS: f64 = 0.4;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpokenRun {
    pub span: (f64, f64),
    pub first_spoken: f64,
    pub last_spoken: f64,
    /// Edges placed by the sound (F1.11); `None` without an envelope, then the word pad stands in.
    pub placed: Option<(f64, f64)>,
    pub words: Vec<(f64, f64)>,
}

/// S2a: never outside the run (a reach across its end would count the next recording's seconds twice).
pub fn trim_run_to_words(run: &SpokenRun) -> (f64, f64) {
    let (start, end) = run.placed.unwrap_or((
        run.first_spoken - crate::edges::WORD_PAD,
        run.last_spoken + crate::edges::WORD_PAD,
    ));
    let start = start.max(run.span.0);
    (start, end.min(run.span.1).max(start))
}

/// S2a: a kept piece with no spoken word goes; a word counts by its middle; runs with no words keep all.
pub fn drop_wordless(segs: &[(f64, f64)], runs: &[SpokenRun]) -> Vec<(f64, f64)> {
    let middles: Vec<f64> = runs
        .iter()
        .flat_map(|run| {
            run.words
                .iter()
                .map(|(from, to)| (from.max(run.span.0) + to.min(run.span.1)) / 2.0)
        })
        .collect();
    if middles.is_empty() {
        return segs.to_vec();
    }
    segs.iter()
        .filter(|(from, to)| middles.iter().any(|at| at >= from && at < to))
        .copied()
        .collect()
}

pub fn remove_marks(segs: &[(f64, f64)], marks: &[(f64, f64)]) -> (Vec<(f64, f64)>, usize) {
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut taken = 0usize;
    for &(from, to) in segs {
        let mut pieces = vec![(from, to)];
        for &(m_from, m_to) in marks {
            let mut next: Vec<(f64, f64)> = Vec::new();
            let mut ate = false;
            for (p_from, p_to) in pieces {
                if !timeline::spans_overlap((m_from, m_to), (p_from, p_to)) {
                    next.push((p_from, p_to));
                    continue;
                }
                ate = true;
                if m_from > p_from {
                    next.push((p_from, m_from));
                }
                if m_to < p_to {
                    next.push((m_to, p_to));
                }
            }
            pieces = next;
            if ate {
                taken += 1;
            }
        }
        out.extend(pieces.into_iter().filter(|(a, b)| *b > *a));
    }
    (out, taken)
}

/// Only silence strictly longer than `max` goes, `keep` of it stays in front; returns spans and seconds removed.
pub fn remove_dead_air(
    segs: &[(f64, f64)],
    silences: &[(f64, f64)],
    max: f64,
    keep: f64,
) -> (Vec<(f64, f64)>, f64) {
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut removed = 0.0_f64;
    for &(from, to) in segs {
        let mut pieces = vec![(from, to)];
        for &(s_from, s_to) in silences {
            let long = decisions::dead_air_is_cut(s_to - s_from, max);
            let survives = decisions::dead_air_kept(s_to - s_from, max, keep);
            let mut next: Vec<(f64, f64)> = Vec::new();
            for (p_from, p_to) in pieces {
                let lo = s_from.max(p_from);
                let hi = s_to.min(p_to);
                if hi <= lo || !long {
                    next.push((p_from, p_to));
                    continue;
                }
                let cut_from = (lo + survives).min(hi);
                removed += hi - cut_from;
                next.push((p_from, cut_from.min(p_to)));
                if cut_from < p_to {
                    next.push((hi.max(p_from), p_to));
                }
            }
            pieces = next;
        }
        out.extend(pieces.into_iter().filter(|(a, b)| *b > *a));
    }
    (out, removed)
}

pub fn coalesce(segs: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut sorted = segs.to_vec();
    sorted.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (from, to) in sorted {
        match out.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => out.push((from, to)),
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StopWord {
    pub start: f64,
    pub end: f64,
    pub ends_sentence: bool,
}

pub fn ends_sentence(written: &str) -> bool {
    written
        .trim_end()
        .trim_end_matches([
            '"', '\'', ')', ']', '\u{201c}', '\u{201d}', '\u{2019}', '\u{bb}', '\u{ab}',
        ])
        .ends_with(['.', '?', '!', '\u{2026}'])
}

pub fn stop_words(words: &[crate::word_list::Word]) -> Vec<StopWord> {
    let mut sorted: Vec<&crate::word_list::Word> = words.iter().collect();
    sorted.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut carried = false;
    let mut out: Vec<StopWord> = sorted
        .iter()
        .map(|word| {
            if !word.written.is_empty() {
                carried = ends_sentence(&word.written);
            }
            StopWord {
                start: word.start,
                end: word.end,
                ends_sentence: carried,
            }
        })
        .collect();
    for i in 0..out.len().saturating_sub(1) {
        if sorted[i + 1].written.is_empty() {
            out[i].ends_sentence = false;
        }
    }
    out
}

/// S2b: where a kept piece ends a sentence, wait up to `beat` longer, never past the recording, the next word
/// (less [`crate::edges::WORD_PAD`]), the next piece, or where `quiet_until` hears sound again. Returns moved ends.
pub fn breathe_after_stops(
    segs: &[(f64, f64)],
    words: &[StopWord],
    spans: &[(f64, f64)],
    beat: f64,
    quiet_until: &dyn Fn(&StopWord, f64) -> f64,
) -> (Vec<(f64, f64)>, usize) {
    let mut out = segs.to_vec();
    let mut moved = 0usize;
    for i in 0..out.len() {
        let (from, end) = out[i];
        let middle = |word: &StopWord| (word.start + word.end) / 2.0;
        let Some(at) = words
            .iter()
            .rposition(|word| middle(word) >= from && middle(word) < end)
        else {
            continue;
        };
        let last = words[at];
        if !last.ends_sentence || end - last.end >= beat {
            continue;
        }
        let mut limit = end + beat;
        if let Some(span) = spans
            .iter()
            .find(|span| span.0 <= last.start && last.start < span.1)
        {
            limit = limit.min(span.1);
        }
        if let Some(next) = words.get(at + 1) {
            limit = limit.min(next.start - crate::edges::WORD_PAD);
        }
        if let Some(next) = out.get(i + 1) {
            limit = limit.min(next.0);
        }
        limit = quiet_until(&last, limit);
        if limit > end + 1e-3 {
            out[i].1 = limit;
            moved += 1;
        }
    }
    (out, moved)
}

pub fn breath_log(moved: usize, beat: f64) -> String {
    format!(">>> cut by the words: {moved} cut(s) after a full stop wait up to {beat} s before they leave")
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WordsCut {
    pub segs: Vec<(f64, f64)>,
    pub marks_out: usize,
    pub silence_out: f64,
    pub status: String,
    pub log: String,
}

pub fn words_cut(runs: &[SpokenRun], marks: &[(f64, f64)], silences: &[(f64, f64)]) -> WordsCut {
    let trimmed: Vec<(f64, f64)> = runs.iter().map(trim_run_to_words).collect();
    let (unmarked, marks_out) = remove_marks(&trimmed, marks);
    let (kept, silence_out) = remove_dead_air(
        &unmarked,
        silences,
        DEAD_AIR_MAX_SECONDS,
        DEAD_AIR_KEEP_SECONDS,
    );
    let segs = coalesce(&drop_wordless(&kept, runs));
    let total: f64 = segs.iter().map(|(a, b)| b - a).sum();
    WordsCut {
        status: format!("cut by the words: {} segments", segs.len()),
        log: format!(
            ">>> cut by the words: {} stretch(es) taken out, {} of silence, {} segments, {} total",
            marks_out,
            tools::mm_ss(silence_out),
            segs.len(),
            tools::mm_ss(total)
        ),
        segs,
        marks_out,
        silence_out,
    }
}

pub fn has_target(target: f64) -> bool {
    target > cutpass::NO_TARGET
}

pub fn target_block(target: f64) -> String {
    if !has_target(target) {
        return "NO TARGET LENGTH: keep what is worth keeping.".to_string();
    }
    let (low, high) = cutpass::footage_window(target);
    format!(
        "KEEP between {} and {} seconds of footage, in at most {} segments.",
        tools::mm_ss(low),
        tools::mm_ss(high),
        cutpass::max_segments(target)
    )
}

/// The number is stated (§12 entry 13) so the model can keep a deliberate pause by saying so in its WHY.
pub fn dead_air_block(max: f64) -> String {
    format!(
        "SILENCES longer than {} seconds inside a kept clip are cut out afterwards, leaving a short \
         beat: if a longer pause is deliberate, say so in your WHY and it stays.",
        max as i64
    )
}

/// §9: camera rows (1-based) named above the length, target and dead-air lines; one camera, the same message.
pub fn message_over(
    session_len: f64,
    target: f64,
    dead_air_max: f64,
    session_txt: &str,
    rows: &[String],
) -> String {
    let named: Vec<String> = crate::effect_overlap::brief_lines(rows)
        .into_iter()
        .collect();
    let naming = if named.is_empty() {
        String::new()
    } else {
        format!("{}\n\n", named.join("\n"))
    };
    format!(
        "{naming}SESSION LENGTH: {} seconds\n\n{}\n\n{}\n\nSESSION TIMELINE:\n{}",
        session_len as i64,
        target_block(target),
        dead_air_block(dead_air_max),
        session_txt
    )
}

pub fn whole_cut_problems(segs: &[(f64, f64)], target: f64) -> Vec<String> {
    let footage: f64 = segs.iter().map(|(a, b)| b - a).sum();
    let short_scenes: Vec<(f64, f64)> = segs
        .iter()
        .filter(|(a, b)| b - a < cutpass::MIN_SCENE_SECONDS)
        .map(|(a, b)| (*a, b - a))
        .collect();
    let status = cutpass::Status {
        footage,
        window: cutpass::footage_window(target),
        segments: segs.len(),
        min_segments: cutpass::min_segments(target),
        max_segments: cutpass::max_segments(target),
        marks_pending: 0.0,
        dead_air_pending: 0.0,
        short_scenes,
    };
    cutpass::cut_problems(&status)
}

/// A hole the model left closes when no wider than this and somebody talked in it (`P.eng.seamMaxSeconds`).
pub const SEAM_MAX_SECONDS: f64 = 1.5;

#[derive(Debug, Default, Clone)]
pub struct Walk {
    pub talked: Vec<(f64, f64)>,
    pub silences: Vec<(f64, f64)>,
    pub snap_points: Vec<(f64, Candidate)>,
    pub marks: Vec<(f64, f64)>,
    pub words: Vec<(f64, f64)>,
}

/// `P.eng.talkPadSeconds`: a cut a fifth of a second from a word is in the word. Not [`crate::align::PAD`].
pub const TALK_PAD_SECONDS: f64 = 0.2;

pub fn hole_has_speech(gap: (f64, f64), talked: &[(f64, f64)]) -> bool {
    talked.iter().any(|talked| {
        let padded = (talked.0 - TALK_PAD_SECONDS, talked.1 + TALK_PAD_SECONDS);
        timeline::spans_overlap(padded, gap)
    })
}

pub fn spoken_spans(walk: &Walk) -> &[(f64, f64)] {
    if walk.words.is_empty() {
        &walk.talked
    } else {
        &walk.words
    }
}

/// S3: only where somebody talked; closing a quiet hole would join scenes across the speaker's silence.
pub fn close_holes(segs: &[(f64, f64)], talked: &[(f64, f64)], seam_max: f64) -> Vec<(f64, f64)> {
    let mut sorted = coalesce(&[]);
    sorted.extend(coalesced_sorted(segs));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (from, to) in sorted {
        match out.last_mut() {
            Some(last) => {
                let gap = (last.1, from);
                let small = gap.1 - gap.0 <= seam_max;
                let spoken = hole_has_speech(gap, talked);
                if small && spoken {
                    last.1 = to.max(last.1);
                } else {
                    out.push((from, to));
                }
            }
            None => out.push((from, to)),
        }
    }
    out
}

fn coalesced_sorted(segs: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut sorted = segs.to_vec();
    sorted.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    sorted
}

/// S3: outward preferred (§05); none within tolerance leaves the stamp; never carried across a spoken word.
pub fn snap_edge_among(
    candidates: &[(f64, Candidate)],
    stamp: f64,
    outward_is_earlier: bool,
    words: &[(f64, f64)],
) -> f64 {
    let mut best: Option<(f64, f64)> = None;
    for &(point, kind) in candidates {
        let (lo, hi) = (point.min(stamp), point.max(stamp));
        if words.iter().any(|(from, to)| {
            let middle = (from + to) / 2.0;
            middle > lo && middle < hi
        }) {
            continue;
        }
        let outward = if outward_is_earlier {
            point < stamp
        } else {
            point > stamp
        };
        let Some(score) = decisions::edge_score(
            kind,
            point,
            stamp,
            decisions::SNAP_TOLERANCE_SECONDS,
            outward,
        ) else {
            continue;
        };
        let nearer = match best {
            Some((_best_point, best_score)) if best_score > score => continue,
            Some((best_point, best_score))
                if best_score == score && (best_point - stamp).abs() <= (point - stamp).abs() =>
            {
                continue;
            }
            _ => true,
        };
        let _ = nearer;
        best = Some((point, score));
    }
    best.map(|(point, _)| point).unwrap_or(stamp)
}

pub fn effects_line(count: usize) -> String {
    format!(">>> \u{2026}and {count} effect(s): the speeds, the captions and the decorations")
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Applied {
    pub segs: Vec<(f64, f64)>,
    pub kept_inserts: Vec<Seg>,
    pub effects: Vec<Fx>,
    pub log: Vec<String>,
}

fn walk_account(segs: usize, inserts: usize, total: f64) -> String {
    format!(
        "suggested {} segments, {} total",
        segs + inserts,
        tools::mm_ss(total)
    )
}

/// §1 fourth row: mechanical (bounded snaps), explainable in one sentence, and visible afterwards.
pub fn walk_back_audit(walk: &Walk) -> Result<&'static str, String> {
    let mechanical = decisions::SNAP_TOLERANCE_SECONDS > 0.0;
    let explainable = !walk_account(0, 0, 0.0).is_empty();
    let visible = !walk.snap_points.is_empty() || !walk.marks.is_empty();
    if decision_audit::walk_back_admits(mechanical, explainable, visible) {
        return Ok(decision_audit::Home::WalkBack.label());
    }
    let mut failed: Vec<&str> = Vec::new();
    if !mechanical {
        failed.push("not bounded by the snap tolerance");
    }
    if !explainable {
        failed.push("has no one-sentence account of itself");
    }
    if !visible {
        failed.push("leaves nothing on screen afterwards");
    }
    Err(format!(
        "the walk-back cannot run: {} \u{2014} a change like that belongs at `finish`, where the model hears about it",
        failed.join(", ")
    ))
}

/// S3: close holes, snap edges, take marks and dead air out, coalesce, clamp effects (F3.12); inserts untouched.
/// The allow is for the clamp probe: clippy points at the `let` above it, so only the whole function can hold it.
#[allow(clippy::field_reassign_with_default)]
pub fn apply(model_segs: &[(f64, f64)], inserts: &[Seg], fx: &[Fx], walk: &Walk) -> Applied {
    // Measured before anything moves; refused, NOTHING is placed, so no half-walked cut lands.
    if let Err(why) = walk_back_audit(walk) {
        return Applied {
            segs: Vec::new(),
            kept_inserts: Vec::new(),
            effects: Vec::new(),
            log: vec![format!("!!! {why}")],
        };
    }
    let walked = walk_back_spans(model_segs, walk);
    let closed_len = walked.closed_len;
    let moved = walked.moved;
    let segs = walked.segs;
    let kept_inserts: Vec<Seg> = inserts.to_vec();

    let mut probe = Cut::default();
    probe.segs = segs
        .iter()
        .map(|(a, b)| Seg {
            s: *a,
            e: *b,
            ..Default::default()
        })
        .collect();
    probe.fx = fx.to_vec();
    let clamped = cut_clamp::clamp_to_cut(&probe);
    let effects = clamped.kept;

    let total: f64 = segs.iter().map(|(a, b)| b - a).sum::<f64>()
        + kept_inserts.iter().map(|seg| seg.dur).sum::<f64>();
    let mut log = vec![
        format!(
            ">>> {}",
            walk_account(segs.len(), kept_inserts.len(), total)
        ),
        walk_report(closed_len, moved),
        effects_line(effects.len()),
    ];
    log.extend(clamped.dropped_lines.iter().cloned());
    Applied {
        segs,
        kept_inserts,
        effects,
        log,
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Walked {
    pub segs: Vec<(f64, f64)>,
    pub closed_len: usize,
    pub moved: usize,
    pub marks_out: usize,
    pub silence_out: f64,
}

pub fn walk_back_spans(segs: &[(f64, f64)], walk: &Walk) -> Walked {
    let closed = close_holes(segs, spoken_spans(walk), SEAM_MAX_SECONDS);
    let snapped: Vec<(f64, f64)> = closed
        .iter()
        .map(|(from, to)| {
            let start = snap_edge_among(&walk.snap_points, *from, true, &walk.words);
            let end = snap_edge_among(&walk.snap_points, *to, false, &walk.words);
            if end > start {
                (start, end)
            } else {
                (*from, *to)
            }
        })
        .collect();
    // One count per edge; landing where it started is not a move, a mark over gone footage not a removal.
    let moved = snapped
        .iter()
        .zip(closed.iter())
        .map(|((start, end), (from, to))| usize::from(start != from) + usize::from(end != to))
        .sum();
    let (unmarked, marks_out) = remove_marks(&snapped, &walk.marks);
    let (kept, silence_out) = remove_dead_air(
        &unmarked,
        &walk.silences,
        DEAD_AIR_MAX_SECONDS,
        DEAD_AIR_KEEP_SECONDS,
    );
    Walked {
        segs: coalesce(&kept),
        closed_len: closed.len(),
        moved,
        marks_out,
        silence_out,
    }
}

pub fn walk_report(closed_len: usize, moved: usize) -> String {
    format!("walk-back: {closed_len} stretch(es) after closing holes, {moved} edge(s) moved")
}
