//! Mark retakes (spec/04-prepare.md F1.9): which stretches of a session were said again and dropped — the flow,
//! S1 gate to S7 file; the tool half is [`crate::tools::retakes`], the edges [`crate::edges`].

use crate::describe::trim_seconds;
use crate::edges::{self, AlignedWord};
use crate::layout::Tree;
use crate::project::{MarkingPass, Project, Source};
use crate::roles::RETAKE_RUNS_POOLED;
use crate::textfmt::{self, Retake};
use crate::tools::retakes::{
    pause_before, Line, Mark, Marks, RETAKE_CEIL, RETAKE_FRAGMENT_SECONDS, RETAKE_MIN_SECONDS,
    RETAKE_PAUSE_SECONDS,
};

pub const STEP: &str = "retakes";

pub const RUNS: usize = RETAKE_RUNS_POOLED as usize;

/// S1 states a count, not a ratio.
pub const MIN_LINES: usize = 4;

pub fn too_few(lines: &[Line]) -> bool {
    lines.len() < MIN_LINES
}

/// S1: the session is too short to hold a retake (not the model answering "nothing").
pub fn empty_marks_log() -> String {
    ">>> retakes: nothing to mark -- the session has fewer than 4 spoken lines".to_string()
}

/// S2: every line numbered with its seconds, speaker and words ("the words themselves are the whole of the evidence"),
/// a marker only for gaps of at least [`RETAKE_PAUSE_SECONDS`], and a separator before each of `source_changes`.
pub fn brief(lines: &[Line], source_changes: &[u32]) -> String {
    let mut out = String::new();
    for line in lines {
        if source_changes.contains(&line.n) {
            out.push_str(SOURCE_CHANGE_LINE);
            out.push('\n');
        }
        let pause = crate::tools::retakes::pause_before(lines, line.n);
        if pause >= RETAKE_PAUSE_SECONDS {
            out.push_str(&format!("        ({}s pause)\n", trim_seconds(pause)));
        }
        out.push_str(&line_row(line));
        out.push('\n');
    }
    out
}

/// One line as the brief and `get_lines` spell it: `   N  [mm:ss.t-mm:ss.t] WHO: words`, on the session clock.
pub fn line_row(line: &Line) -> String {
    format!(
        "{:4}  [{}-{}] {}: {}",
        line.n,
        crate::preview::clock(Some(line.start)),
        crate::preview::clock(Some(line.end)),
        line.who,
        line.text
    )
}

/// The fixed transcript where the fix wrote it, else the recogniser's; rows in the recording's own seconds.
pub fn lane_rows(tree: &Tree, lane: &str) -> Vec<(f64, f64, String, String)> {
    let text = std::fs::read_to_string(tree.transcript_fixed_tsv(lane))
        .or_else(|_| std::fs::read_to_string(tree.transcript_tsv(lane)))
        .unwrap_or_default();
    text.lines()
        .filter_map(|row| {
            let fields: Vec<&str> = row.split('\t').collect();
            if fields.len() < 4 {
                return None;
            }
            let (Ok(start), Ok(end)) = (fields[0].parse::<f64>(), fields[1].parse::<f64>()) else {
                return None;
            };
            Some((start, end, fields[2].to_string(), fields[3..].join("\t")))
        })
        .collect()
}

pub const SOURCE_CHANGE_LINE: &str = "--- the recording stops here; the next one begins ---";

/// S3: deduped on `from`/`to`, so two runs at the same stretch do not double-count against the ceiling.
pub fn dedupe(marks: Vec<Mark>) -> Vec<Mark> {
    let mut out: Vec<Mark> = Vec::new();
    for mark in marks {
        if !out
            .iter()
            .any(|kept| kept.from == mark.from && kept.to == mark.to)
        {
            out.push(mark);
        }
    }
    out.sort_by_key(|mark| (mark.from, mark.to));
    out
}

/// The job's answer, `{"abandoned":[…]}` with 1-based lines, an empty list included, with or without words or a fence.
pub fn is_abandoned_answer(text: &str) -> bool {
    let (Some(open), Some(close)) = (text.find('{'), text.rfind('}')) else {
        return false;
    };
    text.get(open..=close)
        .and_then(|json| serde_json::from_str::<serde_json::Value>(json).ok())
        .is_some_and(|value| {
            value
                .get("abandoned")
                .is_some_and(serde_json::Value::is_array)
        })
}

pub fn parse_answer(json: &str) -> Vec<(u32, u32, u32)> {
    let json = match (json.find('{'), json.rfind('}')) {
        (Some(open), Some(close)) if open < close => &json[open..=close],
        _ => json,
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        // Not JSON at all is no answer, not a crash: the run is set aside (`run_set_aside_log`).
        return Vec::new();
    };
    let Some(rows) = value.get("abandoned").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|row| {
            let from = row.get("from")?.as_u64()? as u32;
            let to = row.get("to")?.as_u64()? as u32;
            // `again` absent or null means "never picked up", which the tool spells 0.
            let again = row.get("again").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            Some((from, to, again))
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Applied { removed: (f64, f64), trimmed: bool },
    Dropped(String),
    Rehear { from: u32, to: u32 },
    Refused(String),
}

impl Outcome {}

/// S4: `repeated_tail` is where the later take starts repeating ([`repeated_tail_match`]). Only a `whole_take`
/// may have `again = 0`: a partial mark with no replacement is usually the model missing the retake.
pub fn verify(
    marks: &Marks,
    from: u32,
    to: u32,
    again: Option<u32>,
    repeated_tail: Option<usize>,
    rephrase: bool,
    whole_take: bool,
) -> Outcome {
    let lines = marks.lines();
    let Some(start) = lines.iter().find(|l| l.n == from).map(|l| l.start) else {
        return Outcome::Refused(format!("line {from} is not in this session"));
    };
    let Some(end) = lines.iter().find(|l| l.n == to).map(|l| l.end) else {
        return Outcome::Refused(format!("line {to} is not in this session"));
    };
    let span = end - start;

    // `again` 0 on anything but the whole take is refused.
    if again.is_none() && !whole_take {
        return Outcome::Refused(format!(
            "lines {from}-{to} claim no replacement, and they are not the whole take -- \
             send the line the attempt comes back at"
        ));
    }

    // Rephrase: the attempt broke off mid-sentence; only a fragment-sized tail goes.
    if rephrase {
        let tail = span.min(RETAKE_FRAGMENT_SECONDS);
        if tail < RETAKE_MIN_SECONDS {
            return Outcome::Dropped(format!(
                "the broken-off tail of lines {from}-{to} leaves {:.2} s -- under {RETAKE_MIN_SECONDS} s \
                 that is a breath",
                tail
            ));
        }
        return Outcome::Applied {
            removed: (end - tail, end),
            trimmed: tail < span,
        };
    }

    let (removed_start, trimmed) = match repeated_tail {
        Some(tail_words) if tail_words > 0 => {
            // Proportional: the exact word-to-second map belongs to the aligner.
            let total = (to - from + 1).max(1) as f64;
            let share = (tail_words as f64 / total).min(1.0);
            (start + share * span * 0.0 + span * (1.0 - share), true)
        }
        _ => (start, false),
    };
    let removed = (removed_start, end);
    if removed.1 - removed.0 < RETAKE_MIN_SECONDS {
        return Outcome::Dropped(format!(
            "lines {from}-{to} leave {:.2} s to remove -- under {RETAKE_MIN_SECONDS} s that is a \
             breath, not an attempt",
            removed.1 - removed.0
        ));
    }
    Outcome::Applied { removed, trimmed }
}

/// `P.eng.repeatShare`, applied as `ceil(share × words)`, so a 3-word attempt must be found whole.
pub const REPEAT_SHARE: f64 = 0.7;

/// `P.eng.repeatSkip`: words that may be stepped over inside one repeat.
pub const REPEAT_SKIP: usize = 3;

/// S4: where `b` starts repeating `a`, by [`word_matches`], up to [`REPEAT_SKIP`] skips (each spends a word on both
/// sides), and at least [`REPEAT_SHARE`] matched; ASR of one sentence twice rarely agrees letter for letter.
pub fn repeated_tail_match(a: &[String], b: &[String]) -> Option<usize> {
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let need = (a.len() as f64 * REPEAT_SHARE).ceil() as usize;
    let max_skips = REPEAT_SKIP;

    for start in 0..b.len() {
        let mut matched = 0usize;
        let mut skips = 0usize;
        let mut ai = 0usize;
        let mut bi = start;
        while ai < a.len() && bi < b.len() {
            if word_matches(&a[ai], &b[bi]) {
                matched += 1;
                ai += 1;
                bi += 1;
                continue;
            }
            if skips >= max_skips {
                break;
            }
            skips += 1;
            ai += 1;
            bi += 1;
        }
        if matched >= need {
            return Some(start);
        }
    }
    None
}

/// S4: equal, a shared prefix of at least 3 bytes, or one edit apart; nothing looser.
pub fn word_matches(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    if prefix_shared(a, b, 3) {
        return true;
    }
    one_edit_apart(a, b)
}

fn prefix_shared(a: &str, b: &str, bytes: usize) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() < bytes || b.len() < bytes {
        return false;
    }
    a[..bytes] == b[..bytes]
}

fn one_edit_apart(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() == b.len() {
        return a.iter().zip(b).filter(|(x, y)| x != y).count() <= 1;
    }
    if a.len() + 1 == b.len() {
        return shorter_fits(a, b);
    }
    if b.len() + 1 == a.len() {
        return shorter_fits(b, a);
    }
    false
}

fn shorter_fits(short: &[u8], long: &[u8]) -> bool {
    let mut i = 0usize;
    let mut skipped = false;
    while i < short.len() {
        if short[i] == long[if skipped { i + 1 } else { i }] {
            i += 1;
            continue;
        }
        if skipped {
            return false;
        }
        skipped = true;
    }
    true
}

/// S4: both attempts are re-transcribed and the mark asked about again.
pub fn reheat(from: u32, to: u32) -> Outcome {
    Outcome::Rehear { from, to }
}

/// S5: adjacent marks merge too, or the stretch count would lie about what the cut does.
pub fn merge_marks(marks: Vec<Mark>) -> Vec<Mark> {
    let mut sorted = marks;
    sorted.sort_by(|a, b| {
        a.removed
            .0
            .partial_cmp(&b.removed.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut out: Vec<Mark> = Vec::new();
    for mark in sorted {
        match out.last_mut() {
            Some(last) if mark.removed.0 <= last.removed.1 => {
                if mark.removed.1 > last.removed.1 {
                    last.removed.1 = mark.removed.1;
                }
                last.trimmed = true;
            }
            _ => out.push(mark),
        }
    }
    out
}

/// S5: both edges through F1.11's `edges::place_edges`; `edge_of` names the recording whose envelope answers.
pub fn place_edges<'a>(
    marks: Vec<Retake>,
    words: &[AlignedWord],
    edge_of: impl FnMut(f64) -> Option<&'a edges::Edges>,
    spoken: &[(f64, f64)],
) -> (Vec<Retake>, Vec<String>) {
    edges::place_edges(marks, words, edge_of, spoken)
}

/// S6: strictly more than [`RETAKE_CEIL`]; exactly at the ceiling is not over it ("more than 40 %").
pub fn over_ceiling(marked_seconds: f64, speech_seconds: f64) -> bool {
    if speech_seconds <= 0.0 {
        return false;
    }
    marked_seconds / speech_seconds > RETAKE_CEIL
}

pub fn ceiling_refusal(marked_seconds: f64, speech_seconds: f64) -> String {
    format!(
        "!!! retakes: {} of {} of speech called abandoned -- refused, nothing is marked",
        m_ss(marked_seconds),
        m_ss(speech_seconds)
    )
}

pub fn m_ss(seconds: f64) -> String {
    let whole = seconds.max(0.0).round() as u64;
    format!("{}:{}", whole / 60, format_args!("{:02}", whole % 60))
}

pub fn written_log(stretches: usize, speech_seconds: f64) -> String {
    format!(
        ">>> retakes: {stretches} abandoned stretch(es), {} of speech, kept out of the cut",
        m_ss(speech_seconds)
    )
}

/// S7: in the format Cut reads; `again_seconds` is where each kept attempt begins (0.0 for a dropped take).
/// An empty list writes an empty file: it tells the next step the pass ran and found nothing (§F1.9).
pub fn write_marks(
    tree: &Tree,
    marks: &[Mark],
    texts: &[String],
    again_seconds: &[f64],
) -> Result<usize, String> {
    let rows: Vec<Retake> = marks
        .iter()
        .enumerate()
        .map(|(index, mark)| Retake {
            s: mark.removed.0,
            e: mark.removed.1,
            again: again_seconds.get(index).copied().unwrap_or(0.0),
            to: mark.removed.1,
            text: texts.get(index).cloned().unwrap_or_default(),
            whole: String::new(),
        })
        .collect();
    textfmt::write_retakes(&rows, &tree.retakes_tsv())?;
    Ok(rows.len())
}

pub fn nothing_found_log() -> String {
    crate::tools::retakes::no_retakes_log().to_string()
}

/// The ▶ handler's call; silent when the policy names a different pass (F1.10). The whole pass runs through
/// [`crate::retakes_ask::run_pass`]; even a failure writes `retakes.tsv`, whose presence tells Cut the pass ran.
pub fn press_marking(
    tree: &Tree,
    project: &Project,
    pass: MarkingPass,
    say: &mut dyn FnMut(&str),
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut tell = |line: String, out: &mut Vec<String>| {
        say(&line);
        out.push(line);
    };
    if pass != MarkingPass::Retakes {
        return Vec::new();
    }
    let lines = spoken_lines(tree, project);
    let speech = speech_seconds(&lines);
    if too_few(&lines) {
        // S1: nothing to mark, but the file is still owed.
        if let Err(error) = write_marks(tree, &[], &[], &[]).map(|_| ()) {
            {
                tell(
                    format!("!!! retakes: could not write the marks file -- {error}"),
                    &mut out,
                );
                return out;
            }
        }
        {
            tell(empty_marks_log(), &mut out);
            return out;
        }
    }
    let paths = match crate::settings::from_environment() {
        Some(paths) => paths,
        None => return vec![brief_log(&lines)],
    };
    let conf = match crate::settings::read(&paths) {
        Ok(conf) => conf,
        Err(reason) => {
            // An unreadable settings file is reported, not guessed past; the empty file is still owed.
            tell(
                format!("!!! retakes: the settings could not be read -- {reason}"),
                &mut out,
            );
            if let Err(error) = write_marks(tree, &[], &[], &[]) {
                tell(
                    format!("!!! retakes: could not write the marks file -- {error}"),
                    &mut out,
                );
            }
            return out;
        }
    };
    // Every line the pass speaks is said as it is spoken, beside the pass's own exchange lines.
    let _ = speech;
    if let Err(reason) = crate::retakes_ask::run_pass(tree, project, &paths, &conf, &mut |line| {
        tell(line.to_string(), &mut out)
    }) {
        tell(format!("!!! retakes: {reason}"), &mut out);
        if let Err(error) = write_marks(tree, &[], &[], &[]) {
            tell(
                format!("!!! retakes: could not write the marks file -- {error}"),
                &mut out,
            );
        }
    }
    out
}

#[allow(
    dead_code,
    reason = "the live leg says this from `retakes_ask::briefing_log`, which also knows the seams"
)]
fn brief_log(lines: &[Line]) -> String {
    let pauses = lines
        .iter()
        .filter(|line| pause_before(lines, line.n) >= RETAKE_PAUSE_SECONDS)
        .count();
    format!(
        ">>> retakes: briefing on {} spoken lines, {pauses} pause(s) of {RETAKE_PAUSE_SECONDS} s or more",
        lines.len()
    )
}

/// Numbered across every source in project order, on the session clock (`retakes.tsv` is read in session seconds):
/// an attempt at the end of one file and its retake at the start of the next is the case the pass exists for.
pub fn spoken_lines(tree: &Tree, project: &Project) -> Vec<Line> {
    let placed = crate::fix_session::placed_sources(project);
    let mut out: Vec<Line> = Vec::new();
    for source in &project.sources {
        let lane = lane_of(source);
        let off = placed
            .iter()
            .find(|placed| placed.base == lane)
            .map_or(0.0, |placed| placed.start);
        for (start, end, who, text) in lane_rows(tree, &lane) {
            let n = out.len() as u32 + 1;
            out.push(Line {
                n,
                start: start + off,
                end: end + off,
                who,
                text,
            });
        }
    }
    out
}

/// The sum of the lines' spans, not wall clock: silence cannot be abandoned.
pub fn speech_seconds(lines: &[Line]) -> f64 {
    lines
        .iter()
        .map(|line| (line.end - line.start).max(0.0))
        .sum()
}

fn lane_of(source: &Source) -> String {
    crate::audio_task::source_lane(&source.path)
}

/// Nothing when the marking pass is not retakes (F1.10). `marks` are already verified; the caller measures both
/// seconds so the ceiling test and the log line see the same numbers.
pub fn stage_marking(
    pass_is_retakes: bool,
    lines: &[Line],
    marks: &[Mark],
    marked_seconds: f64,
    speech_seconds: f64,
) -> Vec<String> {
    if !pass_is_retakes {
        return Vec::new();
    }
    if too_few(lines) {
        return vec![empty_marks_log()];
    }
    if over_ceiling(marked_seconds, speech_seconds) {
        // S6: refuse everything, and still write the empty file.
        return vec![ceiling_refusal(marked_seconds, speech_seconds)];
    }
    if marks.is_empty() {
        return vec![nothing_found_log()];
    }
    vec![written_log(marks.len(), speech_seconds)]
}
