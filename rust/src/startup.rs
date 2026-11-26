//! Which project a launch opens (03-shell F0.6): the handed file, else what this root last had open, else
//! the working copy beside the root, else a blank session there.

use std::path::{Path, PathBuf};

use crate::{project, settings};

/// S3 and S4 must spell it the same, or a launch opens one session and saves into another.
pub const SESSION_NAME: &str = "session.naivepost";

pub fn session_dir(root: &Path) -> PathBuf {
    root.join(SESSION_NAME)
}

/// Process-wide, not per GTK thread: worker threads read it too.
static OPEN_DIR: std::sync::RwLock<Option<PathBuf>> = std::sync::RwLock::new(None);

/// What the launch opened, or what Open, New or a renaming Save took on since; before that, the working
/// copy beside the working directory. Every step asks this.
pub fn open_dir() -> PathBuf {
    open_dir_if_set().unwrap_or_else(|| session_dir(&std::env::current_dir().unwrap_or_default()))
}

pub fn open_dir_if_set() -> Option<PathBuf> {
    OPEN_DIR.read().map(|held| held.clone()).unwrap_or_default()
}

/// Only the window's build, Open, New and a renaming Save call it.
pub fn set_open_dir(dir: &Path) {
    if let Ok(mut held) = OPEN_DIR.write() {
        *held = Some(dir.to_path_buf());
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    Desktop {
        path: PathBuf,
    },
    Remembered {
        path: PathBuf,
    },
    Session {
        path: PathBuf,
    },
    /// S4: a blank session at that path; the folder appears on first save.
    Blank {
        path: PathBuf,
    },
}

impl Opened {
    pub fn kind(&self) -> &'static str {
        match self {
            Opened::Desktop { .. } => "handed by the desktop",
            Opened::Remembered { .. } => "remembered for this root",
            Opened::Session { .. } => "the session beside the root",
            Opened::Blank { .. } => "a blank session",
        }
    }

    pub fn path(&self) -> &std::path::Path {
        match self {
            Opened::Desktop { path }
            | Opened::Remembered { path }
            | Opened::Session { path }
            | Opened::Blank { path } => path,
        }
    }

    /// Worth remembering for the next S2 only if it exists; a blank session creates nothing.
    pub fn opened_folder(&self) -> Option<std::path::PathBuf> {
        match self {
            Opened::Blank { .. } => None,
            named if named.path().exists() => Some(named.path().to_path_buf()),
            _ => None,
        }
    }
}

/// Takes `&Conf` and never forgets the entry: an unmounted drive looks like a deletion.
pub fn last_project(conf: &settings::Conf, root: &Path) -> Option<PathBuf> {
    let remembered = conf.projects.get(&root.to_string_lossy().to_string())?;
    if remembered.is_empty() {
        return None;
    }
    let path = PathBuf::from(remembered);
    path.exists().then_some(path)
}

/// A handed `naivepost.json` stands for its parent (F0.9); anything else already is the folder.
pub fn project_folder(path: &Path) -> PathBuf {
    if path.file_name().and_then(|name| name.to_str()) == Some(project::PROJECT_FILE) {
        return path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| path.to_path_buf());
    }
    path.to_path_buf()
}

/// S1 → S2 → S3 → S4. The first handed file wins even when missing (a double-click asks for that project);
/// only the first counts.
pub fn decide(root: &Path, conf: &settings::Conf, handed: &[PathBuf]) -> Opened {
    if let Some(path) = handed.first() {
        return Opened::Desktop {
            path: project_folder(path),
        };
    }

    if let Some(path) = last_project(conf, root) {
        return Opened::Remembered {
            path: project_folder(&path),
        };
    }

    let session = session_dir(root);
    if session.exists() {
        return Opened::Session { path: session };
    }

    Opened::Blank { path: session }
}
