//! A `FileChooserNative` lives only as long as someone holds it: dropped after `show()`, GTK's built-in chooser
//! (used where no desktop portal answers) is destroyed mid-load with "Operation was cancelled".

#![allow(deprecated)] // the same GtkFileChooser API every chooser in the app keeps

use adw::prelude::*;
use gtk4 as gtk;

thread_local! {
    static HELD: std::cell::RefCell<Vec<gtk::FileChooserNative>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Hold `chooser` until it answers; connect its response handler first.
pub fn show(chooser: &gtk::FileChooserNative) {
    HELD.with(|held| held.borrow_mut().push(chooser.clone()));
    chooser.connect_response(|answered, _| {
        HELD.with(|held| held.borrow_mut().retain(|kept| kept != answered));
    });
    // Modal and parentless, the compositor may put it BEHIND the window it blocks; tied to the window it stays on top.
    if chooser.transient_for().is_none() {
        if let Some(window) = crate::ui::window_policy::built_window() {
            chooser.set_transient_for(Some(&window));
        }
    }
    chooser.show();
}

/// The chooser raised last and not yet answered.
pub fn newest_for_test() -> Option<gtk::FileChooserNative> {
    HELD.with(|held| held.borrow().last().cloned())
}
