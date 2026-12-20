//! F3.6 🔊 Volume by hand — the page half of the flow: the press, the form drawer, the live answers.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::fx_volume;
use crate::fx_zoom;
use crate::ui::cut_form_drawer::Drawer;
use crate::ui::window::{trim_seconds, zoom_field_row};
use crate::ui::{cut_form_buttons, cut_form_live, widgets};

const DRAWER: Drawer<fx_volume::Form> = Drawer::new("volume", |page| &page.volume_form);

/// F3.6 S1: nothing is recorded on this press; the form's first answer ([`land_volume_form`]) creates the record.
pub fn press_volume_item(window: &adw::ApplicationWindow) -> String {
    let line = cut_form_buttons::known_line();
    match fx_volume::press(cut_form_buttons::any_band(), line) {
        fx_volume::Pressed::Refused => {
            close_volume_form(window);
            fx_volume::NO_SECONDS.to_string()
        }
        pressed => {
            let fx = match (pressed, line) {
                (fx_volume::Pressed::LoudAtLine, Some(at)) => fx_volume::initial_at_line(at),
                (pressed, _) => fx_volume::initial(pressed).unwrap_or_default(),
            };
            let title = fx_volume::form_title(fx.t, fx.dur);
            show_volume_form(window, &fx);
            format!("{title} \u{2014} say the percent; it lands as you type")
        }
    }
}

pub(crate) fn close_volume_form(window: &adw::ApplicationWindow) {
    DRAWER.close(window);
}

/// F3.6 S3: the form "Volume a – b" as `spec/img/06-volume.png` lays it out.
pub(crate) fn show_volume_form(window: &adw::ApplicationWindow, fx: &cut::Fx) {
    let Some(holder) = DRAWER.emptied(window) else {
        return;
    };

    let percent = gtk::Entry::new();
    percent.set_widget_name("volume-field-percent");
    percent.set_text(&format!("{:.0}", fx_volume::percent_of(fx.gain)));
    percent.set_tooltip_text(Some(fx_volume::VOLUME_HELP_FULL));
    percent.set_width_chars(6);
    let top = widgets::keyed(fx_volume::FORM_FIELDS[0], &percent);
    top.append(&zoom_field_row(
        fx_volume::FORM_FIELDS[1],
        &format!(
            "how long the change lasts, in the video's own seconds; {} s is the shortest this form takes",
            fx_volume::MIN_SECONDS
        ),
        "volume-field-length",
        &trim_seconds(fx.dur),
    ));

    let bottom = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    bottom.append(&zoom_field_row(
        fx_volume::FORM_FIELDS[2],
        fx_volume::FADE_IN_HELP,
        "volume-field-fade-in",
        &trim_seconds(fx.trans),
    ));
    bottom.append(&zoom_field_row(
        fx_volume::FORM_FIELDS[3],
        fx_volume::FADE_OUT_HELP,
        "volume-field-fade-out",
        &trim_seconds(fx.tout),
    ));
    let curve_choice = gtk::DropDown::from_strings(&fx_zoom::CURVE_CHOICES);
    curve_choice.set_widget_name("volume-field-curve");
    curve_choice.set_tooltip_text(Some(fx_zoom::CURVE_HELP));
    bottom.append(&widgets::keyed(fx_volume::FORM_FIELDS[4], &curve_choice));

    holder.append(&DRAWER.heading(&fx_volume::form_title(fx.t, fx.dur)));
    holder.append(&top);
    holder.append(&bottom);
    holder.append(&DRAWER.note());
    let form = fx_volume::Form {
        t: fx.t,
        percent: fx_volume::percent_of(fx.gain),
        dur: fx.dur,
        trans: fx.trans,
        tout: fx.tout,
        curve: fx_zoom::CURVE_CHOICES[0].to_string(),
    };
    DRAWER.shown(window, &holder, form, land_volume_form);
    cut_form_live::on_pick(window, &curve_choice, land_volume_form);
}

pub fn volume_form_open() -> Option<fx_volume::Form> {
    DRAWER.open()
}

/// F3.6 S3/S4: one answer, through [`fx_volume::apply`]. The first valid answer creates the record; a refusal
/// writes nothing and shows inside the form.
pub fn land_volume_form(window: &adw::ApplicationWindow) -> String {
    let stored = match DRAWER.answering(
        window,
        "no volume form on this page \u{2014} mark a stretch or put the line down first",
        "no volume form open \u{2014} press \u{1f50a} Volume first",
    ) {
        Ok(stored) => stored,
        Err(said) => return said,
    };
    let curve = DRAWER
        .find::<gtk::DropDown>("volume-field-curve")
        .and_then(|drop| {
            drop.selected_item()
                .and_downcast::<gtk::StringObject>()
                .map(|item| item.string().to_string())
        })
        .unwrap_or_else(|| stored.curve.clone());
    let form = fx_volume::Form {
        t: stored.t,
        percent: DRAWER.number("volume-field-percent", stored.percent),
        dur: DRAWER.number("volume-field-length", stored.dur),
        trans: DRAWER.number("volume-field-fade-in", stored.trans),
        tout: DRAWER.number("volume-field-fade-out", stored.tout),
        curve,
    };
    DRAWER.set(Some(form.clone()));
    DRAWER.answer(window, fx_volume::apply(&form), fx_volume::placed_status)
}

pub fn press_volume_esc(window: &adw::ApplicationWindow) -> Option<String> {
    DRAWER.esc(window)
}

pub(crate) fn wire_volume_esc(window: &adw::ApplicationWindow) {
    cut_form_buttons::wire_esc(window, press_volume_esc);
}

pub fn paused_preview_gain(t: f64) -> f64 {
    fx_volume::heard_while_paused(&crate::ui::window_preview::newest_review_cut().fx, t)
}
