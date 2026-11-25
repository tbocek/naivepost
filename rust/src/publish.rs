//! The upload text and thumbnail state on disk: `produce/publish/publish.json` (spec/01-project-and-files.md §5).

use std::fs;
use std::path::Path;

use crate::layout;
use crate::project::{self, RawPublish};

pub fn load(tree: &layout::Tree) -> Result<project::Publish, String> {
    let file = tree.publish_json();
    let text = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok(project::Publish::default())
        }
        Err(err) => return Err(format!("{}: {err}", file.display())),
    };
    let raw: RawPublish =
        serde_json::from_str(&text).map_err(|err| format!("{}: {err}", file.display()))?;
    Ok(project::migrate_publish(raw))
}

/// The one writer of `publish.json` (§5).
pub fn save(publish: &project::Publish, tree: &layout::Tree) -> Result<(), String> {
    let text = serde_json::to_string_pretty(publish).map_err(|err| err.to_string())?;
    // Both paths come from layout, including which of the two publish folders this project uses (§1).
    let json = tree.publish_json();
    let rel = json
        .strip_prefix(tree.dir())
        .unwrap_or(Path::new("produce/publish/publish.json"));
    tree.write_file(rel, text.as_bytes())?;

    if !publish.description.is_empty() {
        let txt = tree.description_txt();
        let rel = txt
            .strip_prefix(tree.dir())
            .unwrap_or(Path::new("produce/publish/description.txt"));
        tree.write_file(rel, format!("{}\n", publish.description).as_bytes())?;
    }
    Ok(())
}

pub fn is_written(tree: &layout::Tree) -> bool {
    tree.publish_json().exists()
}

pub fn base(publish: &project::Publish) -> Option<&str> {
    publish.frames.first().map(String::as_str)
}

/// In order ("the ship from the second image").
pub fn references(publish: &project::Publish) -> &[String] {
    publish.frames.get(1..).unwrap_or_default()
}
