//! Redrawing §4's list from outside the page (`--snapshot 03-sources`), through the painter a removal uses.

use adw::prelude::*;
use gtk4 as gtk;

use crate::ui::source_rows::{self, Rows};
use crate::ui::window::{find_status, find_widget_by_name};

pub fn redraw(window: &adw::ApplicationWindow) -> bool {
    let Some(list) = find_widget_by_name(window.upcast_ref(), "sources-list") else {
        return false;
    };
    let Some(status) = find_status(window.upcast_ref()) else {
        return false;
    };
    let Ok(list) = list.downcast::<gtk::ListBox>() else {
        return false;
    };
    // The handle every page reads, so what is drawn is what the session holds.
    source_rows::repaint(&Rows {
        session: crate::ui::session_handle(),
        status,
        list,
    });
    true
}

pub fn drawn_rows(window: &adw::ApplicationWindow) -> usize {
    let Some(list) = find_widget_by_name(window.upcast_ref(), "sources-list") else {
        return 0;
    };
    let Some(list) = list.downcast::<gtk::ListBox>().ok() else {
        return 0;
    };
    list.observe_children()
        .iter::<glib::Object>()
        .filter_map(|child| child.ok())
        .filter(|child| child.downcast_ref::<gtk::ListBoxRow>().is_some())
        .count()
}
