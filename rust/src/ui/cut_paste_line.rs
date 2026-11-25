//! The red line a paste, an insert or an effect lands on, and the session's footage file.

use crate::ui::window;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

fn line_is_placed() -> bool {
    WINDOW_PAGE.with(
        |WindowPage {
             window_insert_place_known: cell,
             ..
         }| *cell.borrow(),
    ) == Some(true)
}

/// `None` when the page has no line yet.
pub(crate) fn paste_line_opt() -> Option<f64> {
    line_is_placed().then(paste_line)
}

/// While playing, the playhead (where the eye is looking); else the red line.
pub fn paste_line() -> f64 {
    window::live_player()
        .filter(|player| player.borrow().transport.playing)
        .and_then(|player| player.borrow().playhead)
        .unwrap_or_else(|| window::line_position().t)
}

pub(crate) fn footage_source_path() -> Option<String> {
    window::session_handle()
        .borrow()
        .sources
        .iter()
        .find(|source| source.footage)
        .map(|source| source.path.clone())
}
