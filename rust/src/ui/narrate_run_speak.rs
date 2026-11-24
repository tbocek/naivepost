//! F4.1 S6 — the speaking half of ▶ Write and speak, over the real wire.

use crate::layout::Tree;
use crate::narrate_run::{self, Speak};
use crate::narrate_tts;
use crate::narration::{self, Entry};

#[derive(Debug, Clone, PartialEq)]
pub struct SpeakRun {
    pub lines: Vec<Line>,
    pub spoken: usize,
    pub cached: usize,
    /// A stop was raised before this line, so the pass ended early and the run says "speaking stopped".
    pub stopped: bool,
    /// §09 §2 S8: audio.cpp was not reached, so the lines after the one that found it down were not asked; how many.
    pub not_asked: usize,
    /// Why the pass stopped asking: the server was down, or the voice changed under it.
    pub halted: Option<Halt>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Halt {
    ServerDown,
    VoiceChanged,
}

/// The refusal a line gets when the voice on disk is no longer the one the pass started with: its take would be
/// the new voice's sound filed under the old voice's key (first rewrite: it was, for every line after the switch).
pub const VOICE_CHANGED: &str = "the voice was changed while the narration was being spoken";

/// One line's verdict, so a refusal can be said with the step and reason the leg already named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// A take arrived: the file it landed in, which is also the proof the server was asked.
    Spoken(std::path::PathBuf),
    /// The line's take was already on disk — the run spends nothing and says so as cached.
    Cached,
    /// A deliberate silence (no words): neither spoken nor cached, so `[`tally`]` counts neither.
    Blank,
    /// The engine refused. The sentence names the model and the reason (spec/00-principles).
    Refused(String),
}

/// Speak every line of a written narration and report the run's two counts.
pub fn speak_lines<F>(entries: &[Entry], cached: impl Fn(&Entry) -> bool, mut speak: F) -> SpeakRun
where
    F: FnMut(&Entry) -> Result<std::path::PathBuf, String>,
{
    let decisions = narrate_run::speak_pass(entries, cached);
    let mut lines = Vec::with_capacity(entries.len());
    let mut stopped = false;
    let mut gone = false;
    let mut halted = None;
    let mut not_asked = 0usize;
    for (entry, decision) in entries.iter().zip(decisions) {
        // ⏹ between lines: the cancel switch is live (§F0.3), so a stop pressed while this pass walks
        // the record ends it HERE instead of spending one more synthesis on a run nobody wants.
        if crate::cancel_leg::cancelled() {
            stopped = true;
            break;
        }
        let line = match decision {
            Speak::SkippedBlank => Line::Blank,
            Speak::SkippedCached => Line::Cached,
            // A server no request reached is not dialled again for every line after it (first rewrite: one refusal,
            // and one dead dial, per line).
            Speak::Synthesize if gone => {
                not_asked += 1;
                continue;
            }
            Speak::Synthesize => match speak(entry) {
                Ok(wav) => Line::Spoken(wav),
                Err(why) => {
                    halted = if crate::server_leg::is_down(&why) {
                        Some(Halt::ServerDown)
                    } else if why == VOICE_CHANGED {
                        Some(Halt::VoiceChanged)
                    } else {
                        None
                    };
                    gone = halted.is_some();
                    Line::Refused(why)
                }
            },
        };
        lines.push(line);
    }
    let spoken = lines
        .iter()
        .filter(|line| matches!(line, Line::Spoken(_)))
        .count();
    let cached_count = lines.iter().filter(|line| **line == Line::Cached).count();
    SpeakRun {
        lines,
        spoken,
        cached: cached_count,
        stopped,
        not_asked,
        halted,
    }
}

/// The one line a pass that found audio.cpp down says about the lines it then left unasked.
pub fn not_asked_log(lines: usize) -> String {
    format!(
        "!!! narrate: no answer came back from audio.cpp \u{2014} {lines} more line(s) not asked; \u{25b6} asks them again"
    )
}

/// The one line a pass whose voice changed under it says about the lines it left unspoken.
pub fn voice_changed_log(lines: usize) -> String {
    format!(
        "!!! narrate: {VOICE_CHANGED} \u{2014} {lines} more line(s) not spoken; \u{25b6} speaks them in the new voice"
    )
}

pub fn dial_line(
    tree: &Tree,
    voice: &str,
    language: &str,
    entry: &Entry,
) -> Result<std::path::PathBuf, String> {
    if !same_voice(&crate::narrate_data::read_voice(tree), voice) {
        return Err(VOICE_CHANGED.to_string());
    }
    let key = narration::key_for(entry, Some(voice));
    let seed = narration::tts_seed(&key);
    match crate::speak_leg::speak(tree, &entry.text, &entry.emotion, seed, &key, language) {
        narrate_tts::Outcome::Take(wav) => Ok(wav),
        narrate_tts::Outcome::Refused(why) => Err(why),
    }
}

pub fn stopped_speaking_log(run: &SpeakRun) -> String {
    narrate_run::spoken_log(run.spoken, run.cached)
}

/// Whether a line ended in a refusal, for the door's log loop.
pub fn refused(line: &Line) -> Option<&str> {
    match line {
        Line::Refused(why) => Some(why),
        _ => None,
    }
}

/// One voice however it is spelled: `own` and `narrator1` are the same slot.
fn same_voice(a: &str, b: &str) -> bool {
    match (
        crate::narrate_rules::narrator_slot(a),
        crate::narrate_rules::narrator_slot(b),
    ) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}
