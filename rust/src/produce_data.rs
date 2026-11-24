//! §08-produce#3-data — the files `produce/` holds.

use crate::produce_render as render;

/// §08 §3's line rendered as data: every file `produce/` holds, in the order the spec writes them.
pub const DATA_FILES: [&str; 11] = [
    // --- produce/clips/ : what one run needs and the next one throws away --------------------
    "clips/<encode>",
    "clips/final.srt",
    "clips/final.<code>.srt",
    "clips/concat.txt",
    // --- produce/ : what the video is, and what says it is up to date -------------------------
    "final.<ext>",
    "final.stamp",
    "final[.<code>].srt",
    "final[.<code>].vtt",
    "final.jpg",
    "final.html",
    // --- produce/publish/ : the upload text and its picture, which ▶ never touches ------------
    "publish/publish.json",
];

/// Which of §3's three groups a file belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Inside `clips/`: emptied by [`render::clear_scratch`] at the start of every run and never
    /// read again afterwards.
    Scratch,
    /// Beside the video: deleted by exact name ([`render::stale_sidecars`], never a glob) before it
    /// is rewritten, and left exactly as it is when the stamp says the video is up to date.
    Output,
    State,
}

/// §3's grouping, applied to one entry of [`DATA_FILES`] or to any path under `produce/`: the first
/// segment decides it, because the spec's three groups are three folders.
pub fn kind(rel: &str) -> Kind {
    if rel.starts_with("clips/") {
        Kind::Scratch
    } else if rel.starts_with("publish/") {
        Kind::State
    } else {
        Kind::Output
    }
}

// --- produce/clips/ -----------------------------------------------------------------

/// The scratch folder's own name, spelled by [`crate::produce_render`] and named here so the four
/// `clips/` entries of §3 have one prefix rather than four copies of it.
pub const SCRATCH: &str = render::SCRATCH;

// --- the three groups, read off the disk ---------------------------------------------

/// §6's five extras in `produce/clips/`, next to §3's four. §3's line names "encodes, final.srt,
/// final.<code>.srt, concat.txt" and stops.
pub const CLIPS_EXTRA: [&str; 5] = [
    "clips/c%03d_<stamp>.srt",
    "clips/c%03d_t%02d.svg",
    "clips/<card copy>.svg",
    "clips/<name>.frames/",
    "clips/joined.mkv",
];

/// Every file `produce/` holds, §3 first and then §6's additions: what a caller reads when it wants
/// the folder described completely rather than by the spec's shortest line.
pub fn catalogue() -> Vec<&'static str> {
    DATA_FILES
        .iter()
        .chain(CLIPS_EXTRA.iter())
        .copied()
        .collect()
}

/// How many of [`catalogue`]'s entries live in `clips/` — the count §6's "cleared at the start of
/// every render" sweeps.
pub fn scratch_groups() -> usize {
    catalogue()
        .iter()
        .filter(|entry| kind(entry) == Kind::Scratch)
        .count()
}

pub fn scratch_clear_log(groups: usize, gone: usize) -> String {
    format!(
        "    produce: cleared {gone} file(s) from {} \u{2014} {groups} kinds of scratch file",
        SCRATCH
    )
}

// --- §08 §5's fourth bullet: the two halves of ▶ --------------------------------------
