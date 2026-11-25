//! The two passes an old project folder goes through (§03-shell.md §8): `step1..step6` renamed, then Prepare's
//! work moved under `prepare/`. One log line per move; what cannot move stays.

use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    pub from: String,
    pub to: String,
}

pub fn moved_line(moved: &Moved) -> String {
    format!(">>> moved {}/ to {}/", moved.from, moved.to)
}

/// Names where the files are: the folder is left where it was.
pub fn failure_line(moved: &Moved, err: &str) -> String {
    format!(
        "!!! could not move {}/ to {}/: {err} -- the files are still under the old name",
        moved.from, moved.to
    )
}

pub const PASS_ONE: [(&str, &str); 6] = [
    ("step1", "inputs"),
    ("step2", "understand"),
    ("step3", "cut"),
    ("step4", "narrate"),
    ("step5", "produce"),
    ("step6", "publish"),
];

/// Pass two (§1): Prepare's work goes under `prepare/`; the `understand/` halves first, so it is empty for removal.
pub const PASS_TWO: [(&str, &str); 3] = [
    ("understand/describe", "prepare/describe"),
    ("understand/transcript", "prepare/transcript"),
    ("inputs", "prepare/inputs"),
];

/// `Err` means the folder is untouched.
fn move_folder(dir: &Path, from: &str, to: &str) -> Result<Moved, (Moved, String)> {
    let moved = Moved {
        from: from.into(),
        to: to.into(),
    };
    let (source, target) = (dir.join(from), dir.join(to));
    if !source.is_dir() {
        return Err((moved, "there is nothing under the old name".into()));
    }
    // A name already in use is not ours to overwrite: pass one made `inputs`.
    if target.exists() {
        return Err((moved, format!("{} already exists", target.display())));
    }
    if let Some(parent) = target.parent() {
        if let Err(err) = fs::create_dir_all(parent) {
            return Err((moved, err.to_string()));
        }
    }
    match fs::rename(&source, &target) {
        Ok(()) => Ok(moved),
        Err(err) => Err((moved, err.to_string())),
    }
}

/// Names already in the new spelling are skipped silently (every open runs this); io errors and taken targets log.
fn pass(dir: &Path, pairs: &[(&str, &str)]) -> (Vec<Moved>, Vec<String>) {
    let mut moved = Vec::new();
    let mut failures = Vec::new();
    for (from, to) in pairs {
        match move_folder(dir, from, to) {
            Ok(one) => moved.push(one),
            Err((moved, err)) if dir.join(&moved.from).is_dir() => {
                failures.push(failure_line(&moved, &err))
            }
            Err(_) => {}
        }
    }
    (moved, failures)
}

pub fn pass_one(dir: &Path) -> (Vec<Moved>, Vec<String>) {
    pass(dir, &PASS_ONE)
}

pub fn pass_two(dir: &Path) -> (Vec<Moved>, Vec<String>) {
    let (mut moved, failures) = pass(dir, &PASS_TWO);
    // A plain `remove_dir`, not recursive: anything still in there is not ours to throw away.
    if fs::remove_dir(dir.join("understand")).is_ok() {
        moved.push(Moved {
            from: "understand".into(),
            to: String::new(),
        });
    }
    (moved, failures)
}

/// The removal of the emptied `understand/` is not a move and gets no line.
pub fn log_lines(moved: &[Moved]) -> Vec<String> {
    moved
        .iter()
        .filter(|moved| !moved.to.is_empty())
        .map(moved_line)
        .collect()
}
