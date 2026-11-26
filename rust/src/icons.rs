//! Finding the icons, and telling the desktop they changed (§03-shell §8).

use std::fs;
use std::path::{Path, PathBuf};

pub const ICONS_DIR: &str = "icons";

/// Symbolic, so the theme colours it.
pub const RUN_ICON: &str = "naivepost-run-symbolic";
pub const RUN_ICON_SVG: &str = include_str!("../data/icons/naivepost-run-symbolic.svg");

/// Written once into the user's cache so GTK finds them by name, through a `.part` and only when changed, so two
/// windows starting at once never read half a file; `None` when it could not be written.
pub fn own_icons_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("naivepost").join(ICONS_DIR);
    let file = dir.join(format!("{RUN_ICON}.svg"));
    if fs::read_to_string(&file).ok().as_deref() != Some(RUN_ICON_SVG) {
        fs::create_dir_all(&dir).ok()?;
        let part = dir.join(format!("{RUN_ICON}.svg.part{}", std::process::id()));
        fs::write(&part, RUN_ICON_SVG).ok()?;
        fs::rename(&part, &file).ok()?;
    }
    Some(dir)
}

pub fn search_paths(exe_dir: &Path, app_root: &Path, cwd: &Path) -> Vec<PathBuf> {
    [exe_dir, app_root, cwd]
        .into_iter()
        .map(|dir| dir.join(ICONS_DIR))
        .collect()
}

pub fn found(exe_dir: &Path, app_root: &Path, cwd: &Path) -> Option<PathBuf> {
    search_paths(exe_dir, app_root, cwd)
        .into_iter()
        .find(|path| path.is_dir())
}

pub fn themes(icons_dir: &Path) -> Vec<PathBuf> {
    let mut themes: Vec<PathBuf> = icons_dir
        .read_dir()
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|theme| theme.join("index.theme").is_file())
                .collect()
        })
        .unwrap_or_default();
    themes.sort();
    themes
}

pub fn bundled_themes(exe: &Path, cwd: &Path) -> Vec<PathBuf> {
    let exe_dir = exe.parent().unwrap_or(Path::new(".")).to_path_buf();
    let app_root = exe_dir.parent().unwrap_or(Path::new(".")).to_path_buf();
    search_paths(&exe_dir, &app_root, cwd)
        .iter()
        .flat_map(|dir| themes(dir))
        .collect()
}

#[derive(Debug, Clone, Default)]
pub struct Databases {
    /// One line per launch: a log that repeats itself stops being read.
    pub logged: bool,
}

impl Databases {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn refresh(
        &mut self,
        wrote_desktop_entry: bool,
        wrote_mime_package: bool,
        path: &Path,
        log: &mut Vec<String>,
    ) -> Vec<Vec<String>> {
        let mut commands = Vec::new();
        for (wrote, tool) in [
            (wrote_mime_package, "update-mime-database"),
            (wrote_desktop_entry, "update-desktop-database"),
        ] {
            if !wrote {
                continue;
            }
            commands.push(vec![tool.to_string(), path.display().to_string()]);
            if !self.logged {
                log.push(format!(">>> told the desktop about {}", path.display()));
                self.logged = true;
            }
        }
        commands
    }
}
