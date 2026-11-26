//! §08-produce#1-screen items **4**, **5**, **8**, **9** — the four boxes a person types into.

use adw::prelude::*;
use gtk4 as gtk;
use std::rc::Rc;

/// A programmatic write during `refresh` emits the keystroke's signal and must not come back as an edit.
type Guard = Rc<dyn Fn() -> bool>;
/// `(widget name, text)`.
type Changed = Rc<dyn Fn(&str, &str)>;

pub fn wire_text(window: &adw::ApplicationWindow, guarded: Guard, changed: Changed) {
    // A `TextView`'s `changed` signal comes from its buffer, not the view.
    for name in ["edit-instruction", "negative-prompt", "description-box"] {
        let Some(view) = crate::ui::produce_page::widget_in(window, name)
            .and_then(|w| w.downcast::<gtk::TextView>().ok())
        else {
            continue;
        };
        let buffer = view.buffer();
        let guarded = Rc::clone(&guarded);
        let changed = Rc::clone(&changed);
        let field = name.to_string();
        buffer.connect_changed(move |buffer| {
            if guarded() {
                return;
            }
            let (start, end) = buffer.bounds();
            let said = buffer.text(&start, &end, true);
            changed(&field, &said);
        });
    }
    // The title is a single-line `Entry`, as it is also a picture's caption.
    if let Some(entry) = crate::ui::produce_page::widget_in(window, "title-entry")
        .and_then(|w| w.downcast::<gtk::Entry>().ok())
    {
        let guarded = Rc::clone(&guarded);
        let changed = Rc::clone(&changed);
        entry.connect_changed(move |entry| {
            if guarded() {
                return;
            }
            changed("title-entry", &entry.text());
        });
    }
}
