//! Applying a project that ＋ New just created (spec/03-shell.md F0.8 S6).

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gtk4 as gtk;

use crate::new_project::Created;
use crate::project::Project;

pub fn apply(created: &Created, _session: &Rc<RefCell<Project>>, status: &gtk::Label) {
    let window = crate::ui::window_project::reopen_window_on(&created.project, &created.path);
    let status = crate::ui::window::find_status(gtk::prelude::Cast::upcast_ref(&window))
        .unwrap_or_else(|| status.clone());
    // S6's log line is the promise nothing was deleted; logged into the new window, the one a person reads.
    crate::ui::window::log_line(&created.log);

    // S6 remembers the project for this root through Open's door. An unreadable conf costs the memory, never
    // the new project.
    let file = crate::open_project::project_file_in(&created.path);
    let launch_root = std::env::current_dir().unwrap_or_default();
    REMEMBERED.with(|list| {
        match crate::settings::from_environment().map(|paths| {
            crate::machine_store::persist_project(
                &paths,
                &mut list.borrow_mut(),
                &launch_root,
                &file,
            )
        }) {
            Some(Ok(_)) | None => {}
            Some(Err(why)) => crate::ui::window::log_line(&format!(
                "!!! could not remember this project -- {why}"
            )),
        }
    });

    status.set_text(&created.status);

    // `None`: the project went under the root, so the previous default stands.
    remember_chooser(created.chooser.clone());
}

/// The folder of the last project created outside the root, or `None` when the defaults already point right.
pub fn chooser_dir() -> Option<PathBuf> {
    CHOOSER.with(|slot| slot.borrow().clone())
}

/// Private: only [`apply`] decides it, so nothing can claim a folder nobody chose.
fn remember_chooser(dir: Option<PathBuf>) {
    if let Some(dir) = dir {
        CHOOSER.with(|slot| *slot.borrow_mut() = Some(dir));
    }
}

thread_local! {
    /// What this launch has created, per root: the `PROJECT_<n>_ROOT` / `PROJECT_<n>_FILE` pairs.
    static REMEMBERED: std::cell::RefCell<std::collections::BTreeMap<String, String>> =
        const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };

    static CHOOSER: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}
