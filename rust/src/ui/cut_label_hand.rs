//! F3.7 🏷 Label by hand — the page half: the press, the form, the live answers. Rules live in `fx_label`.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::fx_label;
use crate::ui::cut_form_buttons;
use crate::ui::cut_form_drawer::Drawer;
use crate::ui::widgets;
use crate::ui::window::{trim_seconds, zoom_field_row};

const DRAWER: Drawer<fx_label::Form> = Drawer::new("label", |page| &page.label_form);

/// F3.7 S1: the status sentence, with the form opened when there is a moment to name; the refusal comes BEFORE
/// any form is drawn.
pub fn press_label_item(window: &adw::ApplicationWindow) -> String {
    let line = cut_form_buttons::known_line();
    match fx_label::press(cut_form_buttons::any_band(), line) {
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
    DRAWER.close(window);
}

/// F3.7 S3: "Label at m:ss" — the fields in [`fx_label::FORM_FIELDS`]'s order on one row (`spec/img/06-label.png`).
pub(crate) fn show_label_form(window: &adw::ApplicationWindow, fx: &cut::Fx) {
    let Some(holder) = DRAWER.emptied(window) else {
        return;
    };

    // Name then Length (§A.7). The name starts EMPTY: a prefilled one would place a word nobody typed (§F3.7);
    // `max_length` enforces the tag's 10-char budget at the keyboard too.
    let name = gtk::Entry::new();
    name.set_widget_name("label-field-name");
    name.set_text(&fx.text);
    name.set_tooltip_text(Some(fx_label::NAME_HELP));
    name.set_width_chars(12);
    name.set_max_length(fx_label::NAME_MAX_CHARS as i32);
    let row = widgets::keyed(fx_label::FORM_FIELDS[0], &name);
    row.append(&zoom_field_row(
        fx_label::FORM_FIELDS[1],
        fx_label::LENGTH_HELP,
        "label-field-length",
        &trim_seconds(fx.dur),
    ));

    holder.append(&DRAWER.heading(&fx_label::form_title(fx.t)));
    holder.append(&row);
    holder.append(&DRAWER.note());
    let form = fx_label::Form {
        t: fx.t,
        name: fx.text.clone(),
        dur: fx.dur,
    };
    DRAWER.shown(window, &holder, form, land_label_form);
}

pub fn label_form_open() -> Option<fx_label::Form> {
    DRAWER.open()
}

/// F3.7 S2/S4: one answer, through [`fx_label::apply`] (empty name, then the 0.4 s floor).
pub fn land_label_form(window: &adw::ApplicationWindow) -> String {
    let stored = match DRAWER.answering(
        window,
        "no label form on this page \u{2014} mark a stretch or put the line down first",
        "no label form open \u{2014} press \u{1f3f7} Label first",
    ) {
        Ok(stored) => stored,
        Err(said) => return said,
    };
    let form = fx_label::Form {
        t: stored.t,
        name: DRAWER
            .find::<gtk::Entry>("label-field-name")
            .map(|entry| entry.text().to_string())
            .unwrap_or_else(|| stored.name.clone()),
        dur: DRAWER.number("label-field-length", stored.dur),
    };
    DRAWER.set(Some(form.clone()));
    DRAWER.answer(window, fx_label::apply(&form), fx_label::placed_status)
}

/// F3.7: Esc closes an open label form; `None` when this window holds none, so the key travels on.
pub fn press_label_esc(window: &adw::ApplicationWindow) -> Option<String> {
    DRAWER.esc(window)
}

pub(crate) fn wire_label_esc(window: &adw::ApplicationWindow) {
    cut_form_buttons::wire_esc(window, press_label_esc);
}
