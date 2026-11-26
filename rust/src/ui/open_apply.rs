//! Applying a project that Open just read (spec/03-shell.md F0.9 S4).

use gtk4 as gtk;

use crate::open_project::Applied;
use crate::project::Project;

pub fn opened_status(base: &str) -> String {
    format!("opened \u{2014} {base}")
}

pub fn move_row_for_test(dir: &std::path::Path, project: &Project) {
    crate::startup::set_open_dir(dir);
    let window = crate::ui::window::main_window();
    crate::ui::window::paint_readouts_for(&window, project, dir);
}

pub(crate) fn finish(applied: &Applied, project: &Project, status: &gtk::Label) {
    let window = crate::ui::window::main_window();
    let opened = applied.root.clone();
    // F0.10: from here on Save works on the folder just opened.
    crate::startup::set_open_dir(&opened);
    // ▶ Suggest must cut from this folder's words, not an earlier window's (§12 §4).
    crate::ui::window_line_step::push_session_tree(crate::layout::Tree::new(&opened).ok());
    // The autosave follows it, or it would recreate a folder a rename moved away from.
    crate::project_autosave::install(crate::ui::window::session_handle(), opened.clone());

    // S4 "refresh every page": the tabs first, so a page whose prerequisites vanished greys before its rows read.
    crate::ui::window::paint_tabs_for(&window, project);
    crate::ui::window::paint_readouts_for(&window, project, &opened);
    crate::ui::cut_rebuild::forget();
    crate::ui::cut_session::refresh_page_spans(&crate::ui::window::newest_review_cut());
    crate::ui::narrate_page::refresh(&window);
    crate::ui::produce_page::refresh(&window);

    let file = crate::open_project::project_file_in(&applied.out);
    let launch_root = std::env::current_dir().unwrap_or_default();
    match crate::ui::window::remember_opened(&launch_root, &file) {
        Ok(remembered) => crate::ui::window::log_line(&format!(">>> opened {}", remembered.file)),
        Err(why) => {
            crate::ui::window::log_line(&format!("!!! could not remember this project -- {why}"))
        }
    }

    let base = opened
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "project opened".to_string());
    status.set_text(&opened_status(&base));
}
