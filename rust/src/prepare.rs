//! The left-hand frame controls and the two readouts of the Prepare page (§04-prepare#1-screen).

use std::fs;
use std::time::SystemTime;

use crate::{
    exchanges,
    layout::Tree,
    project::{Project, Source},
    roles,
};

/// Seconds between the frames the cut-stage asks for and names, on the extraction grid.
pub const MODEL_FRAME_STEP: f64 = 1.0;

/// The extraction grid, `P.eng.frameGridSeconds`.
pub const EXTRACTION_GRID: f64 = 0.25;

/// Transcript lines per fixer request, `P.machine.fixBlockLines`.
pub const FIX_BLOCK_LINES: usize = 25;

pub const OUTPUTS_LABEL: &str = "Prepare:";

pub const OUTPUTS_TIP: &str = "prepare/inputs/ \u{2014} what came out of each file (audio, transcripts, \
frames); prepare/describe/ \u{2014} what was on screen; prepare/transcript/ \u{2014} everything on one \
clock";

/// The empty Inputs readout (§04-prepare#6): it says where to go rather than "no sources".
pub const NO_INPUTS: &str = "no input files \u{2014} add some above";

pub const NO_INPUTS_TIP: &str = "(no sources)";

/// Not "0 files, 0 B": a step that never ran differs from one that wrote nothing.
pub const NO_OUTPUTS: &str = "nothing yet";

pub fn ago(minutes: u64) -> String {
    if minutes < 1 {
        return "just now".to_string();
    }
    if minutes < 60 {
        return format!("{minutes} min ago");
    }
    if minutes < 24 * 60 {
        return format!("{} h ago", minutes / 60);
    }
    if minutes < 48 * 60 {
        return "yesterday".to_string();
    }
    format!("{} days ago", minutes / (24 * 60))
}

pub fn outputs_readout(count: usize, bytes: u64, newest_minutes: Option<u64>) -> (String, String) {
    if count == 0 {
        return (NO_OUTPUTS.to_string(), String::new());
    }
    let one = if count == 1 { "file" } else { "files" };
    let label = format!("{count} {one}, {}", exchanges::size_of(bytes as usize));
    let tooltip = match newest_minutes {
        Some(minutes) => format!("newest {}", ago(minutes)),
        None => String::new(),
    };
    (label, tooltip)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counts {
    pub frames: usize,
    pub lines: usize,
}

impl Counts {
    pub fn readout(&self) -> String {
        inputs_readout(self)
    }
}

pub fn fixer_calls(lines: usize) -> usize {
    let per_block = FIX_BLOCK_LINES;
    lines / per_block + usize::from(!lines.is_multiple_of(per_block))
}

pub fn inputs_readout(counts: &Counts) -> String {
    format!(
        "{} frames \u{2192} {} vision \u{b7} {} lines \u{2192} {} fixer",
        counts.frames,
        roles::vision_batches(counts.frames),
        counts.lines,
        fixer_calls(counts.lines)
    )
}

pub fn count(tree: &Tree, project: &Project) -> Counts {
    let mut counts = Counts::default();
    for source in &project.sources {
        let lane = lane(source);
        if source.footage {
            counts.frames += count_files(&tree.frames_dir(&lane));
        }
        counts.lines += count_lines(&tree.transcript_tsv(&lane));
    }
    counts
}

/// A footage source with no frame on disk, or one with no transcript yet: the bill can't count those requests.
pub fn ingest_pending(tree: &Tree, project: &Project) -> bool {
    project.sources.iter().any(|source| {
        let lane = lane(source);
        (source.footage && count_files(&tree.frames_dir(&lane)) == 0)
            || !tree.transcript_tsv(&lane).exists()
    })
}

pub fn inputs_tip(tree: &Tree, project: &Project) -> String {
    project
        .sources
        .iter()
        .map(|source| {
            let lane = lane(source);
            let frames = if source.footage {
                count_files(&tree.frames_dir(&lane))
            } else {
                0
            };
            let lines = count_lines(&tree.transcript_tsv(&lane));
            let counts = Counts { frames, lines };
            format!("{}: {}", base_name(&source.path), counts.readout())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn outputs_count(tree: &Tree) -> usize {
    count_files(&tree.prepare_dir())
}

pub fn outputs_size(tree: &Tree) -> (u64, Option<u64>) {
    let (bytes, newest) = walk_size(&tree.prepare_dir());
    let minutes = newest.map(|stamp| {
        // A future stamp (clock went backwards, copied tree) reads "just now", not a negative age.
        let age = SystemTime::now()
            .duration_since(stamp)
            .unwrap_or_default()
            .as_secs();
        age / 60
    });
    (bytes, minutes)
}

/// `(bytes, newest mtime)` under `dir`, recursively; a missing folder adds nothing.
fn walk_size(dir: &std::path::Path) -> (u64, Option<SystemTime>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, None);
    };
    let mut bytes = 0u64;
    let mut newest: Option<SystemTime> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let (sub_bytes, sub_newest) = walk_size(&path);
            bytes += sub_bytes;
            newest = match (newest, sub_newest) {
                (Some(held), Some(found)) => Some(held.max(found)),
                (held, found) => held.or(found),
            };
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        bytes += meta.len();
        newest = match newest {
            Some(held) => Some(held.max(meta.modified().unwrap_or(held))),
            None => meta.modified().ok(),
        };
    }
    (bytes, newest)
}

/// The source's file name without extension, unique across sources by §1's clash rule.
pub(crate) fn lane(source: &Source) -> String {
    crate::audio_task::source_lane(&source.path)
}

pub(crate) fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn count_files(dir: &std::path::Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries.flatten().fold(0, |count, entry| {
        let path = entry.path();
        if path.is_dir() {
            count + count_files(&path)
        } else {
            count + 1
        }
    })
}

fn count_lines(path: &std::path::Path) -> usize {
    match fs::read_to_string(path) {
        Ok(text) => text.lines().filter(|line| !line.is_empty()).count(),
        Err(_) => 0,
    }
}
