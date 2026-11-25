//! The Prepare bench's mark and Reset, live only while this machine stores an override (§6).

use gtk4 as gtk;
use gtk4::prelude::*;

use crate::{bench, settings};

/// The mark and Reset, both live only while this machine holds the row's wording (§1).
pub fn paint_marks(
    mark: &gtk::Label,
    reset: &gtk::Button,
    paths: Option<&settings::Paths>,
    row: &bench::Row,
) {
    let edited = paths.is_some_and(|paths| bench::edited(paths, row));
    mark.set_visible(bench::shows_mark(row, edited));
    reset.set_visible(bench::shows_reset(row, edited));
    reset.set_sensitive(bench::shows_reset(row, edited));
    reset.set_tooltip_text(Some(bench::reset_tip(row, edited)));
}
