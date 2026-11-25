//! F5.4 S1 — which clip contributes cues, and which lines those cues are built from.
//! The rule lives in [`crate::produce_subtitles::cues`]; this says what kind of clip the render holds.

use crate::narrate_screen::SPEECH_CHARS_PER_SECOND;
use crate::narration::Entry;
use crate::produce_render::{Clip, Placed};
use crate::produce_subtitles::{self as subs, Source};

/// A non-empty `source` is an insert or a `copy:<s>` stretch; nothing on screen is [`Source::NoVideo`].
/// A stop holds a frame over footage running on at 1× (§4), so its words are captioned like any footage.
pub fn source_of(clip: &Clip) -> Source {
    if !clip.source.is_empty() {
        return Source::Insert;
    }
    if clip.on_screen <= 0.0 {
        return Source::NoVideo;
    }
    Source::Footage
}

/// S1: the clip's own aligned words on its recording clock, narrator excluded, fixed-transcript spellings.
pub fn words_for(
    clip: &Clip,
    list: &[crate::word_list::Word],
    narrator_sources: &[String],
) -> Vec<subs::Word> {
    if source_of(clip) != Source::Footage {
        return Vec::new();
    }
    let start = clip.seg_s;
    let end = clip.seg_s
        + clip.on_screen
            * if clip.rate.abs() < f64::EPSILON {
                1.0
            } else {
                clip.rate
            };
    list.iter()
        .filter(|word| !narrator_sources.contains(&word.source))
        .filter(|word| word.end > start && word.start < end)
        .map(|word| subs::Word {
            text: word.written.clone(),
            s: (word.start - start).max(0.0),
            e: (word.end - start).min(end - start),
        })
        .collect()
}

/// S1: the cues one clip contributes; the branch order is `subs::cues`' own, this only supplies both halves.
/// A placed line's words are looked up by `entry_index` (else raw words would land over its narration), and
/// `Placed.at` is clip-relative output time while `subs::Cue` works in recording seconds until `on_clock`.
pub fn build(
    clip: &Clip,
    placed: &[Placed],
    entries: &[Entry],
    words: &[subs::Word],
) -> Vec<subs::Cue> {
    let scale = if clip.rate.abs() < f64::EPSILON {
        1.0
    } else {
        clip.rate
    };
    let lines: Vec<Entry> = placed
        .iter()
        .filter_map(|line| {
            let source = entries.get(line.entry_index)?;
            // No take to time it: up for as long as it takes to read, inside the clip.
            let read = source.text.chars().count() as f64 / SPEECH_CHARS_PER_SECOND;
            let room = (clip.on_screen - line.at).max(subs::MIN_SECONDS);
            let shown = if line.speech > 0.0 {
                line.speech
            } else {
                read.min(room)
            };
            Some(Entry {
                s: line.at * scale,
                e: (line.at + shown.max(subs::MIN_SECONDS)) * scale,
                text: source.text.clone(),
                pos: source.pos.clone(),
                ..Default::default()
            })
        })
        .collect();
    subs::cues(source_of(clip), &lines, words, clip.rate)
}
