//! The data Prepare writes (04-prepare §3 → 01-project-and-files §1): the `prepare/` tree and `inputs/meta.env`.

use std::path::Path;

use crate::add_sources::is_video;
use crate::hand_edit::source_key as base;
use crate::layout::{self, Tree};
use crate::project::Project;
use crate::requests;
use crate::sources;

/// `SCALE`: frames keep the video's own size (§7), so the key says `native` rather than going missing (§1).
pub const SCALES: &str = "native";

/// `1`, not `1.0`, as §1's `.env` readers want it.
fn number(value: f64) -> String {
    let text = value.to_string();
    match text.strip_suffix(".0") {
        Some(whole) if whole.parse::<f64>().is_ok() => whole.to_string(),
        _ => text,
    }
}

/// S2: the pairs of `meta.env`, §1's conditionals in §1's order; paths go through [`layout::write_path`].
pub fn meta(project: &Project, root: &Path, tree_dir: &Path) -> Vec<(String, String)> {
    let mut pairs = vec![
        (
            "INTERVAL".to_string(),
            number(crate::prepare::EXTRACTION_GRID),
        ),
        ("SCALE".to_string(), SCALES.to_string()),
    ];
    let mut stored = |key_file: &str, key_base: &str, path: &str| {
        let resolved = layout::resolve(root, tree_dir, path);
        pairs.push((
            key_file.to_string(),
            layout::write_path(root, tree_dir, &resolved),
        ));
        pairs.push((key_base.to_string(), base(path)));
    };

    if let Some(video) = project
        .sources
        .iter()
        .filter(|source| source.footage && !source.clip)
        .find(|source| is_video(Path::new(source.path.rsplit('/').next().unwrap_or(""))))
    {
        stored("VIDEO_FILE", "VIDEO_BASE", &video.path);
    }
    if let Some(audio) = sources::narrator_of(project, 1) {
        stored("AUDIO_FILE", "AUDIO_BASE", audio);
    }
    pairs
}

/// S2: §1's "the sources were read" marker; a rewrite replaces the file.
pub fn write_meta(tree: &Tree, project: &Project, root: &Path) -> Result<(), String> {
    requests::write_meta(tree, &meta(project, root, tree.dir()))
}

/// §3: stamped before any stage reads a source; a failed write returns its sentence for the log, not a refusal.
pub fn stamp_meta(tree: &Tree, project: &Project) -> Option<String> {
    write_meta(tree, project, &crate::startup::open_dir())
        .err()
        .map(|error| format!(">>> could not write meta.env -- {error}"))
}
