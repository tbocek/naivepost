//! F3.6 🔊 Volume by hand — the page half of the flow: the press, the form drawer, the live answers.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::fx_volume;
use crate::fx_zoom;
use crate::shell::Page;
use crate::ui::cut_form_live;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window::{find_widget_by_name, selection, trim_seconds, zoom_field_row};
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

/// Only the Cut tab's instance is drawn into: `page_box` runs once per tab, so an unscoped name exists four times.
fn cut_volume_form_name() -> String {
    format!("volume-form-{}", Page::Cut.label())
}

/// Resolved through this window's own content, so a closed window's surviving tree cannot answer.
fn volume_form_box_raw(window: &adw::ApplicationWindow) -> Option<gtk::Box> {
    let content = window.content()?;
    find_widget_by_name(&content, &cut_volume_form_name())?
        .downcast::<gtk::Box>()
        .ok()
}

/// F3.6 S1: nothing is recorded on this press; the form's first answer ([`land_volume_form`]) creates the record.
pub fn press_volume_item(window: &adw::ApplicationWindow) -> String {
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
    match fx_volume::press(band, line) {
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

/// Also on the refusal path, so a form left open cannot sit on screen while the page says there is nothing to do.
pub(crate) fn close_volume_form(window: &adw::ApplicationWindow) {
    cut_form_live::end("volume");
    set_volume_form(None);
    if let Some(holder) = volume_form_box_raw(window) {
        holder.set_visible(false);
    }
    crate::ui::cut_form_frame::set_pinned(
        window,
        crate::ui::cut_form_frame::open_form_title().as_deref(),
    );
}

/// F3.6 S3: the form "Volume a – b" as `spec/img/06-volume.png` lays it out. Built into locals and appended last:
/// GTK asserts on appending a widget that already has a parent.
pub(crate) fn show_volume_form(window: &adw::ApplicationWindow, fx: &cut::Fx) {
    // Hidden first, so the clear below removes exactly what this holder owns.
    let Some(holder) = volume_form_box_raw(window) else {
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
             last_volume_window: cell,
             ..
         }| *cell.borrow_mut() = Some(window.clone()),
    );

    let heading = gtk::Label::new(Some(&fx_volume::form_title(fx.t, fx.dur)));
    heading.set_xalign(0.0);
    heading.add_css_class("title-4");
    heading.set_widget_name("volume-heading");

    let top = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let percent_key = gtk::Label::new(Some(fx_volume::FORM_FIELDS[0]));
    percent_key.set_xalign(0.0);
    let percent = gtk::Entry::new();
    percent.set_widget_name("volume-field-percent");
    percent.set_text(&format!("{:.0}", fx_volume::percent_of(fx.gain)));
    percent.set_tooltip_text(Some(fx_volume::VOLUME_HELP_FULL));
    percent.set_width_chars(6);
    top.append(&percent_key);
    top.append(&percent);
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
    let curve_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let curve_key = gtk::Label::new(Some(fx_volume::FORM_FIELDS[4]));
    curve_key.set_xalign(0.0);
    let curve_choice = gtk::DropDown::from_strings(&fx_zoom::CURVE_CHOICES);
    curve_choice.set_widget_name("volume-field-curve");
    curve_choice.set_tooltip_text(Some(fx_zoom::CURVE_HELP));
    curve_row.append(&curve_key);
    curve_row.append(&curve_choice);
    bottom.append(&curve_row);

    let footer = super::cut_form_buttons::form_note("volume");

    holder.append(&heading);
    holder.append(&top);
    holder.append(&bottom);
    holder.append(&footer);
    holder.set_visible(true);
    // Stored only now the widgets exist, so `volume_form_open()` always means a form is on screen.
    set_volume_form(Some(volume_form_of(fx)));
    cut_form_live::begin(window, "volume");
    wire_volume_fields(window, &curve_choice);
}

fn volume_form_of(fx: &cut::Fx) -> fx_volume::Form {
    fx_volume::Form {
        t: fx.t,
        percent: fx_volume::percent_of(fx.gain),
        dur: fx.dur,
        trans: fx.trans,
        tout: fx.tout,
        curve: fx_zoom::CURVE_CHOICES[0].to_string(),
    }
}

pub fn volume_form_open() -> Option<fx_volume::Form> {
    CUT_PAGE.with(
        |CutPage {
             volume_form: cell, ..
         }| cell.borrow().clone(),
    )
}

fn set_volume_form(form: Option<fx_volume::Form>) {
    CUT_PAGE.with(
        |CutPage {
             volume_form: cell, ..
         }| *cell.borrow_mut() = form,
    );
}

fn volume_form_owner(window: &adw::ApplicationWindow) -> bool {
    CUT_PAGE.with(
        |CutPage {
             last_volume_window: cell,
             ..
         }| {
            cell.borrow()
                .as_ref()
                .map(|w: &adw::ApplicationWindow| w.as_ptr() == window.as_ptr())
                .unwrap_or(false)
        },
    )
}

fn volume_entry(name: &str) -> Option<gtk::Entry> {
    CUT_PAGE.with(
        |CutPage {
             last_volume_window: cell,
             ..
         }| {
            cell.borrow()
                .as_ref()
                .and_then(|w| find_widget_by_name(w.upcast_ref(), name))
                .and_then(|w| w.downcast::<gtk::Entry>().ok())
        },
    )
}

fn volume_dropdown(name: &str) -> Option<gtk::DropDown> {
    CUT_PAGE.with(
        |CutPage {
             last_volume_window: cell,
             ..
         }| {
            cell.borrow()
                .as_ref()
                .and_then(|w| find_widget_by_name(w.upcast_ref(), name))
                .and_then(|w| w.downcast::<gtk::DropDown>().ok())
        },
    )
}

/// F3.6 S3/S4: one answer, through [`fx_volume::apply`] and [`cut_form_live::land`]. The first valid answer creates
/// the record; a refusal writes nothing and shows inside the form.
pub fn land_volume_form(window: &adw::ApplicationWindow) -> String {
    if !volume_form_owner(window) {
        return "no volume form on this page \u{2014} mark a stretch or put the line down first"
            .to_string();
    }
    let Some(stored) = volume_form_open() else {
        return "no volume form open \u{2014} press \u{1f50a} Volume first".to_string();
    };
    // A field that does not parse keeps what the form held: a half-typed "20" must not silence a passage.
    let read = |name: &str, keep: f64| -> f64 {
        volume_entry(name)
            .map(|entry| entry.text().trim().to_string())
            .and_then(|text| text.parse::<f64>().ok())
            .unwrap_or(keep)
    };
    let curve = volume_dropdown("volume-field-curve")
        .and_then(|drop| {
            drop.selected_item()
                .and_downcast::<gtk::StringObject>()
                .map(|item| item.string().to_string())
        })
        .unwrap_or_else(|| stored.curve.clone());
    let form = fx_volume::Form {
        t: stored.t,
        percent: read("volume-field-percent", stored.percent),
        dur: read("volume-field-length", stored.dur),
        trans: read("volume-field-fade-in", stored.trans),
        tout: read("volume-field-fade-out", stored.tout),
        curve,
    };
    set_volume_form(Some(form.clone()));
    match fx_volume::apply(&form) {
        Ok(effect) => {
            let said = fx_volume::placed_status(&effect);
            cut_form_live::land(window, "volume", effect, &said);
            said
        }
        Err(reason) => {
            cut_form_live::refuse(window, "volume", &reason);
            reason
        }
    }
}

pub fn press_volume_esc(window: &adw::ApplicationWindow) -> Option<String> {
    if volume_form_open().is_none() || !volume_form_owner(window) {
        return None;
    }
    let said = cut_form_live::closed_words("volume");
    close_volume_form(window);
    Some(said)
}

fn wire_volume_fields(window: &adw::ApplicationWindow, curve: &gtk::DropDown) {
    super::cut_form_buttons::wire_live_fields(window, "volume", |win| {
        let _ = land_volume_form(win);
    });
    cut_form_live::on_pick(window, curve, land_volume_form);
}

pub(crate) fn wire_volume_esc(window: &adw::ApplicationWindow) {
    crate::ui::cut_form_buttons::wire_esc(window, press_volume_esc);
}

pub fn paused_preview_gain(t: f64) -> f64 {
    fx_volume::heard_while_paused(&crate::ui::window_preview::newest_review_cut().fx, t)
}
