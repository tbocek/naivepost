//! §F0.5 / §7: the window's log, and the launch lines held until a window exists.

use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

static PENDING_LOGS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub fn note_startup(lines: &[String]) {
    if let Ok(mut pending) = PENDING_LOGS.lock() {
        pending.extend(lines.iter().cloned());
    }
    for line in PENDING_LOGS
        .lock()
        .map(|mut p| p.drain(..).collect::<Vec<_>>())
        .unwrap_or_default()
    {
        log_line(&line);
    }
}

pub(crate) fn log_line(line: &str) {
    // A worker's line waits for the window thread: this thread-local is the window thread's record (§03-shell §1).
    if crate::ui::background::on_worker() {
        crate::ui::background::hold_line(line);
        return;
    }
    WINDOW_PAGE.with(|WindowPage { logs, .. }| logs.borrow_mut().push(line.to_string()));
    crate::log_file::note(line);
}

pub fn clear_logs_for_test() {
    WINDOW_PAGE.with(|WindowPage { logs, .. }| logs.borrow_mut().clear());
}

pub fn window_logs() -> Vec<String> {
    WINDOW_PAGE.with(|WindowPage { logs, .. }| logs.borrow().clone())
}

/// A failed write a person asked for (§03-shell §7): logged at once, put on the status line in an idle so the
/// handler's own sentence cannot paint over it.
pub(crate) fn say_failure(line: &str) {
    log_line(line);
    if crate::ui::background::on_worker() {
        return;
    }
    let shown = line.trim_start_matches('!').trim_start().to_string();
    glib::idle_add_local_once(move || {
        if let Some(window) = crate::ui::window::built_window() {
            if let Some(status) =
                crate::ui::window::find_status(gtk4::prelude::Cast::upcast_ref(&window))
            {
                status.set_text(&shown);
            }
        }
    });
}

/// Write the cut a press changed, saying a failed write; with no project folder it stays in memory.
pub(crate) fn save_cut_or_say(cut_: &crate::cut::Cut) {
    if crate::layout::Tree::new(crate::startup::open_dir()).is_err() {
        return;
    }
    if let Err(why) = crate::cut_save::write_cut(cut_) {
        say_failure(&format!("!!! could not save the cut -- {why}"));
    }
}
