//! §03-shell §1's run-bar row, made to fit at the window's minimum size.

use gtk4 as gtk;

/// Empty: sizing lives in `window_run_scroller`; the door keeps the caller's order (fit, then badge 13).
pub fn fit(_row: &gtk::Box, _controls: &gtk::Box, _readout_row: &gtk::Widget) {}

pub const PROGRESS_MIN_PX: i32 = 120;
