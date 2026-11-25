//! Finding the icons, and telling the desktop they changed
//! (§03-shell#8-details-confirmed-against-the-code-verification-pass).

use std::fs;
use std::path::{Path, PathBuf};

/// The folder holding the icon theme tree, wherever the app itself was found.
pub const ICONS_DIR: &str = "icons";

/// The run bar's ▶ at rest: a play with a cog, drawn as a symbolic icon so the theme colours it.
pub const RUN_ICON: &str = "naivepost-run-symbolic";
pub const RUN_ICON_SVG: &str = include_str!("../data/icons/naivepost-run-symbolic.svg");

/// The app's own button icons, written once into the user's cache (`$XDG_CACHE_HOME/naivepost/icons`, else
/// `~/.cache/naivepost/icons`, else the temp folder) so GTK can find them by name; the folder, or `None` when it could
/// not be written. Written through a `.part` and only when the content differs, so two windows starting at once
/// never read half a file.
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

/// The themes in one `…/icons` folder — the same folder [`found`] answers, read one level down.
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

/// The icon themes carried by the same build as `exe`, in [`search_paths`] order.
pub fn bundled_themes(exe: &Path, cwd: &Path) -> Vec<PathBuf> {
    let exe_dir = exe.parent().unwrap_or(Path::new(".")).to_path_buf();
    let app_root = exe_dir.parent().unwrap_or(Path::new(".")).to_path_buf();
    search_paths(&exe_dir, &app_root, cwd)
        .iter()
        .flat_map(|dir| themes(dir))
        .collect()
}

/// The desktop's databases, and whether this launch has already explained itself.
#[derive(Debug, Clone, Default)]
pub struct Databases {
    /// One line per launch naming the folder written into: the same path is logged
    /// again on every save otherwise, and a log that repeats itself stops being read.
    pub logged: bool,
}

impl Databases {
    pub fn new() -> Self {
        Self::default()
    }

    /// What to run after (re)writing the desktop entry or the MIME package, and what
    /// to put in the log — one line naming the folder written into, once across calls.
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
