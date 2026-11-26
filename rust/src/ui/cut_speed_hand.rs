//! F3.3 ⏩ Speed and stop by hand — the page half: the press, the form, the live answers. Rules live in
//! [`crate::cut_speed`].

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::cut_speed;
use crate::fx_zoom;
use crate::shell::Page;
use crate::ui::cut_form_live;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window::{
    find_status, find_widget_by_name, log_line, press_band_esc, selection, trim_seconds,
    zoom_field_row,
};
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

/// F3.3 S1: the status sentence; nothing is recorded until the form's first answer ([`land_speed_form`]). The
/// refusal comes BEFORE any form; a band under [`cut_speed::MIN_MARKED_SECONDS`] falls through to the line.
pub fn press_speed_item(window: &adw::ApplicationWindow) -> String {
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
    match cut_speed::press(band, line) {
        cut_speed::Pressed::Refused => {
            close_speed_form(window);
            cut_speed::NO_SECONDS.to_string()
        }
        pressed => {
            // Half speed over the marked seconds, or a stop faded on and off; `t`/`dur` are the form's Length.
            let fx = match (pressed, line) {
                (cut_speed::Pressed::StopAtLine, Some(at)) => cut_speed::initial_at_line(at),
                (pressed, _) => cut_speed::initial(pressed).unwrap_or_default(),
            };
            let title = cut_speed::form_title(fx.t, fx.dur);
            show_speed_form(window, &fx);
            format!("{title} \u{2014} say the rate; it lands as you choose")
        }
    }
}

/// Scoped per window: `page_box` runs once per tab, so an unscoped name would exist four times.
fn cut_speed_form_name() -> String {
    format!("speed-form-{}", Page::Cut.label())
}

/// Through THIS window's content, so a closed window's surviving tree cannot answer for a live one.
fn speed_form_box_raw(window: &adw::ApplicationWindow) -> Option<gtk::Box> {
    let content = window.content()?;
    find_widget_by_name(&content, &cut_speed_form_name())?
        .downcast::<gtk::Box>()
        .ok()
}

/// The refusal path uses it too, so no form lingers while the page says there is nothing to work on.
pub(crate) fn close_speed_form(window: &adw::ApplicationWindow) {
    cut_form_live::end("speed");
    set_speed_form(None);
    if let Some(holder) = speed_form_box_raw(window) {
        holder.set_visible(false);
    }
    crate::ui::cut_form_frame::set_pinned(
        window,
        crate::ui::cut_form_frame::open_form_title().as_deref(),
    );
}

/// F3.3 S2: "Speed a – b", the fields in [`cut_speed::FORM_FIELDS`]'s order, appended LAST in one pass (GTK
/// asserts on appending a widget that already has a parent).
pub(crate) fn show_speed_form(window: &adw::ApplicationWindow, fx: &cut::Fx) {
    // Hidden FIRST, so the clear removes exactly what this holder owns.
    let Some(holder) = speed_form_box_raw(window) else {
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
             last_speed_window: cell,
             ..
         }| *cell.borrow_mut() = Some(window.clone()),
    );

    let heading = gtk::Label::new(Some(&cut_speed::form_title(fx.t, fx.dur)));
    heading.set_xalign(0.0);
    heading.add_css_class("title-4");
    heading.set_widget_name("speed-heading");

    // `Custom…` last; an unlisted rate opens on Custom rather than snapping to a neighbour.
    let rate_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let rate_key = gtk::Label::new(Some(cut_speed::FORM_FIELDS[0]));
    rate_key.set_xalign(0.0);
    let rate_labels: Vec<String> = cut_speed::RATES
        .iter()
        .map(|rate| cut_speed::rate_label(*rate))
        .chain(std::iter::once(cut_speed::CUSTOM.to_string()))
        .collect();
    let rate_items: Vec<&str> = rate_labels.iter().map(String::as_str).collect();
    let rate_choice = gtk::DropDown::from_strings(&rate_items);
    rate_choice.set_widget_name("speed-field-rate");
    rate_choice.set_selected(cut_speed::rate_index(fx.rate) as u32);
    // Greyed until Custom is showing: two live controls for one question would disagree.
    let custom_rate = gtk::Entry::new();
    custom_rate.set_widget_name("speed-field-custom");
    custom_rate.set_width_chars(6);
    custom_rate.set_text(&trim_seconds(fx.rate));
    custom_rate.set_tooltip_text(Some("a rate of your own, if none of the listed ones is it"));
    refresh_custom_rate_sensitivity(&rate_choice, &custom_rate);
    rate_choice.connect_selected_notify({
        let custom = custom_rate.clone();
        move |drop| refresh_custom_rate_sensitivity(drop, &custom)
    });
    rate_row.append(&rate_key);
    rate_row.append(&rate_choice);
    rate_row.append(&custom_rate);

    let sound_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let sound_key = gtk::Label::new(Some(cut_speed::FORM_FIELDS[1]));
    sound_key.set_xalign(0.0);
    let sound_choice = gtk::DropDown::from_strings(&cut_speed::SOUND_CHOICES);
    sound_choice.set_widget_name("speed-field-sound");
    let stored = cut_speed::sound_stored(&fx.snd);
    let start = cut_speed::SOUND_CHOICES
        .iter()
        .position(|choice| cut_speed::sound_stored(choice) == stored)
        .unwrap_or(0);
    sound_choice.set_selected(start as u32);
    sound_row.append(&sound_key);
    sound_row.append(&sound_choice);

    let cost = gtk::Label::new(Some(&cut_speed::cost_note(stored, fx.rate, fx.dur)));
    cost.set_xalign(0.0);
    cost.set_wrap(true);
    cost.add_css_class("dim-label");
    cost.set_widget_name("speed-cost-note");

    let length = zoom_field_row(
        cut_speed::FORM_FIELDS[2],
        "how long the effect lasts, in the video's own seconds",
        "speed-field-length",
        &trim_seconds(fx.dur),
    );
    let fade_in = zoom_field_row(
        cut_speed::FORM_FIELDS[3],
        &cut_speed::fade_in_help(),
        "speed-field-fade-in",
        &trim_seconds(fx.trans),
    );
    let fade_out = zoom_field_row(
        cut_speed::FORM_FIELDS[4],
        "and back to normal. Same price going out as coming in.",
        "speed-field-fade-out",
        &trim_seconds(fx.tout),
    );
    // `cut_speed::apply` reads it through `fx_zoom::curve_stored`, so offer only what that understands.
    let curve_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let curve_key = gtk::Label::new(Some(cut_speed::FORM_FIELDS[5]));
    curve_key.set_xalign(0.0);
    let curve_value = gtk::Label::new(Some(fx_zoom::CURVE_CHOICES[0]));
    curve_value.set_widget_name("speed-field-curve");
    curve_value.set_tooltip_text(Some(fx_zoom::CURVE_HELP));
    curve_row.append(&curve_key);
    curve_row.append(&curve_value);

    // No Apply and no Cancel (F3.8 S5): every answer lands as given; ↶ Undo is the way back.
    let footer = super::cut_form_buttons::form_note("speed");

    holder.append(&heading);
    holder.append(&rate_row);
    holder.append(&sound_row);
    holder.append(&cost);
    holder.append(&length);
    holder.append(&fade_in);
    holder.append(&fade_out);
    holder.append(&curve_row);
    holder.append(&footer);
    holder.set_visible(true);
    // Stored only once the widgets exist in THIS window, so `speed_form_open()` always means a form on screen.
    set_speed_form(Some(form_of(fx)));
    cut_form_live::begin(window, "speed");

    wire_speed_fields(window, &rate_choice, &sound_choice);
}

pub(crate) fn form_of(fx: &cut::Fx) -> cut_speed::Form {
    cut_speed::Form {
        t: fx.t,
        dur: fx.dur,
        rate: fx.rate,
        trans: fx.trans,
        tout: fx.tout,
        curve: String::new(),
        snd: cut_speed::sound_stored(&fx.snd),
    }
}

pub fn speed_form_open() -> Option<cut_speed::Form> {
    CUT_PAGE.with(
        |CutPage {
             speed_form: cell, ..
         }| cell.borrow().clone(),
    )
}

fn set_speed_form(form: Option<cut_speed::Form>) {
    CUT_PAGE.with(
        |CutPage {
             speed_form: cell, ..
         }| *cell.borrow_mut() = form,
    );
}

fn speed_entry(name: &str) -> Option<gtk::Entry> {
    CUT_PAGE.with(
        |CutPage {
             last_speed_window: cell,
             ..
         }| {
            cell.borrow()
                .as_ref()
                .and_then(|w| find_widget_by_name(w.upcast_ref(), name))
                .and_then(|w| w.downcast::<gtk::Entry>().ok())
        },
    )
}

fn speed_dropdown(name: &str) -> Option<gtk::DropDown> {
    CUT_PAGE.with(
        |CutPage {
             last_speed_window: cell,
             ..
         }| {
            cell.borrow()
                .as_ref()
                .and_then(|w| find_widget_by_name(w.upcast_ref(), name))
                .and_then(|w| w.downcast::<gtk::DropDown>().ok())
        },
    )
}

/// Two windows holding one would write an answer into whichever tree is reached first.
fn speed_form_owner(window: &adw::ApplicationWindow) -> bool {
    CUT_PAGE.with(
        |CutPage {
             last_speed_window: cell,
             ..
         }| {
            cell.borrow()
                .as_ref()
                .map(|w: &adw::ApplicationWindow| w.as_ptr() == window.as_ptr())
                .unwrap_or(false)
        },
    )
}

/// A listed row's number, or the typed box when Custom shows; an unparsable entry keeps the held rate.
fn speed_rate_from_form(stored: &cut_speed::Form) -> f64 {
    let listed = speed_dropdown("speed-field-rate").map(|drop| drop.selected() as usize);
    match listed {
        Some(index) if index < cut_speed::RATES.len() => cut_speed::RATES[index],
        _ => speed_entry("speed-field-custom")
            .map(|entry| entry.text().trim().to_string())
            .and_then(|text| text.parse::<f64>().ok())
            .unwrap_or(stored.rate),
    }
}

/// Live only while the dropdown stands on `Custom…` (index == RATES.len()).
pub fn speed_custom_rate_visible() -> bool {
    CUT_PAGE.with(
        |CutPage {
             last_speed_window: cell,
             ..
         }| {
            cell.borrow()
                .as_ref()
                .and_then(|w| find_widget_by_name(w.upcast_ref(), "speed-field-custom"))
                .and_then(|w| w.downcast::<gtk::Entry>().ok())
                .map(|entry| entry.is_sensitive())
                .unwrap_or(false)
        },
    )
}

fn refresh_custom_rate_sensitivity(drop: &gtk::DropDown, custom: &gtk::Entry) {
    let custom_showing = drop.selected() as usize >= cut_speed::RATES.len();
    custom.set_sensitive(custom_showing);
}

/// F3.3 S3: one answer, through [`cut_speed::apply`] and [`cut_form_live::land`].
pub fn land_speed_form(window: &adw::ApplicationWindow) -> String {
    if !speed_form_owner(window) {
        return "no speed form on this page \u{2014} mark a stretch or put the line down first"
            .to_string();
    }
    let Some(stored) = speed_form_open() else {
        return "no speed form open \u{2014} press \u{23e9} Speed first".to_string();
    };
    let read = |name: &str, keep: f64| -> f64 {
        speed_entry(name)
            .map(|entry| entry.text().trim().to_string())
            .and_then(|text| text.parse::<f64>().ok())
            .unwrap_or(keep)
    };
    let sound_index = speed_dropdown("speed-field-sound")
        .map(|drop| drop.selected() as usize)
        .unwrap_or(0);
    let snd = cut_speed::SOUND_CHOICES
        .get(sound_index)
        .copied()
        .unwrap_or(cut_speed::SOUND_CHOICES[0]);
    let form = cut_speed::Form {
        t: stored.t,
        dur: read("speed-field-length", stored.dur),
        rate: speed_rate_from_form(&stored),
        trans: read("speed-field-fade-in", stored.trans),
        tout: read("speed-field-fade-out", stored.tout),
        curve: stored.curve.clone(),
        snd: cut_speed::sound_stored(snd),
    };
    set_speed_form(Some(form.clone()));
    refresh_cost_note(window, &form);
    let effect = cut_speed::apply(&form);
    let cut_ = crate::ui::window_preview::newest_review_cut();
    // §9: refuse a stop at a dropped second or a card BEFORE writing (a stop holds a frame); the form stays open.
    if crate::fx_record::is_stop(&effect) && !cut_.segs.is_empty() {
        if let Err(reason) = crate::effect_overlap::place_stop(effect.t, &cut_.segs) {
            cut_form_live::refuse(window, "speed", &reason);
            return reason;
        }
    }
    let said = cut_speed::placed_status(&effect);
    let first = cut_form_live::target().is_some_and(|target| target.written.is_none());
    cut_form_live::land(window, "speed", effect.clone(), &said);
    // §9: `own`/`scene` sound cannot follow the picture's clock in one player, so the preview says the render
    // differs, once per visit.
    if first {
        if let Some(notice) = crate::effect_overlap::says_render_only(&effect.snd) {
            log_line(notice);
        } else if let Some(agree) = sound_promise(&effect.snd) {
            // `""` and `pitch` follow the picture in both players; `mute` is settled by the render.
            log_line(agree);
        }
    }
    said
}

fn refresh_cost_note(window: &adw::ApplicationWindow, form: &cut_speed::Form) {
    if let Some(note) = find_widget_by_name(window.upcast_ref(), "speed-cost-note")
        .and_then(|w| w.downcast::<gtk::Label>().ok())
    {
        note.set_text(&cut_speed::cost_note(form.snd, form.rate, form.dur));
    }
}

/// §9's two remaining sound rows ([`crate::effect_overlap::says_render_only`] covers `own`/`scene`).
pub fn sound_promise(snd: &str) -> Option<&'static str> {
    if crate::effect_overlap::preview_plays_pitch_as_render(snd) {
        return Some("the preview plays this sound the way the render does");
    }
    crate::effect_overlap::says_render_only(snd)
        .is_none()
        .then_some("the preview silences the whole bed, and so now does the render")
}

/// F3.3: Esc closes an open speed form; `None` when nothing was open, so the key travels on.
pub fn press_speed_esc(window: &adw::ApplicationWindow) -> Option<String> {
    if speed_form_open().is_none() || !speed_form_owner(window) {
        return None;
    }
    let said = cut_form_live::closed_words("speed");
    close_speed_form(window);
    Some(said)
}

/// F3.8 S5: typed fields land after their pause, the two dropdowns at once.
pub(crate) fn wire_speed_fields(
    window: &adw::ApplicationWindow,
    rate: &gtk::DropDown,
    sound: &gtk::DropDown,
) {
    super::cut_form_buttons::wire_live_fields(window, "speed", |win| {
        let _ = land_speed_form(win);
    });
    cut_form_live::on_pick(window, rate, land_speed_form);
    cut_form_live::on_pick(window, sound, land_speed_form);
}

pub(crate) fn wire_speed_esc(window: &adw::ApplicationWindow) {
    crate::ui::cut_form_buttons::wire_esc(window, press_speed_esc);
}

/// F3.8 S3: the band's Esc; lets the key travel on when this window holds no effect, so a form's or an arm's
/// controller (wired before this one) handles it.
pub(crate) fn wire_band_esc(window: &adw::ApplicationWindow) {
    let controller = gtk::EventControllerKey::new();
    let win = window.clone();
    controller.connect_key_pressed(move |_ctrl, key, _code, _mods| {
        if key != gtk::gdk::Key::Escape {
            return glib::Propagation::Proceed;
        }
        match press_band_esc(&win) {
            Some(said) => {
                if let Some(status_line) = find_status(win.upcast_ref()) {
                    status_line.set_text(&said);
                }
                glib::Propagation::Stop
            }
            None => glib::Propagation::Proceed,
        }
    });
    window.add_controller(controller.clone());
    CUT_PAGE.with(
        |CutPage {
             band_esc_keys: cell,
             ..
         }| *cell.borrow_mut() = Some(controller),
    );
}

pub fn band_esc_controller() -> Option<gtk::EventControllerKey> {
    CUT_PAGE.with(
        |CutPage {
             band_esc_keys: cell,
             ..
         }| cell.borrow().clone(),
    )
}
