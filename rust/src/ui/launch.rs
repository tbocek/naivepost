//! F0.6 Open at start: which project a start opens and what it leaves remembered.

use std::path::{Path, PathBuf};

use adw::prelude::*;

use crate::{icons, machine_store, open_project, project, settings, startup, ui, watchdog};

/// Open one folder the way a launch does: the project and the load report (§8 [F0.9]), with
/// [`open_project::apply`]'s dropped-source lines after it. An unreadable folder still opens blank.
pub fn load_for_launch(path: &Path) -> (project::Project, Vec<String>) {
    let (mut project, mut report) = match project::load_report(path) {
        Ok(loaded) => loaded,
        // Said, and held: the session opens empty and nothing overwrites the unread file until the person saves.
        Err(why) => {
            crate::project_autosave::hold(path);
            (project::Project::default(), vec![unreadable_line(&why)])
        }
    };
    if path.join(project::PROJECT_FILE).is_file() {
        let kept = std::mem::take(&mut project.sources);
        project.sources = kept
            .iter()
            .filter(|source| {
                open_project::source_present(path, &source.path, &|file| file.exists())
            })
            .cloned()
            .collect();
        let mut said: Vec<String> = Vec::new();
        for source in kept.iter().filter(|s| !project.sources.contains(s)) {
            if !said.contains(&source.path) {
                said.push(source.path.clone());
                report.push(open_project::dropped_line(&source.path));
            }
        }
        // §4: a bad tag stripped on load, by the rule `apply` asks, is cleared and reported.
        crate::sources::clean_on_load(&mut project, &mut report);
    }
    (project, report)
}

pub fn unreadable_line(why: &str) -> String {
    format!(
        "!!! the project file could not be read ({why}) -- it opened empty, and nothing is written over the file \
         until you save"
    )
}

pub fn icons_for_launch(exe: &Path, cwd: &Path) -> Option<PathBuf> {
    let exe_dir = exe.parent().unwrap_or(Path::new(".")).to_path_buf();
    let app_root = exe_dir.parent().unwrap_or(Path::new(".")).to_path_buf();
    icons::found(&exe_dir, &app_root, cwd)
}

/// Which project this launch opens (F0.6, [`startup::decide`]); the root is the start folder S2 and S3 key on.
/// A blank session loads empty and writes nothing.
pub fn open_at_start(app: &adw::Application, handed: &[PathBuf]) {
    // A second launch reaches the running app: its window comes forward and nothing moves under it, a run least
    // of all. A handed folder is named, for Open to take.
    if let Some(window) = app.windows().into_iter().next() {
        window.present();
        if let Some(path) = handed.first() {
            ui::window::log_line(&already_open_line(path));
        }
        return;
    }
    let root = std::env::current_dir().unwrap_or_default();
    // Environment is read here and handed to settings.rs as strings, keeping its tests off the real `$HOME`.
    let paths = settings_paths();
    watchdog::start_watch(paths.clone(), watchdog::SILENCE_LIMIT);
    // §7: take over a legacy `<root>/llm.conf`, recovering `PROJECT_*` pairs from legacy `settings.json`.
    // An unreadable file must not cost the session.
    let conf = paths
        .as_ref()
        .and_then(|paths| machine_store::open_and_recover(paths, &root).ok())
        .unwrap_or_default();

    let opened = startup::decide(&root, &conf, handed);
    let door = format!(
        ">>> opening {} ({})",
        opened.kind(),
        opened.path().display()
    );
    // F0.9 S4 at launch as on Open: old folder names move before anything is read.
    let migrated = match &opened {
        startup::Opened::Blank { .. } => Vec::new(),
        named => launch_migration(named.path()),
    };
    let (project, load_lines) = match &opened {
        startup::Opened::Blank { .. } => (project::Project::default(), Vec::new()),
        named => load_for_launch(named.path()),
    };
    ui::window::build_window_at(app, &project, "", opened.path()).present();
    let remembered = remember_launch(paths.as_ref(), &conf, &root, &opened);
    let mut startup_lines = migrated;
    if let (Some(paths), Some(exe)) = (paths.as_ref(), std::env::current_exe().ok()) {
        let mut databases = icons::Databases::new();
        let (log, commands) = machine_store::register_with_desktop(
            paths,
            &exe,
            machine_store::inside_flatpak(),
            machine_store::in_build_cache(&exe),
            &mut databases,
        );
        startup_lines.extend(log);
        startup_lines.extend(machine_store::run_refresh(&commands));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(icons) = icons_for_launch(&exe, &root) {
            startup_lines.push(format!(">>> icons from {}", icons.display()));
        }
        for theme in icons::bundled_themes(&exe, &root) {
            startup_lines.push(format!(">>> icon theme {}", theme.display()));
        }
    }
    startup_lines.extend(load_lines);
    startup_lines.insert(0, door);
    if remembered == Some(true) {
        startup_lines.push(format!(
            ">>> remembered for next time: {}",
            opened.path().display()
        ));
    }
    ui::window::note_startup(&startup_lines);
}

/// S2's other half: put this launch's project in `llm.conf`, keyed by the start folder (not F0.9's per-folder key).
/// Another root's memory survives; a blank session remembers nothing. `None` when nothing was written.
fn remember_launch(
    paths: Option<&settings::Paths>,
    conf: &settings::Conf,
    root: &std::path::Path,
    opened: &startup::Opened,
) -> Option<bool> {
    let (Some(paths), Some(folder)) = (paths, opened.opened_folder()) else {
        return None;
    };
    let mut projects = conf.projects.clone();
    let file = open_project::project_file_in(&folder);
    match machine_store::persist_project(paths, &mut projects, root, &file) {
        Ok(changed) => Some(changed),
        Err(why) => {
            ui::window::note_startup(&[format!("!!! could not remember this project -- {why}")]);
            None
        }
    }
}

fn settings_paths() -> Option<settings::Paths> {
    let var = |name: &str| std::env::var(name).ok();
    // `data_home` has no env var of its own; `$XDG_DATA_HOME`/$HOME answer.
    settings::paths_from(
        var("XDG_CONFIG_HOME").as_deref(),
        var("HOME").as_deref(),
        None,
        var("XDG_DATA_HOME").as_deref(),
    )
}

pub fn launch_migration(dir: &Path) -> Vec<String> {
    if !dir.is_dir() {
        return Vec::new();
    }
    let (mut moved, mut failures) = crate::migrate::pass_one(dir);
    let (two, fail_two) = crate::migrate::pass_two(dir);
    moved.extend(two);
    failures.extend(fail_two);
    let mut lines = crate::migrate::log_lines(&moved);
    lines.extend(failures);
    lines
}

pub fn already_open_line(path: &Path) -> String {
    format!(
        ">>> naivepost is already open -- {} was not opened over it; Open it from the header to switch",
        path.display()
    )
}
