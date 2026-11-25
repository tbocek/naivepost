//! The prompt bench: one heading row and one text box holding everything the models are told, in pipeline order
//! (§04-prepare#1-screen). Row 0 is the project's User Context; rows 1–12 are the prompts.

use crate::{
    prepare,
    project::Project,
    roles,
    settings::{self, Paths},
    tools::describe,
};

/// §1's "✎ = edited on this machine"; the pencil alone is unreadable at window scale, hence the word.
pub const EDITED_MARK: &str = "\u{270e} edited";

/// One row: its on-screen name and storage key; an empty key is the User Context, which has no file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub title: &'static str,
    pub key: &'static str,
}

pub const ROWS: [Row; 13] = [
    Row {
        title: "User Context",
        key: "",
    },
    Row {
        title: "System context",
        key: "system",
    },
    Row {
        title: "Describe",
        key: "describe",
    },
    Row {
        title: "Transcript",
        key: "fix",
    },
    Row {
        title: "Retakes",
        key: "retake",
    },
    Row {
        title: "Text edit",
        key: "textedit",
    },
    Row {
        title: "Cut",
        key: "cut",
    },
    Row {
        title: "Captions",
        key: "captions",
    },
    Row {
        title: "Speed",
        key: "speed",
    },
    Row {
        title: "Effects",
        key: "effects",
    },
    Row {
        title: "Narration",
        key: "narrate",
    },
    Row {
        title: "Translate",
        key: "translate",
    },
    Row {
        title: "Upload text",
        key: "youtube",
    },
];

/// "‹Name› prompt" for a prompt, the plain name for the User Context.
pub fn title(row: &Row) -> String {
    if is_context(row) {
        return row.title.to_string();
    }
    format!("\u{2039}{}\u{203a} prompt", row.title)
}

/// Whether this row is the User Context: no key, so nothing to differ from and nothing for Reset to restore (§1).
pub fn is_context(row: &Row) -> bool {
    row.key.is_empty()
}

/// Which row the bench shows; the User Context by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bench {
    pub selected: usize,
}

impl Default for Bench {
    fn default() -> Self {
        Self::new()
    }
}

impl Bench {
    pub fn new() -> Self {
        Self { selected: 0 }
    }

    pub fn row(&self) -> &'static Row {
        &ROWS[self.selected]
    }

    /// An index off the end is ignored: a stale widget, and a panic in the UI thread is worse.
    pub fn select(&mut self, index: usize) {
        if index < ROWS.len() {
            self.selected = index;
        }
    }
}

pub fn shows_mark(row: &Row, edited: bool) -> bool {
    !is_context(row) && edited
}

pub fn shows_reset(row: &Row, edited: bool) -> bool {
    shows_mark(row, edited)
}

/// Whether this machine holds this row's wording; an unreadable prompts folder answers "no".
pub fn edited(paths: &Paths, row: &Row) -> bool {
    if is_context(row) {
        return false;
    }
    settings::stored_prompt(paths, row.key)
        .ok()
        .flatten()
        .is_some()
}

/// What the text box holds: the project's note for row 0, else this machine's text or the shipped wording.
pub fn text(paths: &Paths, project: &Project, row: &Row) -> String {
    if is_context(row) {
        return project.context.clone();
    }
    settings::stored_prompt(paths, row.key)
        .ok()
        .flatten()
        .unwrap_or_else(|| shipped(row))
}

/// The fenced ``` block of `spec/prompts/<key>.md`; empty when missing or unreadable.
pub fn shipped(row: &Row) -> String {
    crate::prompts::shipped_text(row.key).unwrap_or_default()
}

/// Store what was typed, every keystroke (§1: no Save button); text equal to the shipped wording writes nothing.
pub fn store(paths: &Paths, project: &mut Project, row: &Row, text: &str) -> Result<(), String> {
    if is_context(row) {
        project.context = text.to_string();
        return Ok(());
    }
    settings::prompt_file_ok(row.key)?;
    settings::write_prompt(paths, row.key, text, &shipped(row))?;
    Ok(())
}

/// Drop this machine's override. The User Context answers `None` and changes nothing: clearing it would lose data.
pub fn reset(paths: &Paths, row: &Row) -> Result<Option<String>, String> {
    if is_context(row) {
        return Ok(None);
    }
    settings::clear_prompt(paths, row.key)?;
    Ok(Some(shipped(row)))
}

/// The picker's rows: the plain prompt names ("Describe"), as `spec/img/04-prompt-picker.png` draws them.
pub fn picker_rows() -> Vec<(usize, String)> {
    ROWS.iter()
        .enumerate()
        .map(|(index, row)| (index, row.title.to_string()))
        .collect()
}

/// Spelled out because ✎ alone does not say where the text went; on one line to match §6 character for character.
pub const KEPT_TIP: &str =
    "Your wording is kept in ~/.config/naivepost/prompts, so a newer built-in prompt will not replace it. Reset puts it back.";

pub const RESET_TIP: &str = "Put the built-in wording back";

pub const UNCHANGED_TIP: &str = "This is the built-in wording, unchanged";

/// The User Context never gets the live tip: it has no built-in wording.
pub fn reset_tip(row: &Row, edited: bool) -> &'static str {
    if shows_reset(row, edited) {
        RESET_TIP
    } else {
        UNCHANGED_TIP
    }
}

/// The heading's tooltip: what the job gets and what it answers (§04-prepare#6).
pub fn tooltip(row: &Row) -> String {
    match row.key {
        "" => "What kind of video this is, who is in it, what they were doing, how names are \
            spelled, how long it should run, what has to end up in it.\n\nSent with every \
            request this project makes — the frame describer, the transcript fixer, the cut \
            and its three passes, the narration, the upload text — and it outranks the prompts \
            below, which are written to be true of any session. Left empty, nothing is sent."
            .to_string(),
        "system" => "The formats every job works to: the three kinds of line, which clock a \
            request stamps them on, and that the answer is read by a machine.\n\nSent in front \
            of every prompt below, so a fact about this tool is written once instead of in each \
            of them."
            .to_string(),
        "describe" => format!(
            "{} frames per request, plus the last {} descriptions and up to {} spoken lines \
             either side as context. No frame is ever sent twice: those descriptions are the \
             model's only memory of what it already saw.",
            roles::VISION_FRAMES_PER_CALL,
            describe::RECENT_EVENTS,
            describe::CTX_SEGS
        ),
        "fix" => format!(
            "The fixer: {} transcript lines per request, each block given what every other \
             source showed or said at the same moment.",
            prepare::FIX_BLOCK_LINES
        ),
        "retake" => "Last in Prepare, on the merged timeline: which stretches were said, broken \
            off and said again. Marked, never deleted — the transcript keeps every word, and \
            the cut is handed one line saying those seconds were an attempt. The user context's \
            script, where there is one, says what was meant to be said."
            .to_string(),
        "textedit" => "The edit of a read to camera: one join between takes at a time, the last \
            words of the take that was interrupted and the first words of the take that \
            follows, answered with how many come off each side. The session's style decides \
            whether this or Retakes runs."
            .to_string(),
        "cut" => "How ▶ Suggest chooses the moments: read what the session is, place what the \
            context names, fill the rest, shape the whole. It assumes nothing about the kind of \
            video — that is what the context above is for."
            .to_string(),
        "captions" => "The second pass, clip by clip: what was said over each kept clip, on \
            screen as text effects. Cleaned as a subtitler would; the user context says fewer, \
            or none."
            .to_string(),
        "speed" => "The third pass: how fast each kept clip plays, and the arithmetic that lands \
            the cut on the target length. A clip with captions on it runs at 1."
            .to_string(),
        "effects" => "The last pass, over the kept clips: the zooms, stops and volume that make \
            a moment land. Speed and captions are the passes before."
            .to_string(),
        "narrate" => "The craft the narration is written to: what a line is about, how it is \
            placed, how a pause is made. Who the voice IS comes from the context above."
            .to_string(),
        "translate" => "The subtitle track in another language: the finished video's own lines, \
            numbered, answered one for one with the times untouched. Which languages is chosen \
            on the Produce page."
            .to_string(),
        "youtube" => "Gets the cut and the narration — no images — and answers with the YouTube \
            title, the thumbnail instruction and the description."
            .to_string(),
        _ => row.title.to_string(),
    }
}
