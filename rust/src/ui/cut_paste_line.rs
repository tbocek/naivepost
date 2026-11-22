//! The red line a paste, an insert or an effect lands on, and the session's footage file. (⇲ Lane, which put a copy or
//! the footage file on a row of its own, is gone, 2026-11-22: a picture from elsewhere is a clip from Prepare, 05 F2.10 S5.)

use crate::ui::window;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

/// Is a line placed at all?
fn line_is_placed() -> bool {
    WINDOW_PAGE.with(
        |WindowPage {
             window_insert_place_known: cell,
             ..
         }| *cell.borrow(),
    ) == Some(true)
}

/// The red line's second when there is one — the row's start — or `None` when the page has no line yet.
pub(crate) fn paste_line_opt() -> Option<f64> {
    line_is_placed().then(paste_line)
}

/// The line the copy lands on — where the eye is looking, which is what "paste at the red line" asks for.
pub fn paste_line() -> f64 {
    window::live_player()
        .filter(|player| player.borrow().transport.playing)
        .and_then(|player| player.borrow().playhead)
        .unwrap_or_else(|| window::line_position().t)
}

/// The session's first footage-marked file, by path.
pub(crate) fn footage_source_path() -> Option<String> {
    window::session_handle()
        .borrow()
        .sources
        .iter()
        .find(|source| source.footage)
        .map(|source| source.path.clone())
}
