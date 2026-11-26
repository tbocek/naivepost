//! F5.4 Subtitles (`spec/08-produce.md` §F5.4): a clip's cues (S1), the produced clock (S2), translation (S3).

use std::collections::BTreeMap;

use crate::narration::{self, Entry};
use crate::transcribe;

/// P.policy.subtitleBreakSeconds (§10: 0.6): a pause this long ends a cue.
pub const SUBBREAK_SECONDS: f64 = 0.6;

/// P.policy.subtitleRowChars (§10: 42): characters per row; a cue carries two rows.
pub const ROW_CHARS: usize = 42;

/// P.policy.subtitleMaxSeconds (§10: 6): the longest a cue stays up.
pub const MAX_SECONDS: f64 = 6.0;

/// P.policy.subtitleHoldSeconds (§10: 1.2): a shorter gap between cues holds the caption across it.
pub const HOLD_SECONDS: f64 = 1.2;

/// P.policy.subtitleMinSeconds (§10: 0.8): a shorter cue's text folds into the one that follows.
pub const MIN_SECONDS: f64 = 0.8;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Word {
    pub text: String,
    pub s: f64,
    pub e: f64,
}

/// Seconds recording-relative until [`on_clock`] moves them; rows joined by `\n`; `pos` `""` is the bottom.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cue {
    pub s: f64,
    pub e: f64,
    pub text: String,
    pub pos: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Footage,
    Insert,
    NoVideo,
}

/// S1: its narration lines if it has any, else (footage only) its own speech.
pub fn cues(source: Source, lines: &[Entry], words: &[Word], rate: f64) -> Vec<Cue> {
    let spoken: Vec<Cue> = lines
        .iter()
        .filter(|line| !line.text.trim().is_empty())
        .map(|line| Cue {
            s: line.s,
            e: line.e,
            text: line.text.clone(),
            pos: line.pos.clone(),
        })
        .collect();
    if !spoken.is_empty() {
        return spoken;
    }
    if source == Source::Footage {
        word_cues(words, rate)
    } else {
        Vec::new()
    }
}

pub fn word_cues(words: &[Word], rate: f64) -> Vec<Cue> {
    let produced_rate = if rate.abs() < f64::EPSILON { 1.0 } else { rate };
    let scaled: Vec<Word> = words
        .iter()
        .map(|word| Word {
            text: word.text.clone(),
            s: word.s / produced_rate,
            e: word.e / produced_rate,
        })
        .collect();
    let mut out = group(&scaled);
    for cue in out.iter_mut() {
        cue.s *= produced_rate;
        cue.e *= produced_rate;
    }
    out
}

fn group(words: &[Word]) -> Vec<Cue> {
    let mut out: Vec<Cue> = Vec::new();
    let mut current: Vec<&Word> = Vec::new();
    let mut chars = 0usize;
    for word in words {
        if !current.is_empty() {
            let last = current[current.len() - 1];
            // 84 characters fit two rows; 85 closes the cue.
            let long = chars + word.text.chars().count() > 2 * ROW_CHARS;
            // Measured to where this word would end: six seconds, never six plus one more word.
            let over = word.e - current[0].s > MAX_SECONDS;
            if word.s - last.e >= SUBBREAK_SECONDS || long || over {
                flush(&mut out, &mut current, &mut chars);
            }
        }
        chars += word.text.chars().count() + 1;
        current.push(word);
    }
    flush(&mut out, &mut current, &mut chars);
    extend_previous(&mut out);
    out
}

fn flush(out: &mut Vec<Cue>, current: &mut Vec<&Word>, chars: &mut usize) {
    if current.is_empty() {
        return;
    }
    let text = current
        .iter()
        .map(|word| word.text.as_str())
        .filter(|text| !text.trim().is_empty())
        .collect::<Vec<&str>>()
        .join(" ");
    out.push(Cue {
        s: current[0].s,
        e: current[current.len() - 1].e,
        text,
        pos: String::new(),
    });
    current.clear();
    *chars = 0;
}

pub fn extend_previous(cues: &mut Vec<Cue>) {
    let mut kept: Vec<Cue> = Vec::with_capacity(cues.len());
    for cue in cues.drain(..) {
        if !cue.text.trim().is_empty() {
            kept.push(cue);
            continue;
        }
        if let Some(previous) = kept.last_mut() {
            let longest = (cue.e - previous.s).min(MAX_SECONDS);
            previous.e = previous.s + longest.max(0.0);
        }
    }
    *cues = kept;
}

pub fn cue_on_clock(cue: &Cue, produced_start: f64, rate: f64) -> Cue {
    Cue {
        s: produced_start + narration::output_seconds(cue.s, rate),
        e: produced_start + narration::output_seconds(cue.e, rate),
        text: cue.text.clone(),
        pos: cue.pos.clone(),
    }
}

pub fn tidy(cues: &[Cue]) -> Vec<Cue> {
    let mut out: Vec<Cue> = Vec::with_capacity(cues.len());
    for mut cue in cues.iter().cloned() {
        if cue.e < cue.s {
            cue.e = cue.s;
        }
        if let Some(previous) = out.last_mut() {
            if cue.s < previous.e {
                previous.e = cue.s;
            }
            if cue.s - previous.e < HOLD_SECONDS {
                previous.e = cue.s;
            }
            if previous.e - previous.s < MIN_SECONDS {
                // Too short to read even after the hold: its words go with what follows rather than flashing.
                cue.s = previous.s;
                cue.text = format!("{}\n{}", previous.text, cue.text);
                out.pop();
            }
        }
        out.push(cue);
    }
    if let Some(last) = out.last_mut() {
        if last.e - last.s < MIN_SECONDS {
            last.e = last.s + MIN_SECONDS;
        }
    }
    out
}

pub fn wrap(text: &str) -> String {
    if text.contains('\n') {
        return text.to_string();
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return String::new();
    }
    let mut rows: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in &words {
        if current.is_empty() {
            current = word.to_string();
        } else if current.chars().count() + 1 + word.chars().count() <= ROW_CHARS {
            current.push(' ');
            current.push_str(word);
        } else {
            rows.push(std::mem::take(&mut current));
            current = word.to_string();
        }
    }
    if !current.is_empty() {
        rows.push(current);
    }
    if rows.len() > 2 {
        // Three rows or more: balance over two, split at the space nearest the middle.
        let joined = words.join(" ");
        let half = joined.chars().count() / 2;
        let head: String = joined.chars().take(half).collect();
        match head.rfind(' ') {
            Some(at) => rows = vec![joined[..at].to_string(), joined[at + 1..].to_string()],
            None => rows = vec![joined],
        }
    }
    rows.join("\n")
}

pub fn placement(pos: &str) -> Option<&'static str> {
    match pos.trim().to_ascii_lowercase().as_str() {
        "top" => Some(r"{\an8}"),
        "center" | "centre" | "middle" => Some(r"{\an5}"),
        _ => None,
    }
}

/// Cues moved onto the clock the join really made (frame-rounded clips drift); a mismatched list leaves them.
pub fn onto_measured(cues: &[Cue], planned: &[(f64, f64)], actual: &[f64]) -> Vec<Cue> {
    if planned.is_empty() || planned.len() != actual.len() {
        return cues.to_vec();
    }
    let mut starts = Vec::with_capacity(actual.len());
    let mut at = 0.0;
    for length in actual {
        starts.push(at);
        at += length;
    }
    let moved = |t: f64| {
        let clip = planned
            .iter()
            .rposition(|(start, _)| *start <= t + 1e-9)
            .unwrap_or(0);
        t - planned[clip].0 + starts[clip]
    };
    cues.iter()
        .map(|cue| Cue {
            s: moved(cue.s),
            e: moved(cue.e),
            ..cue.clone()
        })
        .collect()
}

/// [`srt_text`] read back; a leading `{\an8}`/`{\an5}` is the placement, and a block that does not read is skipped.
pub fn parse_srt(text: &str) -> Vec<Cue> {
    let stamp = |field: &str| -> Option<f64> {
        let (clock, millis) = field.trim().split_once(',')?;
        let mut parts = clock.split(':');
        let (h, m, s) = (parts.next()?, parts.next()?, parts.next()?);
        Some(
            h.parse::<f64>().ok()? * 3600.0
                + m.parse::<f64>().ok()? * 60.0
                + s.parse::<f64>().ok()?
                + millis.parse::<f64>().ok()? / 1000.0,
        )
    };
    let normalised = text.replace("\r\n", "\n");
    let mut out = Vec::new();
    for block in normalised.split("\n\n") {
        let mut rows = block.lines().skip_while(|row| row.trim().is_empty());
        let (Some(_index), Some(times)) = (rows.next(), rows.next()) else {
            continue;
        };
        let Some((from, to)) = times.split_once("-->") else {
            continue;
        };
        let (Some(s), Some(e)) = (stamp(from), stamp(to)) else {
            continue;
        };
        let mut words = rows.collect::<Vec<_>>().join("\n");
        let mut pos = String::new();
        for (tag, place) in [(r"{\an8}", "top"), (r"{\an5}", "center")] {
            if let Some(rest) = words.strip_prefix(tag) {
                words = rest.to_string();
                pos = place.to_string();
            }
        }
        out.push(Cue {
            s,
            e,
            text: words,
            pos,
        });
    }
    out
}

pub fn srt_text(cues: &[Cue]) -> String {
    let mut out = String::new();
    for (index, cue) in cues.iter().enumerate() {
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            index + 1,
            transcribe::timecode(cue.s),
            transcribe::timecode(cue.e),
            cue_line(cue)
        ));
    }
    out
}

/// WebVTT, the one format a browser shows beside a `<video>` (§1 writes it every render).
pub fn vtt_text(cues: &[Cue]) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for cue in cues {
        out.push_str(&format!(
            "{} --> {}\n{}\n\n",
            vtt_timecode(cue.s),
            vtt_timecode(cue.e),
            cue_line(cue)
        ));
    }
    out
}

fn cue_line(cue: &Cue) -> String {
    match placement(&cue.pos) {
        Some(tag) => format!("{tag}{}", wrap(&cue.text)),
        None => wrap(&cue.text),
    }
}

fn vtt_timecode(secs: f64) -> String {
    transcribe::timecode(secs).replace(',', ".")
}

pub const BATCH: usize = 150;

/// S3: half-open `[first, last)` ranges numbered from 1, so `(0, 150)` holds lines 1 to 150.
pub fn batches(count: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut first = 0;
    while first < count {
        let last = (first + BATCH).min(count);
        out.push((first, last));
        first = last;
    }
    out
}

/// S3's sentence verbatim; the lines carry the track's own numbers, the whole contract.
pub fn message(n: usize, language: &str) -> String {
    format!("TRANSLATE THESE {n} LINES INTO {language}. Answer with {n} lines, numbered as they are here:")
}

pub const REPAIR_MARK: &str = "their numbers do not start at";

pub fn is_repair_request(message: &str) -> bool {
    message.contains(REPAIR_MARK)
}

pub fn numbered(original: &[(usize, String)]) -> String {
    original
        .iter()
        .map(|(number, text)| format!("{number}\t{}", sent_line(text)))
        .collect::<Vec<String>>()
        .join("\n")
}

pub fn sent_text(cue: &Cue) -> String {
    sent_line(&cue.text)
}

fn sent_line(text: &str) -> String {
    // One cue is one numbered entry; a tab would end the numbered line early.
    strip_tag(text).replace('\n', " / ").replace('\t', " ")
}

pub fn numbered_one(number: usize, text: &str) -> String {
    format!("{number}\t{}", sent_line(text))
}

#[derive(Debug, Clone)]
pub struct Batch {
    pub first: usize,
    pub last: usize,
    got: BTreeMap<usize, String>,
}

impl Batch {
    pub fn new(range: (usize, usize)) -> Self {
        Batch {
            first: range.0,
            last: range.1,
            got: BTreeMap::new(),
        }
    }

    /// §3.10: an error names a number this batch never asked for (the caller keeps that line's original) or no text.
    pub fn translate_line(&mut self, n: usize, text: &str) -> Result<(), String> {
        if n < self.first + 1 || n > self.last {
            return Err(format!("no such line number in this batch: {n}"));
        }
        if text.trim().is_empty() {
            return Err(format!("line {n} came back empty"));
        }
        self.got.insert(n, keep_breaks(text).to_string());
        Ok(())
    }

    pub fn missing(&self) -> Vec<usize> {
        (self.first + 1..=self.last)
            .filter(|n| !self.got.contains_key(n))
            .collect()
    }

    pub fn complete(&self) -> bool {
        self.missing().is_empty()
    }

    pub fn ask_again_text(&self, original: &[(usize, String)]) -> String {
        let want = self.missing();
        let wanted: Vec<(usize, String)> = original
            .iter()
            .filter(|(number, _)| want.contains(number))
            .cloned()
            .collect();
        let n = wanted.len();
        format!(
            "TRANSLATE THESE {n} LINES. They are lines of a longer track, so {REPAIR_MARK} 1: answer \
             with {n} lines, each beginning with the number printed in front of it here and a tab.\n\n{}",
            numbered(&wanted)
        )
    }

    pub fn answers(&self) -> &BTreeMap<usize, String> {
        &self.got
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Merge {
    pub lines: Vec<String>,
    pub still_missing: Vec<usize>,
    pub warning: Option<String>,
}

pub fn merge(language: &str, original: &[(usize, String)], got: &BTreeMap<usize, String>) -> Merge {
    let mut lines = Vec::with_capacity(original.len());
    let mut still_missing = Vec::new();
    for (number, text) in original {
        match got.get(number) {
            Some(translated) => lines.push(translated.clone()),
            None => {
                lines.push(sent_line(text).replace(" / ", "\n"));
                still_missing.push(*number);
            }
        }
    }
    let warning =
        (!still_missing.is_empty()).then(|| left_in_the_original(language, &still_missing));
    Merge {
        lines,
        still_missing,
        warning,
    }
}

pub fn left_in_the_original(language: &str, numbers: &[usize]) -> String {
    format!(
        "!!! subtitles: {language}: {} line(s) left in the original ({}) -- the rest of the track is good",
        numbers.len(),
        numbered_inline(numbers)
    )
}

/// §08 §6's re-ask line, said before the second call so a slow round is explained while it runs.
pub fn came_back_missing(language: &str, numbers: &[usize]) -> String {
    format!(
        ">>> subtitles: {language} came back missing line {} -- asking again for {} line(s)",
        numbered_inline(numbers),
        numbers.len()
    )
}

pub fn from_cache_log(language: &str) -> String {
    format!(
        ">>> subtitles: {language} came from the cache -- the same lines were translated before"
    )
}

fn numbered_inline(numbers: &[usize]) -> String {
    numbers
        .iter()
        .map(usize::to_string)
        .collect::<Vec<String>>()
        .join(", ")
}

/// S3: a partial answer cached would be a hit forever, never asking for the missing line again.
pub fn cached(complete: bool) -> bool {
    complete
}

pub fn track_languages(session: &str, ticked: &[String]) -> Vec<String> {
    let own = crate::roles::language_code(session);
    let mut out: Vec<String> = Vec::new();
    for tick in ticked {
        let code = crate::roles::language_code(tick);
        if code.is_empty() || code == own || out.contains(&code) {
            continue;
        }
        out.push(code);
    }
    out
}

/// A leading `{\an8}`/`{\an5}`, braces or not; a brace later in the sentence is punctuation.
fn strip_tag(text: &str) -> String {
    let trimmed = text.trim_start();
    for tag in [r"{\an8}", r"{\an5}"] {
        if let Some(rest) = trimmed.strip_prefix(tag) {
            return rest.trim_start().to_string();
        }
    }
    text.to_string()
}

pub fn keep_placement(original: &Cue, translated: &str) -> (String, bool) {
    let carried = translated.trim_start() != strip_tag(translated).trim_start();
    // Peel until nothing more comes off: a space can hide a second tag behind the first.
    let mut rest = strip_tag(translated);
    loop {
        let trimmed = rest.trim_start();
        if trimmed == rest {
            break;
        }
        let stripped = strip_tag(trimmed);
        if stripped == rest {
            break;
        }
        rest = stripped;
    }
    let text = match placement(&original.pos) {
        Some(tag) => format!("{tag}{rest}"),
        None => rest,
    };
    (text, carried)
}

pub fn keep_breaks(text: &str) -> &str {
    text
}
