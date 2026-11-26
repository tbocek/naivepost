//! §08-produce#3-data — the files `produce/` holds.

use crate::produce_render as render;

/// Every file `produce/` holds, in §3's order.
pub const DATA_FILES: [&str; 11] = [
    "clips/<encode>",
    "clips/final.srt",
    "clips/final.<code>.srt",
    "clips/concat.txt",
    "final.<ext>",
    "final.stamp",
    "final[.<code>].srt",
    "final[.<code>].vtt",
    "final.jpg",
    "final.html",
    "publish/publish.json",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Inside `clips/`: emptied by [`render::clear_scratch`] at the start of every run.
    Scratch,
    /// Beside the video: deleted by exact name before a rewrite, untouched while the stamp says up to date.
    Output,
    State,
}

/// The first path segment decides: §3's three groups are three folders.
pub fn kind(rel: &str) -> Kind {
    if rel.starts_with("clips/") {
        Kind::Scratch
    } else if rel.starts_with("publish/") {
        Kind::State
    } else {
        Kind::Output
    }
}

pub const SCRATCH: &str = render::SCRATCH;

/// §6's extras in `clips/`, beyond §3's four.
pub const CLIPS_EXTRA: [&str; 5] = [
    "clips/c%03d_<stamp>.srt",
    "clips/c%03d_t%02d.svg",
    "clips/<card copy>.svg",
    "clips/<name>.frames/",
    "clips/joined.mkv",
];

/// §3's files, then §6's additions.
pub fn catalogue() -> Vec<&'static str> {
    DATA_FILES
        .iter()
        .chain(CLIPS_EXTRA.iter())
        .copied()
        .collect()
}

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
