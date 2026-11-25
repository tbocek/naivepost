//! One source read: audio → text → word times → speakers → segments (spec/04-prepare.md F1.3). Spawns nothing:
//! decode length, ASR answer, aligner and turns arrive as arguments.

use crate::layout::Tree;
use crate::requests::{self, Turn, Word, WordsDoc};
use crate::textfmt::{self, Line};

/// S1: the rate `voice16k.wav` is written at and every sidecar's samples are counted in.
pub const SAMPLE_RATE: u64 = 16_000;

pub const MERGE_GAP: f64 = 0.7;

pub const MERGE_MAX_LEN: f64 = 12.0;

/// S6: how long a word may be (`mergeMaxWord`). Parakeet stretches a word's end across the following silence.
pub const MERGE_MAX_WORD: f64 = 2.0;

/// S6: how far away a turn may be and still own a word (`mergeNear`); a word outside every turn goes to the nearest.
pub const MERGE_NEAR: f64 = 1.0;

/// S5/S6: same-speaker turns closer than this (inclusive) are one turn (`diarTurnGap`, `P.eng.turnGapSeconds`).
/// `glue_turns` looks only at the last kept turn, so turns must arrive in time order.
pub const TURN_GLUE: f64 = 0.5;

pub const UNKNOWN: &str = "?";

/// S6: the one voice when diarization found none (`turns.json` is `[]`) but the ASR heard words.
pub const FIRST_SPEAKER: &str = "SPEAKER_00";

pub fn seconds(sample: u64) -> f64 {
    sample as f64 / SAMPLE_RATE as f64
}

pub fn audio_log(base: &str, secs: f64) -> String {
    format!(">>> [{base}] {secs:.1} s of audio")
}

pub fn short_take_log(base: &str, secs: f64) -> String {
    format!(">>> [{base}] {secs:.1} s long -- a start/stop, not a take: written up as silence")
}

pub fn asr_log(base: &str, model: &str) -> String {
    format!(">>> [{base}] ASR ({model})")
}

pub fn asr_done_log(base: &str) -> String {
    format!(">>> [{base}] ASR already done")
}

pub fn align_warning(base: &str, err: &str) -> String {
    format!("!!! [{base}] align: {err} -- the ASR's own times stand")
}

pub fn align_failure(model: &str, err: &str) -> String {
    format!(
        "align: {err}\n\n{model} answers with no word times of its own, so the aligner is the only \
         thing that can time them and this recording cannot be transcribed without it"
    )
}

pub fn segments_log(base: &str, count: usize) -> String {
    format!(">>> [{base}] {count} segments")
}

#[derive(Debug, Clone, PartialEq)]
pub enum Alignment {
    Aligned,
    Skipped,
    Stood,
    Fatal(String),
}

pub fn align_outcome(err: Option<&str>, asr_has_word_times: bool, transcript: &str) -> Alignment {
    let Some(err) = err else {
        return Alignment::Aligned;
    };
    if asr_has_word_times {
        return Alignment::Stood;
    }
    if transcript.trim().is_empty() {
        return Alignment::Skipped;
    }
    Alignment::Fatal(err.to_string())
}

/// S5/S6: turns in seconds with diarized speaker names; same-speaker turns within [`TURN_GLUE`] glue (idempotent).
pub fn glue_turns(turns: &[Turn]) -> Vec<(f64, f64, String)> {
    let mut glued: Vec<(f64, f64, String)> = Vec::with_capacity(turns.len());
    for turn in turns {
        let (start, end) = (seconds(turn.start_sample), seconds(turn.end_sample));
        let speaker = format!("SPEAKER_{:02}", turn.speaker_id);
        match glued.last_mut() {
            Some(previous) if previous.2 == speaker && start - previous.1 <= TURN_GLUE => {
                if end > previous.1 {
                    previous.1 = end;
                }
            }
            _ => glued.push((start, end, speaker)),
        }
    }
    glued
}

/// S6: the turn sharing the most time wins, else the nearest within [`MERGE_NEAR`]; no turns means one voice.
pub fn speaker_of(word_start: f64, word_end: f64, turns: &[(f64, f64, String)]) -> String {
    let mut best = 0.0;
    let mut found = None;
    for (start, end, speaker) in turns {
        let overlap = word_end.min(*end) - word_start.max(*start);
        if overlap > best {
            best = overlap;
            found = Some(speaker);
        }
    }
    if let Some(speaker) = found {
        return speaker.clone();
    }

    let mut nearest = MERGE_NEAR;
    let mut found = None;
    for (start, end, speaker) in turns {
        let away = if *start > word_end {
            *start - word_end
        } else if *end < word_start {
            word_start - *end
        } else {
            0.0
        };
        if away < nearest {
            nearest = away;
            found = Some(speaker);
        }
    }
    if let Some(speaker) = found {
        return speaker.clone();
    }
    if turns.is_empty() {
        return FIRST_SPEAKER.to_string();
    }
    UNKNOWN.to_string()
}

/// S6: a segment ends at a speaker change, a silence over [`MERGE_GAP`], or past [`MERGE_MAX_LEN`].
pub fn segments(words: &[Word], turns: &[(f64, f64, String)]) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut previous_end = 0.0;
    for word in words {
        let start = seconds(word.start_sample);
        let end = seconds(word.end_sample).min(start + MERGE_MAX_WORD);
        let mut speaker = speaker_of(start, end, turns);

        // A word nobody could place keeps the running speaker, borrowed only while the open segment is not.
        let unnamed = out.last().is_some_and(|current| current.speaker == UNKNOWN);
        if speaker == UNKNOWN && !unnamed {
            if let Some(current) = out.last() {
                speaker = current.speaker.clone();
            }
        }
        let open = out.last_mut();
        let breaks = open.as_ref().is_some_and(|current| {
            speaker != current.speaker
                || start - previous_end > MERGE_GAP
                || end - current.start > MERGE_MAX_LEN
        });
        if breaks {
            out.push(Line {
                start,
                end,
                speaker: speaker.clone(),
                text: word.word.clone(),
            });
        } else if let Some(current) = open {
            if current.speaker == UNKNOWN && speaker != UNKNOWN {
                current.speaker = speaker;
            }
            current.text.push(' ');
            current.text.push_str(&word.word);
            current.end = end;
        } else {
            out.push(Line {
                start,
                end,
                speaker: speaker.clone(),
                text: word.word.clone(),
            });
        }
        previous_end = end;
    }
    out
}

pub fn srt_text(lines: &[Line]) -> String {
    let mut out = String::new();
    for (index, line) in lines.iter().enumerate() {
        let tag = if line.speaker == UNKNOWN {
            String::new()
        } else {
            format!("[{}] ", line.speaker)
        };
        out.push_str(&format!(
            "{}\n{} --> {}\n{}{}\n\n",
            index + 1,
            timecode(line.start),
            timecode(line.end),
            tag,
            line.text
        ));
    }
    out
}

pub fn timecode(secs: f64) -> String {
    let secs = secs.max(0.0);
    let whole = secs as u64;
    let millis = ((secs - secs.floor()) * 1000.0 + 0.5) as u64;
    format!(
        "{:02}:{:02}:{:02},{:03}",
        whole / 3600,
        (whole % 3600) / 60,
        whole % 60,
        millis
    )
}

pub fn write_transcript(tree: &Tree, source: &str, lines: &[Line]) -> Result<(), String> {
    textfmt::write_lines(lines, &tree.transcript_tsv(source))?;
    textfmt::write_rows_or_none(&tree.transcript_srt(source), &srt_text(lines))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Passage {
    pub logs: Vec<String>,
    pub segments: Vec<Line>,
}

pub enum Align {
    None,
    Done,
    Failed(String),
}

impl Align {
    fn err(&self) -> Option<&str> {
        match self {
            Align::Failed(err) => Some(err),
            _ => None,
        }
    }
}

pub enum AlignStep {
    Quiet,
    Aligned,
    Warns(String),
    Stops(String),
}

/// S1–S6 for one source; `asr` and `diarize` are asked only when their answer file is absent (resume).
pub fn run<F, D, A>(
    tree: &Tree,
    source: &str,
    duration: f64,
    model: &str,
    align: A,
    asr: F,
    diarize: D,
) -> Result<Passage, String>
where
    F: FnOnce() -> Result<WordsDoc, String>,
    D: FnOnce() -> Result<Vec<Turn>, String>,
    A: FnOnce(&WordsDoc) -> Align,
{
    let mut logs = vec![audio_log(source, duration)];

    // S2: a too-short take is written up as silence and no server is asked, so later steps resume.
    let short = is_short_take(duration);
    if short {
        logs.push(short_take_log(source, duration));
        requests::write_silence(tree, source)?;
    }

    // S3: `words.json` marks resume by existence: an ASR that heard nothing would otherwise be re-asked forever.
    let mut words = requests::read_words(tree, source)?;
    match words {
        Some(_) => logs.push(asr_done_log(source)),
        None if short => {}
        None => {
            logs.push(asr_log(source, model));
            words = Some(asr()?);
            requests::write_words(tree, source, &words.clone().unwrap_or_default())?;
        }
    }
    let words = words.unwrap_or_default();

    let already = tree.words_aligned_json(source).exists();
    let align = if short || already {
        Align::None
    } else {
        align(&words)
    };
    match align_step(source, align, &words, already) {
        AlignStep::Warns(warning) => logs.push(warning),
        AlignStep::Stops(err) => return Err(align_failure(model, &err)),
        AlignStep::Quiet | AlignStep::Aligned => {}
    }

    // S5: `[]` means nobody spoke; failure is fatal on its own.
    let mut turns = requests::read_turns(tree, source)?;
    // Unlinked turns naming two voices or more are heard again once: each window had its own speaker numbers.
    let stale = turns_are_unlinked(tree, source, &turns);
    if (!tree.turns_json(source).exists() || stale) && !short {
        if stale {
            logs.push(format!(
                ">>> [{source}] its speaker turns were written before the windows were linked -- finding the voices again; its fixed transcript and who is who are made again"
            ));
        }
        turns = diarize()?;
        write_turns(tree, source, &turns)?;
        let _ = std::fs::write(turns_linked_path(tree, source), b"");
        if stale {
            let _ = std::fs::remove_file(tree.transcript_fixed_tsv(source));
            let _ = std::fs::remove_file(crate::who::who_path(tree));
        }
        let _ = std::fs::remove_dir_all(tree.diar_scratch(source));
    }

    let aligned = requests::read_aligned(tree, source)?.unwrap_or_default();
    let timed: &[Word] = if aligned.words.is_empty() {
        &words.words
    } else {
        &aligned.words
    };
    let segments = segments(timed, &glue_turns(&turns));
    write_transcript(tree, source, &segments)?;
    logs.push(segments_log(source, segments.len()));
    Ok(Passage { logs, segments })
}

/// S4 as one decision.
pub fn align_step(source: &str, align: Align, words: &WordsDoc, already: bool) -> AlignStep {
    // An answer on disk wins; asking again would redo resumable work.
    if already {
        return AlignStep::Quiet;
    }
    let outcome = align_outcome(align.err(), !words.words.is_empty(), &words.text);
    match outcome {
        Alignment::Aligned => AlignStep::Aligned,
        Alignment::Skipped => AlignStep::Quiet,
        Alignment::Stood => {
            AlignStep::Warns(align_warning(source, align.err().unwrap_or_default()))
        }
        Alignment::Fatal(err) => AlignStep::Stops(err),
    }
}

pub fn turns_linked_path(tree: &Tree, source: &str) -> std::path::PathBuf {
    tree.input_dir(source).join("turns.linked")
}

/// Only with two voices or more: one voice reads the same under any numbering.
pub fn turns_are_unlinked(tree: &Tree, source: &str, turns: &[Turn]) -> bool {
    if !tree.turns_json(source).exists() || turns_linked_path(tree, source).exists() {
        return false;
    }
    let first = turns.first().map(|turn| turn.speaker_id);
    turns.iter().any(|turn| Some(turn.speaker_id) != first)
}

fn write_turns(tree: &Tree, source: &str, turns: &[Turn]) -> Result<(), String> {
    // Through a part file and a rename, so a crash leaves the old file or none, never half an answer read as done.
    requests::write_turns(tree, source, turns)
}

pub fn is_short_take(duration: f64) -> bool {
    requests::is_short(duration, requests::MIN_TAKE_SECONDS)
}
