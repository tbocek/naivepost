//! F1.12 Hand-edit the text (`spec/04-prepare.md`): words deleted in `final.txt` remake the marks at the next
//! Cut ▶, no model asked; matched backwards, so a middle deletion cannot shift the rest.

use std::time::SystemTime;

use crate::edges::{self, Edges};
use crate::layout::Tree;
use crate::textfmt::{self, read_final, Retake};
use crate::tools::mm_ss;
use crate::tools::retakes::RETAKE_CEIL;

/// Past this many words back the text's word was not said (a typo or a rewrite).
pub const KEEP_REACH: usize = 200;

pub const EDITED_NOTE: &str =
    ">>> final.txt was edited after Prepare -- the marks are remade from it, no model asked";

/// No `final.txt` is nothing to read; no `retakes.tsv` means an edit is waiting; equal times are not newer.
pub fn edited(final_mtime: Option<SystemTime>, marks_mtime: Option<SystemTime>) -> bool {
    match final_mtime {
        Some(text) => marks_mtime.is_none_or(|marks| text > marks),
        None => false,
    }
}

/// Join marks and pause markers dropped; a pipe never occurs in a transcript, so a mangled mark goes too.
fn text_words(text: &str) -> Vec<String> {
    let bare = PAUSE_MARK.replace_all(text, " ");
    read_final(bare.as_ref())
        .0
        .into_iter()
        .filter(|word| word != "SEAM")
        .collect()
}

static PAUSE_MARK: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"\(pause [0-9.]+s\)").expect("a fixed pattern"));

/// Walked from the end, since the edit is a deletion: forwards, one mismatch would misalign every word after it.
pub fn keep_mask(words: &[String], out: &[String]) -> (Vec<bool>, usize) {
    let mut kept = vec![false; words.len()];
    let mut extra = 0usize;
    let mut cursor = words.len();
    for wanted in out.iter().rev() {
        let found = (1..=cursor.min(KEEP_REACH)).find(|&back| words[cursor - back] == *wanted);
        match found {
            Some(back) => {
                let k = cursor - back;
                kept[k] = true;
                cursor = k;
            }
            None => extra += 1,
        }
    }
    (kept, extra)
}

/// Each maximal run of dropped words is one mark; no second take, so `again` is nought and `to` the run's end.
pub fn marks_from(times: &[(f64, f64)], kept: &[bool]) -> Vec<Retake> {
    let mut marks = Vec::new();
    let mut run: Option<(usize, usize)> = None;
    for (index, keep) in kept.iter().enumerate().take(times.len()) {
        match (keep, run) {
            (false, None) => run = Some((index, index)),
            (false, Some((first, _))) => run = Some((first, index)),
            (true, Some((first, last))) => {
                marks.push(mark(times, first, last));
                run = None;
            }
            (true, None) => {}
        }
    }
    if let Some((first, last)) = run {
        marks.push(mark(times, first, last));
    }
    marks
}

fn mark(times: &[(f64, f64)], first: usize, last: usize) -> Retake {
    Retake {
        s: times[first].0,
        e: times[last].1,
        again: 0.0,
        to: times[last].1,
        text: String::new(),
        whole: String::new(),
    }
}

#[derive(Debug, Clone, Default)]
pub struct Outcome {
    pub marks: Vec<Retake>,
    pub logs: Vec<String>,
    pub dropped: usize,
    pub refused: bool,
}

/// `edge_of` gives the envelope a session second belongs to ([`crate::edges`]); `None` leaves edges on word times.
pub fn remake<'a>(
    text: &str,
    words: &[String],
    times: &[(f64, f64)],
    mut edge_of: impl FnMut(f64) -> Option<&'a Edges>,
) -> Outcome {
    let (kept, extra) = keep_mask(words, &text_words(text));
    let mut out = Outcome::default();
    out.logs.push(EDITED_NOTE.to_string());
    if extra > 0 {
        out.logs.push(format!(
            "!!! text edit: {extra} word(s) in the text were never said -- left out, there is no sound for them"
        ));
    }

    out.dropped = kept.iter().filter(|keep| !**keep).count();
    if times.is_empty() {
        return out;
    }
    if out.dropped as f64 > RETAKE_CEIL * times.len() as f64 {
        out.logs.push(format!(
            "!!! text edit: {} of {} words removed -- refused, that is not an edit, nothing is marked",
            out.dropped,
            times.len()
        ));
        out.refused = true;
        return out;
    }

    let mut marks = marks_from(times, &kept);
    for mark in marks.iter_mut() {
        mark.text = words
            .iter()
            .zip(times)
            .filter(|(_, (start, _))| *start >= mark.s && *start < mark.to)
            .map(|(word, _)| word.as_str())
            .collect::<Vec<_>>()
            .join(" ");
    }

    let (marks, notes) = edges::place_edges(marks, &[], &mut edge_of, &[]);
    out.logs.extend(notes);
    for mark in &marks {
        out.logs.push(format!(
            ">>> text edit: {}-{} goes ({:?})",
            mm_ss(mark.s),
            mm_ss(mark.to),
            mark.text
        ));
    }
    out.logs.push(format!(
        ">>> text edit: {} of {} words removed in {} stretch(es)",
        out.dropped,
        times.len(),
        marks.len()
    ));
    out.marks = marks;
    out
}

pub fn write_final(tree: &Tree, text: &str) -> Result<(), String> {
    let path = tree.final_txt();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| format!("{}: {err}", parent.display()))?;
    }
    std::fs::write(&path, text).map_err(|err| format!("{}: {err}", path.display()))
}

/// Their fresh mtime stops the next Cut ▶ remaking the same edit.
pub fn write_marks(tree: &Tree, marks: &[Retake]) -> Result<(), String> {
    textfmt::write_retakes(marks, &tree.retakes_tsv())
}

pub(crate) fn source_key(stored: &str) -> String {
    crate::audio_task::source_lane(stored)
}

/// Placed over the whole session by their own file names, stamped with size/mtime so a replaced file's cache misses.
pub(crate) fn session_lanes(tree: &Tree, sources: &[String]) -> Vec<edges::Lane> {
    let named: Vec<(&str, &str)> = sources
        .iter()
        .map(|stored| (stored.rsplit('/').next().unwrap_or(stored), stored.as_str()))
        .collect();
    let names: Vec<&str> = named.iter().map(|(name, _)| *name).collect();
    let offsets = crate::fix_transcripts::placement(&names);
    named
        .iter()
        .zip(offsets)
        .filter_map(|((name, stored), off)| {
            let (size, mtime) = crate::wave_build::stamp_of_stored(tree, stored)?;
            Some(edges::Lane {
                key: source_key(name),
                off,
                size,
                mtime,
            })
        })
        .collect()
}

fn mtime(path: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
}

/// On the session clock, in `final.txt`'s order: Prepare's session word list, else each source's `words.json`
/// placed by file name; the narrator mic is left out (heard, not played).
pub fn session_words(tree: &Tree, sources: &[String]) -> (Vec<String>, Vec<(f64, f64)>) {
    let narrator: Option<String> = crate::project::load(tree.dir()).ok().and_then(|project| {
        project
            .sources
            .iter()
            .find(|source| crate::sources::is_narrator_mic(source))
            .map(|source| source_key(&source.path))
    });
    let keys: Vec<String> = sources
        .iter()
        .map(|source| source_key(source))
        .filter(|key| Some(key) != narrator.as_ref())
        .collect();
    if let Ok(Some(list)) = crate::word_list::load(tree) {
        let listed: Vec<&crate::word_list::Word> = list
            .iter()
            .filter(|word| keys.contains(&word.source) && !word.written.trim().is_empty())
            .collect();
        if !listed.is_empty() {
            return (
                listed.iter().map(|word| word.written.clone()).collect(),
                listed.iter().map(|word| (word.start, word.end)).collect(),
            );
        }
    }
    let hz = crate::transcribe::SAMPLE_RATE as f64;
    let names: Vec<&str> = sources
        .iter()
        .map(|source| source.rsplit('/').next().unwrap_or(source))
        .collect();
    let starts = crate::fix_transcripts::placement(&names);
    let mut placed: Vec<(f64, f64, String)> = Vec::new();
    for (index, source) in sources.iter().enumerate() {
        let key = source_key(source);
        if !keys.contains(&key) {
            continue;
        }
        let Ok(Some(doc)) = crate::requests::read_words(tree, &key) else {
            continue;
        };
        let off = starts.get(index).copied().unwrap_or(0.0);
        for word in doc.words {
            if word.word.trim().is_empty() {
                continue;
            }
            placed.push((
                off + word.start_sample as f64 / hz,
                off + word.end_sample as f64 / hz,
                word.word.clone(),
            ));
        }
    }
    placed.sort_by(|a, b| a.0.total_cmp(&b.0));
    (
        placed.iter().map(|(_, _, word)| word.clone()).collect(),
        placed
            .iter()
            .map(|(start, end, _)| (*start, *end))
            .collect(),
    )
}

/// `None` when the text is not newer than `retakes.tsv`; marks are written unless the edit crossed [`RETAKE_CEIL`].
/// Envelopes move the marks onto the sound where stamped; the words fence the edge either way.
pub fn before_cut(tree: &Tree, sources: &[String]) -> Option<Outcome> {
    let final_mtime = mtime(&tree.final_txt());
    let marks_mtime = mtime(&tree.retakes_tsv());
    if !edited(final_mtime, marks_mtime) {
        return None;
    }
    let Ok(text) = std::fs::read_to_string(tree.final_txt()) else {
        return None;
    };
    let (words, times) = session_words(tree, sources);
    // Nothing was ever spoken: nothing to remake or refuse, and no marks file written over a good one.
    if times.is_empty() {
        return Some(Outcome {
            logs: vec![EDITED_NOTE.to_string()],
            ..Default::default()
        });
    }
    let held = edges::load(tree, &session_lanes(tree, sources));
    let outcome = remake(&text, &words, &times, edges::finder(&held));
    if !outcome.refused {
        // Writing the marks ends the edit: the new mtime answers S2 with "no", so the remake happens once.
        if let Err(reason) = write_marks(tree, &outcome.marks) {
            let mut outcome = outcome;
            outcome.logs.push(format!("!!! text edit: {reason}"));
            outcome.refused = true;
            return Some(outcome);
        }
    }
    Some(outcome)
}
