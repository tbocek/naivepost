//! A `FileChooserNative` lives only as long as someone holds it: dropped after `show()`, GTK's built-in chooser (the one
//! used where no desktop portal answers) is destroyed mid-load and leaves "Operation was cancelled" behind.

#![allow(deprecated)] // the same GtkFileChooser API every chooser in the app keeps

use adw::prelude::*;
use gtk4 as gtk;

thread_local! {
    static HELD: std::cell::RefCell<Vec<gtk::FileChooserNative>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Show `chooser` and hold it until it answers. Connect its own response handler first.
pub fn show(chooser: &gtk::FileChooserNative) {
    HELD.with(|held| held.borrow_mut().push(chooser.clone()));
    chooser.connect_response(|answered, _| {
        HELD.with(|held| held.borrow_mut().retain(|kept| kept != answered));
    });
    // A chooser is modal: while it is up the main window takes no click, not even its close button. Without a
    // parent the compositor may put it BEHIND the window it blocks, which then looks frozen. Tied to the window
    // it stays on top of it.
    if chooser.transient_for().is_none() {
        if let Some(window) = crate::ui::window_policy::built_window() {
            chooser.set_transient_for(Some(&window));
        }
    }
    chooser.show();
}

/// Whether every chooser now up is tied to a window (a test's reading of the rule in [`show`]).
pub fn every_held_has_a_parent() -> bool {
    HELD.with(|held| {
        held.borrow()
            .iter()
            .all(|each| each.transient_for().is_some())
    })
}

/// The chooser raised last and not yet answered: what a test answers, as the person would, with
/// `set_file` and a "response". The program never asks.
pub fn newest_for_test() -> Option<gtk::FileChooserNative> {
    HELD.with(|held| held.borrow().last().cloned())
}
