//! Noticing what changed on disk (spec/03-shell.md F0.11): a vanished file is named, never silently dropped.

use std::path::Path;

use crate::layout::Tree;
use crate::{cut, layout, narration, project::Project};

pub const RESCANNED: &str = "rescanned";

pub fn dropped(path: &str) -> String {
    format!("!!! dropped {path} -- it is no longer there")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refreshed {
    Readouts,
    CutRebuild,
    NarrateReRead,
}

#[derive(Debug, PartialEq)]
pub struct Rescan {
    pub dropped: Vec<String>,
    pub logs: Vec<String>,
    /// The source given slot 1 because slot 1 lost its holder.
    pub reassigned: Option<String>,
    pub refreshed: Vec<Refreshed>,
    pub cut: Option<cut::Cut>,
    pub narration: Option<narration::Narration>,
    pub status: &'static str,
}

/// `dir` is the folder a `project:` path hangs off; a session with no folder passes the root.
pub fn rescan(project: &mut Project, root: &Path, dir: &Path, tree: Option<&Tree>) -> Rescan {
    let (gone, kept): (Vec<_>, Vec<_>) = project
        .sources
        .clone()
        .into_iter()
        .partition(|source| !is_there(root, dir, &source.path));
    let gone_paths: Vec<String> = gone.iter().map(|source| source.path.clone()).collect();
    let logs: Vec<String> = gone_paths.iter().map(|path| dropped(path)).collect();
    project.sources = kept;

    // Voices are not exclusive any more, so a dropped row frees nothing to hand on.
    let reassigned: Option<String> = None;

    // S2: Cut and Narrate re-read from disk; with no project folder only the readouts are real (`None`).
    let refreshed = if tree.is_some() {
        vec![
            Refreshed::Readouts,
            Refreshed::CutRebuild,
            Refreshed::NarrateReRead,
        ]
    } else {
        vec![Refreshed::Readouts]
    };
    let cut = tree.and_then(|tree| cut::load(tree).ok());
    let narration_file = tree.and_then(|tree| narration::load(tree).ok());

    Rescan {
        refreshed,
        dropped: gone_paths,
        logs,
        reassigned,
        cut,
        narration: narration_file,
        status: RESCANNED,
    }
}

fn is_there(root: &Path, dir: &Path, written: &str) -> bool {
    layout::resolve(root, dir, written).exists()
}
