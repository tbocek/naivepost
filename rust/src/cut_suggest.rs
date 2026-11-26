//! §05-cut#8 (`Suggest`, bullet 3) — `spec/05-cut.md` §8.

use crate::cut::EffectKind;
use crate::roles;
use crate::timeline;
use crate::tools;

pub const THINKING_RETRY_LOG: &str =
    ">>> suggest: the model spent the whole call thinking and wrote nothing \
                                      \u{2014} asking again with thinking off";

pub const WEB_TOOLS_WITHDRAWN_LOG: &str = ">>> suggest: asking again without the web tools";

pub fn thinking_after_empty_reply(reply_was_all_reasoning: bool, attempt: u32) -> bool {
    if attempt <= 1 {
        return crate::prompts::thinking("cut");
    }
    roles::cut_retry_thinking(reply_was_all_reasoning, reply_was_all_reasoning)
}

pub fn offers_web(rejections: u32) -> bool {
    roles::cut_attempt_web(rejections + 1)
}

pub const THINKING_STATUS: &str = "thinking over the whole session";

pub const PROGRESS_FLOOR_SECONDS: f64 = 0.02;

pub fn progress(moments: usize, at: f64, total: f64) -> String {
    format!(
        "{moments} moments, at {} of {}",
        tools::mm_ss(at),
        tools::mm_ss(total)
    )
}

pub fn place_progress(last_closed_end: f64, shown: f64) -> f64 {
    last_closed_end.max(PROGRESS_FLOOR_SECONDS).max(shown)
}

/// `P.eng.suggestFallbackSegments`: the denominator when a reply's segments have no readable end.
pub const SUGGEST_FALLBACK_SEGMENTS: usize = 20;

pub fn fallback_fraction(moments: usize) -> f64 {
    (moments as f64 / SUGGEST_FALLBACK_SEGMENTS as f64).clamp(PROGRESS_FLOOR_SECONDS, 1.0)
}

pub fn progress_fraction(moments: usize, through: f64, span: f64) -> f64 {
    if span > 0.0 && through > 0.0 {
        return (through / span).clamp(PROGRESS_FLOOR_SECONDS, 1.0);
    }
    fallback_fraction(moments)
}

pub fn pulses(shown: f64, segments_closed: usize) -> bool {
    segments_closed == 0 && shown <= PROGRESS_FLOOR_SECONDS
}

pub fn drop_unfilmed(segs: Vec<(f64, f64)>, runs: &[(f64, f64)]) -> (Vec<(f64, f64)>, usize) {
    let filmed = |from: f64, to: f64| {
        runs.iter()
            .any(|run| timeline::spans_overlap((from, to), *run))
    };
    let total = segs.len();
    let kept: Vec<(f64, f64)> = segs
        .into_iter()
        .filter(|(start, end)| filmed(*start, start + 0.001) && filmed(end - 0.001, *end))
        .collect();
    let dropped = total - kept.len();
    (kept, dropped)
}

pub fn dropped_log(attempt: u32, dropped: usize) -> String {
    format!(">>> suggest attempt {attempt}: {dropped} segment(s) dropped for having no footage")
}

#[derive(Debug, Clone, PartialEq)]
pub enum Fault {
    /// A number outside the session; its wording is [`past_end_fault`].
    PastEnd(u32),
    Quoted(String),
}

impl Fault {
    /// Out of range first, then the check's own, which `cut_problems` already ranks.
    fn rank(&self) -> u8 {
        match self {
            Fault::PastEnd(_) => 0,
            Fault::Quoted(_) => 1,
        }
    }

    fn said(&self) -> String {
        match self {
            Fault::Quoted(said) => said.clone(),
            Fault::PastEnd(claimed) => past_end_fault(*claimed),
        }
    }
}

pub fn answer(faults: &[Fault]) -> String {
    let ordered = worst_first(faults.to_vec());
    let said: Vec<String> = ordered.iter().map(Fault::said).collect();
    said.join("; ")
}

pub fn worst_first(faults: Vec<Fault>) -> Vec<Fault> {
    let mut sorted = faults;
    // Stable, so equally bad faults keep the model's order and a reply does not shuffle between runs.
    sorted.sort_by_key(|fault| fault.rank());
    sorted
}

pub fn past_end_fault(claimed: u32) -> String {
    let (minutes, seconds) = (claimed / 100, claimed % 100);
    format!(
        "{claimed} is not a second: a stamp [{minutes}:{seconds:02}] is mm*60+ss, {}",
        minutes * 60 + seconds
    )
}

pub fn is_speed_effect(kind: EffectKind) -> bool {
    matches!(kind, EffectKind::Speed)
}

pub fn streamed(text: &str, key: &str) -> Option<(usize, Option<f64>)> {
    // The last `"key": [`, spaced or compact (`"segments":[`).
    let quoted = format!("\"{key}\"");
    let body = text
        .match_indices(&quoted)
        .filter_map(|(at, _)| {
            let after = text[at + quoted.len()..].trim_start().strip_prefix(':')?;
            after.trim_start().strip_prefix('[')
        })
        .last()?;

    let mut closed = 0;
    let mut last_end: Option<f64> = None;
    // The object being read, from its `{`, so a `}` reads its own object, not the last brace anywhere.
    let mut object_start: Option<usize> = None;
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (index, ch) in body.char_indices() {
        if in_string {
            // Inside a string every brace is text: only the escape and the closing quote matter.
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' => {
                depth += 1;
                if depth == 1 {
                    object_start = Some(index);
                }
            }
            '[' => depth += 1,
            '}' | ']' if depth > 0 => depth -= 1,
            // An unlabelled `]` at depth 0 ends the array; an empty one means no progress, so the page keeps pulsing.
            ']' if closed == 0 => return None,
            ']' => break,
            _ => {}
        }
        // Depth back at 0 closed one object: its `end` is the progress; one with none leaves the last standing.
        if ch == '}' && depth == 0 {
            closed += 1;
            let start = object_start.take().unwrap_or(0);
            last_end = end_of(&body[start..=index]).or(last_end);
        }
    }
    Some((closed, last_end))
}

fn end_of(object: &str) -> Option<f64> {
    let at = object.find("\"end\":")? + "\"end\":".len();
    let digits: String = object[at..]
        .chars()
        .skip_while(|c| c.is_whitespace())
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    digits.parse().ok()
}
