//! §03-shell §1's run-bar row, made to fit: the one door `build_window` calls.

use adw::prelude::*;
use gtk4 as gtk;

pub fn fit_into_row(row: &gtk::Box, controls: &gtk::Box, readout_row: &gtk::Widget) {
    super::window_run_bar_fit::fit(row, controls, readout_row);
    // §1 badge 13: the progress bar alone takes the row's free width.
    super::window_run_scroller::hand_the_free_width_to(row.upcast_ref());
}
