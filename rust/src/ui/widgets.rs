//! What every page does to a widget tree: find a named widget as the type it was built as, list or clear a
//! holder's children, name a field, and write the status line.

use adw::prelude::*;
use gtk4 as gtk;

use crate::ui::window_doors::{find_status, find_widget_by_name};

/// The widget named `name` under `root`, as the type it was built as; `None` when it is absent or another type.
pub(crate) fn find<W: IsA<gtk::Widget>>(root: &impl IsA<gtk::Widget>, name: &str) -> Option<W> {
    find_widget_by_name(root.upcast_ref(), name)?
        .downcast::<W>()
        .ok()
}

/// A holder's own children, collected first so they can be removed while walking them.
pub(crate) fn children(holder: &impl IsA<gtk::Widget>) -> Vec<gtk::Widget> {
    holder
        .observe_children()
        .iter::<glib::Object>()
        .flatten()
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
        .collect()
}

/// Every widget under `root`, parents before their children, `root` itself left out.
pub(crate) fn descendants(root: &impl IsA<gtk::Widget>) -> Vec<gtk::Widget> {
    let mut out = Vec::new();
    for child in children(root) {
        let below = descendants(&child);
        out.push(child);
        out.extend(below);
    }
    out
}

/// The widgets of one type under `root`, in [`descendants`]' order.
pub(crate) fn descendants_of<W: IsA<gtk::Widget>>(root: &impl IsA<gtk::Widget>) -> Vec<W> {
    descendants(root)
        .into_iter()
        .filter_map(|widget| widget.downcast::<W>().ok())
        .collect()
}

/// Never by a tree-wide name search: a closed window's widgets stay parented somewhere.
pub(crate) fn clear(holder: &gtk::Box) {
    for old in children(holder) {
        holder.remove(&old);
    }
}

/// One field of a form: its name, then the widget that answers it.
pub(crate) fn keyed(key: &str, value: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let name = gtk::Label::new(Some(key));
    name.set_xalign(0.0);
    row.append(&name);
    row.append(value);
    row
}

/// The window's status line says `words`; a window without one says nothing.
pub(crate) fn say(window: &adw::ApplicationWindow, words: &str) {
    if let Some(status) = find_status(window.upcast_ref()) {
        status.set_text(words);
    }
}

/// What a button does when pressed, given its window.
pub(crate) type Press = fn(&adw::ApplicationWindow);

/// A press of the window's button named `name` calls `press` with the window; a window without that button wires
/// nothing.
pub(crate) fn on_click(
    window: &adw::ApplicationWindow,
    name: &str,
    press: impl Fn(&adw::ApplicationWindow) + 'static,
) {
    if let Some(button) = find::<gtk::Button>(window, name) {
        let win = window.clone();
        button.connect_clicked(move |_| press(&win));
    }
}
