//! F3.7 🏷 Label by hand — the page half: the press, the form, the live answers. Rules live in `fx_label`.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::fx_label;
use crate::shell::Page;
use crate::ui::cut_form_live;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window::{find_widget_by_name, selection, trim_seconds, zoom_field_row};
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

fn cut_label_form_name() -> String {
    format!("label-form-{}", Page::Cut.label())
}

fn label_form_box_raw(window: &adw::ApplicationWindow) -> Option<gtk::Box> {
    let content = window.content()?;
    find_widget_by_name(&content, &cut_label_form_name())?
        .downcast::<gtk::Box>()
        .ok()
}

/// F3.7 S1: the status sentence, with the form opened when there is a moment to name; the refusal comes BEFORE
/// any form is drawn.
pub fn press_label_item(window: &adw::ApplicationWindow) -> String {
    let band = selection()
        .filter(|band| band.length() > 0.0)
        .map(|band| (band.start, band.end));
    let known = WINDOW_PAGE.with(
        |WindowPage {
             window_insert_place_known: cell,
             ..
         }| *cell.borrow(),
    ) == Some(true);
    let line = known.then(crate::ui::cut_paste_line::paste_line);
    match fx_label::press(band, line) {
        fx_label::Pressed::Refused => {
            close_label_form(window);
            fx_label::NO_SECONDS.to_string()
        }
        pressed => {
            // Two seconds wide, unnamed.
            let fx = match (pressed, line) {
                (fx_label::Pressed::MarkAtLine, Some(at)) => fx_label::initial_at_line(at),
                (pressed, _) => fx_label::initial(pressed).unwrap_or_default(),
            };
            let title = fx_label::form_title(fx.t);
            show_label_form(window, &fx);
            format!("{title} \u{2014} name it; the mark lands as you type")
        }
    }
}

pub(crate) fn close_label_form(window: &adw::ApplicationWindow) {
    cut_form_live::end("label");
    set_label_form(None);
    if let Some(holder) = label_form_box_raw(window) {
        holder.set_visible(false);
    }
    crate::ui::cut_form_frame::set_pinned(
        window,
        crate::ui::cut_form_frame::open_form_title().as_deref(),
    );
}

/// F3.7 S3: "Label at m:ss" — the fields in [`fx_label::FORM_FIELDS`]'s order on one row (`spec/img/06-label.png`).
pub(crate) fn show_label_form(window: &adw::ApplicationWindow, fx: &cut::Fx) {
    // Hidden FIRST, so the clear removes exactly what this holder owns.
    let Some(holder) = label_form_box_raw(window) else {
        return;
    };
    holder.set_visible(false);
    let stale: Vec<gtk::Widget> = holder
        .observe_children()
        .iter::<glib::Object>()
        .flatten()
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
        .collect();
    for old in stale {
        holder.remove(&old);
    }
    CUT_PAGE.with(
        |CutPage {
             last_label_window: cell,
             ..
         }| *cell.borrow_mut() = Some(window.clone()),
    );

    let heading = gtk::Label::new(Some(&fx_label::form_title(fx.t)));
    heading.set_xalign(0.0);
    heading.add_css_class("title-4");
    heading.set_widget_name("label-heading");

    // Name then Length (§A.7). The name starts EMPTY: a prefilled one would place a word nobody typed (§F3.7);
    // `max_length` enforces the tag's 10-char budget at the keyboard too.
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let name_key = gtk::Label::new(Some(fx_label::FORM_FIELDS[0]));
    name_key.set_xalign(0.0);
    let name = gtk::Entry::new();
    name.set_widget_name("label-field-name");
    name.set_text(&fx.text);
    name.set_tooltip_text(Some(fx_label::NAME_HELP));
    name.set_width_chars(12);
    name.set_max_length(fx_label::NAME_MAX_CHARS as i32);
    row.append(&name_key);
    row.append(&name);
    row.append(&zoom_field_row(
        fx_label::FORM_FIELDS[1],
        fx_label::LENGTH_HELP,
        "label-field-length",
        &trim_seconds(fx.dur),
    ));

    // No Apply and no Cancel (F3.8 S5): every answer lands as given; ↶ Undo is the way back.
    let footer = super::cut_form_buttons::form_note("label");

    holder.append(&heading);
    holder.append(&row);
    holder.append(&footer);
    holder.set_visible(true);
    // Stored only once the widgets exist in THIS window, so `label_form_open()` always means a form on screen.
    set_label_form(Some(label_form_of(fx)));
    cut_form_live::begin(window, "label");
    super::cut_form_buttons::wire_live_fields(window, "label", |win| {
        let _ = land_label_form(win);
    });
}

fn label_form_of(fx: &cut::Fx) -> fx_label::Form {
    fx_label::Form {
        t: fx.t,
        name: fx.text.clone(),
        dur: fx.dur,
    }
}

pub fn label_form_open() -> Option<fx_label::Form> {
    CUT_PAGE.with(
        |CutPage {
             label_form: cell, ..
         }| cell.borrow().clone(),
    )
}

fn set_label_form(form: Option<fx_label::Form>) {
    CUT_PAGE.with(
        |CutPage {
             label_form: cell, ..
         }| *cell.borrow_mut() = form,
    );
}

fn label_form_owner(window: &adw::ApplicationWindow) -> bool {
    CUT_PAGE.with(
        |CutPage {
             last_label_window: cell,
             ..
         }| {
            cell.borrow()
                .as_ref()
                .map(|w: &adw::ApplicationWindow| w.as_ptr() == window.as_ptr())
                .unwrap_or(false)
        },
    )
}

fn label_entry(name: &str) -> Option<gtk::Entry> {
    CUT_PAGE.with(
        |CutPage {
             last_label_window: cell,
             ..
         }| {
            cell.borrow()
                .as_ref()
                .and_then(|w| find_widget_by_name(w.upcast_ref(), name))
                .and_then(|w| w.downcast::<gtk::Entry>().ok())
        },
    )
}

pub(crate) fn label_entry_of(window: &adw::ApplicationWindow, name: &str) -> Option<gtk::Entry> {
    find_widget_by_name(window.upcast_ref(), name).and_then(|w| w.downcast::<gtk::Entry>().ok())
}

/// F3.7 S2/S4: one answer, through [`fx_label::apply`] (empty name, then the 0.4 s floor) and [`cut_form_live::land`].
pub fn land_label_form(window: &adw::ApplicationWindow) -> String {
    if !label_form_owner(window) {
        return "no label form on this page \u{2014} mark a stretch or put the line down first"
            .to_string();
    }
    let Some(stored) = label_form_open() else {
        return "no label form open \u{2014} press \u{1f3f7} Label first".to_string();
    };
    // An unparsable field keeps the held value: a half-typed "1." must not collapse the moment.
    let read = |name: &str, keep: f64| -> f64 {
        label_entry(name)
            .map(|entry| entry.text().trim().to_string())
            .and_then(|text| text.parse::<f64>().ok())
            .unwrap_or(keep)
    };
    let name = label_entry("label-field-name")
        .map(|entry| entry.text().to_string())
        .unwrap_or_else(|| stored.name.clone());
    let form = fx_label::Form {
        t: stored.t,
        name,
        dur: read("label-field-length", stored.dur),
    };
    set_label_form(Some(form.clone()));
    match fx_label::apply(&form) {
        Ok(effect) => {
            let said = fx_label::placed_status(&effect);
            cut_form_live::land(window, "label", effect, &said);
            said
        }
        Err(reason) => {
            cut_form_live::refuse(window, "label", &reason);
            reason
        }
    }
}

/// F3.7: Esc closes an open label form; `None` when this window holds none, so the key travels on.
pub fn press_label_esc(window: &adw::ApplicationWindow) -> Option<String> {
    if label_form_open().is_none() || !label_form_owner(window) {
        return None;
    }
    let said = cut_form_live::closed_words("label");
    close_label_form(window);
    Some(said)
}

pub(crate) fn wire_label_esc(window: &adw::ApplicationWindow) {
    crate::ui::cut_form_buttons::wire_esc(window, press_label_esc);
}
