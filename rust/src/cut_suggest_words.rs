//! F2.14 §2/§5 — the WORD GATE the ▶ press passes before anything else.

use crate::cut::Cut;
use crate::layout::Tree;
use crate::timeline::Recording;

fn list_with(items: &[&str], joiner: &str) -> String {
    match items.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{}{joiner}{last}", rest.join(", ")),
        Some((last, _)) => (*last).to_string(),
        None => String::new(),
    }
}

/// §1's gate: whether words exist at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Words {
    /// §1 S2: no words (no file, an unreadable file, or an aligner that did not answer `ok`).
    Needed,
    Present,
}

pub const WORDS_NEEDED: &str = "Words needed \u{2013} add them with \u{2710} Captions first";

/// §5's more specific reason, for the two causes that have one.
pub fn reason_for(states: &[WordState]) -> Option<String> {
    let causes = reason_causes(states);
    // No word file anywhere: nothing was transcribed, so §1's plain sentence says it.
    if causes.len() == 1 && causes[0] == "no words.json" {
        return None;
    }
    if causes.is_empty() {
        return None;
    }
    let named = list_with(&causes, " and ");
    let failed = states.len()
        - states
            .iter()
            .filter(|s| matches!(s, WordState::Usable))
            .count();
    Some(format!(
        "{failed} of {} recording(s) have words we cannot use: {named}",
        states.len()
    ))
}

/// §5's causes for these readings, deduplicated, in the order the recordings show them.
fn reason_causes(states: &[WordState]) -> Vec<&'static str> {
    let mut causes: Vec<&'static str> = Vec::new();
    for state in states {
        let cause = match state {
            WordState::Missing => "no words.json",
            WordState::Unreadable => "words.json unreadable",
            WordState::NotAligned => "not aligned",
            WordState::Usable => continue,
        };
        if !causes.contains(&cause) {
            causes.push(cause);
        }
    }
    causes
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordState {
    Missing,
    Unreadable,
    NotAligned,
    Usable,
}

/// §1: `Needed` when any recording the cut depends on has unusable words.
pub fn gate(states: &[WordState]) -> Words {
    if states
        .iter()
        .any(|state| !matches!(state, WordState::Usable))
    {
        Words::Needed
    } else {
        Words::Present
    }
}

/// The recordings on the camera rows the cut shows, in session order.
pub fn depended_recordings(cut: &Cut, recordings: &[Recording]) -> Vec<String> {
    let cams = depended_cam_slots(cut);
    // A recording the cut shows is one on a row the cut shows; a name test alone took a file `cam1` for row two.
    let rows = crate::timeline::rows_for(recordings, cut);
    recordings
        .iter()
        .zip(rows)
        .filter(|(rec, row)| {
            cams.iter()
                .any(|cam| format!("cam{cam}") == rec.base || *cam == *row as i32)
        })
        .map(|(rec, _)| rec.base.clone())
        .collect()
}

pub fn depended_cam_slots(cut: &Cut) -> Vec<i32> {
    let mut cams: Vec<i32> = cut.segs.iter().map(|seg| seg.cam).collect();
    cams.sort_unstable();
    cams.dedup();
    cams
}

pub fn read_word_states(
    tree: &Tree,
    cut: &Cut,
    recordings: &[Recording],
) -> Result<Vec<WordState>, String> {
    let mut states = Vec::new();
    for source in depended_recordings(cut, recordings) {
        states.push(one_state(tree, &source)?);
    }
    Ok(states)
}

fn one_state(tree: &Tree, source: &str) -> Result<WordState, String> {
    // A video hearing another row's sound (04 F1.15) has that row's words.
    let carrier = crate::sync_sound::same_as(tree, source);
    let source = carrier.as_deref().unwrap_or(source);
    // The aligner's words are the cut's, so with them on disk the words are usable whatever `words.json` holds.
    let heard = match crate::requests::read_words(tree, source) {
        // §5's own cause, whatever else is on disk.
        Err(_why) => return Ok(WordState::Unreadable),
        Ok(heard) => heard,
    };
    if let Some(doc) = crate::requests::read_aligned(tree, source)? {
        if !doc.words.is_empty() {
            return Ok(WordState::Usable);
        }
    }
    match heard {
        None => Ok(WordState::Missing),
        Some(words) if words.words.is_empty() => Ok(WordState::Missing),
        Some(_) => Ok(WordState::NotAligned),
    }
}

/// The §1 press seam: whether the press may run, and what to print.
pub fn press_answer(states: &Result<Vec<WordState>, String>) -> (bool, String) {
    match states {
        Err(why) => (
            false,
            format!("{WORDS_NEEDED} \u{2014} the words could not be read: {why}"),
        ),
        Ok(states) if states.is_empty() => (true, String::new()),
        Ok(states) => match gate(states) {
            Words::Present => (true, String::new()),
            Words::Needed => match reason_for(states) {
                Some(more) => (false, format!("{WORDS_NEEDED} \u{2014} {more}")),
                None => (false, WORDS_NEEDED.to_string()),
            },
        },
    }
}
