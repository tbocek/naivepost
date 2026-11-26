//! F4.1 ▶ Write and speak (`spec/07-narrate.md` F4.1) — the run's own decisions, with no window in them.

use crate::cut::NO_CUT_YET;
use crate::narrate_rewrite::{clips_to_write, log_line, why};
pub use crate::narrate_rules::voice_is_captions as voice_is_captions_only;
use crate::narration::{Entry, Narration};

pub const NO_SESSION_TIMELINE: &str = "run Transcript first \u{2014} no session timeline";

/// S1: the first thing ▶ says when it will not run, or `None` when every gate is open.
pub fn refuse(busy: bool, has_cut: bool, has_session_timeline: bool) -> Option<String> {
    if busy {
        return Some(crate::run::PAUSING.to_string());
    }
    if !has_cut {
        return Some(NO_CUT_YET.to_string());
    }
    if !has_session_timeline {
        return Some(NO_SESSION_TIMELINE.to_string());
    }
    None
}

pub const JOB_NARRATION: &str = "narration";
pub const JOB_SPEAKING: &str = "speaking";
pub const JOBS: usize = 2;
/// S3: the wait before the first clip closes is named, or it reads as hung.
pub const STAGE_THINKING: &str = "thinking about it";

pub fn writing(written: usize, of: usize) -> String {
    format!("writing {written}/{of} clips")
}

pub fn written_log(clips: usize) -> String {
    format!(">>> narration written for {clips} clips")
}

pub const SPEAKING_STATUS: &str = "narration written \u{2014} speaking it";

pub fn captions_only_done(clips: usize) -> String {
    format!("narrate: captions only \u{2014} {clips} line(s) written, none spoken")
}

pub fn spoken_log(spoken: usize, cached: usize) -> String {
    format!("    narrate: {spoken} line(s) spoken, {cached} already in the cache")
}

pub const DONE_SPOKEN: &str =
    "narration ready and spoken \u{2014} \u{25b6} the preview hears it in place";

pub fn stopped_status(stage: &str) -> String {
    format!("{stage} stopped")
}

pub fn failed_status(stage: &str) -> String {
    format!("{stage} failed \u{2014} see log")
}

/// Which clips get a line and what the log says about why, decided before any call.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub clips: Vec<(f64, f64)>,
    /// One of the four §F4.1 S3 lists.
    pub why: String,
    pub log: String,
    /// True ends the run right after the write (S5).
    pub captions_only: bool,
}

pub fn plan_run(rewrite: bool, clips: &[(f64, f64)], narration: &Narration, voice: &str) -> Plan {
    let without = crate::narrate_rewrite::indexes_without_line(clips, narration);
    let reason = why(
        rewrite,
        &without,
        clips.len(),
        narration.entries.len(),
        lines_off_cut(clips, narration),
    );
    Plan {
        // Toggle on: every clip; off: those with no line. A clip left silent on purpose is not asked (12 §3.24).
        clips: crate::narrate_rewrite::clips_to_write(rewrite, clips, narration),
        why: reason.clone(),
        log: log_line(&reason, written_count(rewrite, clips, narration)),
        captions_only: voice_is_captions_only(voice),
    }
}

fn written_count(rewrite: bool, clips: &[(f64, f64)], narration: &Narration) -> usize {
    clips_to_write(rewrite, clips, narration).len()
}

pub fn lines_off_cut(clips: &[(f64, f64)], narration: &Narration) -> usize {
    narration
        .entries
        .iter()
        .filter(|entry| !clips.iter().any(|(s, e)| *s == entry.s && *e == entry.e))
        .count()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speak {
    SkippedBlank,
    SkippedCached,
    Synthesize,
}

/// S6's per-line checkpoint rule: skip blank text or a cached wav, otherwise synthesize.
pub fn speak_line(text: &str, cached_wav_exists: bool) -> Speak {
    if text.trim().is_empty() {
        return Speak::SkippedBlank;
    }
    if cached_wav_exists {
        return Speak::SkippedCached;
    }
    Speak::Synthesize
}

#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub start: f64,
    pub end: f64,
    pub at: f64,
    pub text: String,
    pub emotion: String,
}

/// A line for a clip left silent on purpose is not landed: the person's choice stands (12 §3.24).
pub fn fold_written(record: &Narration, written: &[Written]) -> Narration {
    let mut folded = record.clone();
    for line in written
        .iter()
        .filter(|line| !record.left_silent(line.start, line.end))
    {
        folded
            .entries
            .retain(|entry| !(entry.s == line.start && entry.e == line.end));
        folded
            .silent
            .retain(|sil| !(sil.s == line.start && sil.e == line.end));
        folded.entries.push(Entry {
            s: line.start,
            e: line.end,
            at: line.at,
            text: line.text.clone(),
            emotion: line.emotion.clone(),
            pos: String::new(),
            roll: 0,
        });
    }
    folded.sort();
    folded
}

pub fn speak_pass(record: &[Entry], cached: impl Fn(&Entry) -> bool) -> Vec<Speak> {
    record
        .iter()
        .map(|entry| speak_line(&entry.text, cached(entry)))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    NothingWritten,
    Spoken { written: usize, spoken: usize },
}

impl Outcome {
    pub fn status(&self) -> String {
        match self {
            Outcome::NothingWritten => {
                "!!! narrate: no usable answer \u{2014} nothing was written".to_string()
            }
            Outcome::Spoken { .. } => DONE_SPOKEN.to_string(),
        }
    }
}

/// §F4.1 S4: the run's lines for the clips it was `asked` to write, the page's current lines for every other clip,
/// in time order, so a line typed while the model answered stands.
pub fn landed_over(
    record: &crate::narration::Narration,
    now: &[crate::narration::Entry],
    asked: &[(f64, f64)],
) -> crate::narration::Narration {
    let in_asked = |entry: &crate::narration::Entry| {
        asked
            .iter()
            .any(|(s, e)| (entry.s - s).abs() < 1e-6 && (entry.e - e).abs() < 1e-6)
    };
    let mut entries: Vec<crate::narration::Entry> = record
        .entries
        .iter()
        .filter(|entry| in_asked(entry))
        .cloned()
        .collect();
    entries.extend(now.iter().filter(|entry| !in_asked(entry)).cloned());
    entries.sort_by(|a, b| {
        (a.s, a.at)
            .partial_cmp(&(b.s, b.at))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    crate::narration::Narration {
        entries,
        ..record.clone()
    }
}

#[cfg(test)]
mod smoke {
    use crate::narration::Narration;
    #[test]
    fn module_is_wired() {
        assert_eq!(super::JOBS, 2);
        let w = super::Written {
            start: 0.0,
            end: 1.0,
            at: 0.5,
            text: "x".into(),
            emotion: String::new(),
        };
        let folded = super::fold_written(&Narration::default(), &[w]);
        assert_eq!(folded.entries.len(), 1);
        assert_eq!(
            super::speak_pass(&folded.entries, |_| false),
            [super::Speak::Synthesize]
        );
        assert_eq!(
            super::speak_pass(&folded.entries, |_| true),
            [super::Speak::SkippedCached]
        );
    }
}
