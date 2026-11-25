//! §08-produce#1-screen item **7** — the ✎ dialog of the thumbnail's text-overlay editor.

use adw::prelude::*;
use gtk4 as gtk;

use crate::ui::produce_page;
use crate::ui::produce_page_state::{ProducePage, PAGE};

pub const DIALOG_TITLE: &str = "Words on the thumbnail";

pub fn open_dialog() -> Option<adw::MessageDialog> {
    PAGE.with(
        |ProducePage {
             words_dialog: held, ..
         }| held.borrow().clone(),
    )
}

/// Called by the two openers.
fn remember(dialog: Option<&adw::MessageDialog>) {
    PAGE.with(
        |ProducePage {
             words_dialog: held, ..
         }| *held.borrow_mut() = dialog.cloned(),
    );
}

/// The words box, the buttons this box needs, nothing else.
fn build(parent: &adw::ApplicationWindow, current: &str, with_remove: bool) -> adw::MessageDialog {
    let dialog = adw::MessageDialog::new(
        Some(parent),
        Some(DIALOG_TITLE),
        Some(crate::produce_details::TEXT_CHIP_HINT),
    );
    dialog.set_widget_name("words-dialog");
    dialog.set_property("close-response", "cancel");
    if with_remove {
        dialog.add_response("remove", "Remove");
        dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
    }
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("save", "Save");
    dialog.set_default_response(Some("save"));

    // Prefilled, so a reword does not lose its words; multi-line, as §A says "Enter starts a new line".
    let view = gtk::TextView::new();
    crate::ui::margins::text_box(&view);
    view.set_widget_name("words-dialog-entry");
    view.set_wrap_mode(gtk::WrapMode::Word);
    view.buffer().set_text(current);
    let box_height = 3 * LINE_HEIGHT;
    view.set_size_request(-1, box_height);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_child(Some(&view));
    scroller.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    scroller.set_hexpand(true);
    scroller.set_min_content_height(box_height);
    let frame = gtk::Frame::new(None);
    frame.set_child(Some(&scroller));
    frame.set_hexpand(true);
    dialog.set_extra_child(Some(&frame));
    dialog
}

/// So the editor asks for about three lines.
const LINE_HEIGHT: i32 = 24;

/// Read before the response handler runs anything away, through the scroller that holds the view.
fn entry_of(dialog: &adw::MessageDialog) -> String {
    fn walk(node: &gtk::Widget) -> Option<String> {
        if node.widget_name() == "words-dialog-entry" {
            return node.downcast_ref::<gtk::TextView>().map(|view| {
                let buffer = view.buffer();
                let (start, end) = buffer.bounds();
                buffer.text(&start, &end, true).to_string()
            });
        }
        if let Some(child) = node.first_child() {
            let mut cursor = Some(child);
            while let Some(current) = cursor {
                if let Some(found) = walk(&current) {
                    return Some(found);
                }
                cursor = current.next_sibling();
            }
        }
        None
    }
    walk(dialog.upcast_ref()).unwrap_or_default()
}

/// ✎ on an existing box: reword it, or take it away (emptying it, by `press_words_reword`'s rule).
pub fn open_reword(parent: &adw::ApplicationWindow, index: usize, current: &str) {
    let dialog = build(parent, current, true);
    remember(Some(&dialog));
    let w = parent.clone();
    dialog.connect_response(None, move |dialog: &adw::MessageDialog, response| {
        let text = entry_of(dialog);
        match response {
            "save" => {
                produce_page::press_words_reword(&w, index, &text);
            }
            "remove" => {
                produce_page::press_words_remove(&w, index);
            }
            _ => (),
        }
        remember(None);
        dialog.close();
    });
    dialog.present();
}

/// The geometry arrives as fractions of the plate and goes straight to `press_words_place`.
pub fn open_place(parent: &adw::ApplicationWindow, cx: f64, cy: f64, w: f64, h: f64) {
    let dialog = build(parent, "", false);
    remember(Some(&dialog));
    let win = parent.clone();
    dialog.connect_response(None, move |dialog: &adw::MessageDialog, response| {
        if response == "save" {
            let text = entry_of(dialog);
            produce_page::press_words_place(&win, cx, cy, w, h, &text);
        }
        remember(None);
        dialog.close();
    });
    dialog.present();
}

pub fn open_title(parent: &adw::ApplicationWindow, current: &str) {
    let dialog = build(parent, current, true);
    remember(Some(&dialog));
    let w = parent.clone();
    dialog.connect_response(None, move |dialog: &adw::MessageDialog, response| {
        match response {
            "save" => {
                produce_page::press_title_words(&w, &entry_of(dialog));
            }
            "remove" => {
                produce_page::press_title_words(&w, "");
            }
            _ => (),
        }
        remember(None);
        dialog.close();
    });
    dialog.present();
}
