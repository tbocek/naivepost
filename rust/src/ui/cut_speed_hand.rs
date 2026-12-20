//! F3.3 ⏩ Speed and stop by hand — the page half: the press, the form, the live answers. Rules live in
//! [`crate::cut_speed`].

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::cut_speed;
use crate::ui::cut_form_drawer::Drawer;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window::{log_line, press_band_esc, trim_seconds, zoom_field_row};
use crate::ui::{cut_form_buttons, cut_form_live, widgets};

const DRAWER: Drawer<cut_speed::Form> = Drawer::new("speed", |page| &page.speed_form);

/// F3.3 S1: the status sentence; nothing is recorded until the form's first answer ([`land_speed_form`]). The
/// refusal comes BEFORE any form; a band under [`cut_speed::MIN_MARKED_SECONDS`] falls through to the line.
pub fn press_speed_item(window: &adw::ApplicationWindow) -> String {
    let line = cut_form_buttons::known_line();
    match cut_speed::press(cut_form_buttons::any_band(), line) {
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

pub(crate) fn close_speed_form(window: &adw::ApplicationWindow) {
    DRAWER.close(window);
}

/// F3.3 S2: "Speed a – b", the fields in [`cut_speed::FORM_FIELDS`]'s order, appended LAST in one pass (GTK
/// asserts on appending a widget that already has a parent).
pub(crate) fn show_speed_form(window: &adw::ApplicationWindow, fx: &cut::Fx) {
    let Some(holder) = DRAWER.emptied(window) else {
        return;
    };

    // `Custom…` last; an unlisted rate opens on Custom rather than snapping to a neighbour.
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
    let rate_row = widgets::keyed(cut_speed::FORM_FIELDS[0], &rate_choice);
    rate_row.append(&custom_rate);

    let sound_choice = gtk::DropDown::from_strings(&cut_speed::SOUND_CHOICES);
    sound_choice.set_widget_name("speed-field-sound");
    let stored = cut_speed::sound_stored(&fx.snd);
    let start = cut_speed::SOUND_CHOICES
        .iter()
        .position(|choice| cut_speed::sound_stored(choice) == stored)
        .unwrap_or(0);
    sound_choice.set_selected(start as u32);
    let sound_row = widgets::keyed(cut_speed::FORM_FIELDS[1], &sound_choice);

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

    holder.append(&DRAWER.heading(&cut_speed::form_title(fx.t, fx.dur)));
    holder.append(&rate_row);
    holder.append(&sound_row);
    holder.append(&cost);
    holder.append(&length);
    holder.append(&fade_in);
    holder.append(&fade_out);
    holder.append(&DRAWER.fixed_curve(cut_speed::FORM_FIELDS[5]));
    holder.append(&DRAWER.note());
    let form = cut_speed::Form {
        t: fx.t,
        dur: fx.dur,
        rate: fx.rate,
        trans: fx.trans,
        tout: fx.tout,
        curve: String::new(),
        snd: cut_speed::sound_stored(&fx.snd),
    };
    // F3.8 S5: typed fields land after their pause, the two dropdowns at once.
    DRAWER.shown(window, &holder, form, land_speed_form);
    cut_form_live::on_pick(window, &rate_choice, land_speed_form);
    cut_form_live::on_pick(window, &sound_choice, land_speed_form);
}

pub fn speed_form_open() -> Option<cut_speed::Form> {
    DRAWER.open()
}

/// A listed row's number, or the typed box when Custom shows; an unparsable entry keeps the held rate.
fn speed_rate_from_form(stored: &cut_speed::Form) -> f64 {
    let listed = DRAWER
        .find::<gtk::DropDown>("speed-field-rate")
        .map(|drop| drop.selected() as usize);
    match listed {
        Some(index) if index < cut_speed::RATES.len() => cut_speed::RATES[index],
        _ => DRAWER.number("speed-field-custom", stored.rate),
    }
}

/// Live only while the dropdown stands on `Custom…` (index == RATES.len()).
pub fn speed_custom_rate_visible() -> bool {
    DRAWER
        .find::<gtk::Entry>("speed-field-custom")
        .is_some_and(|entry| entry.is_sensitive())
}

fn refresh_custom_rate_sensitivity(drop: &gtk::DropDown, custom: &gtk::Entry) {
    let custom_showing = drop.selected() as usize >= cut_speed::RATES.len();
    custom.set_sensitive(custom_showing);
}

/// F3.3 S3: one answer, through [`cut_speed::apply`] and [`cut_form_live::land`].
pub fn land_speed_form(window: &adw::ApplicationWindow) -> String {
    let stored = match DRAWER.answering(
        window,
        "no speed form on this page \u{2014} mark a stretch or put the line down first",
        "no speed form open \u{2014} press \u{23e9} Speed first",
    ) {
        Ok(stored) => stored,
        Err(said) => return said,
    };
    let sound_index = DRAWER
        .find::<gtk::DropDown>("speed-field-sound")
        .map(|drop| drop.selected() as usize)
        .unwrap_or(0);
    let snd = cut_speed::SOUND_CHOICES
        .get(sound_index)
        .copied()
        .unwrap_or(cut_speed::SOUND_CHOICES[0]);
    let form = cut_speed::Form {
        t: stored.t,
        dur: DRAWER.number("speed-field-length", stored.dur),
        rate: speed_rate_from_form(&stored),
        trans: DRAWER.number("speed-field-fade-in", stored.trans),
        tout: DRAWER.number("speed-field-fade-out", stored.tout),
        curve: stored.curve.clone(),
        snd: cut_speed::sound_stored(snd),
    };
    DRAWER.set(Some(form.clone()));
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
    if let Some(note) = widgets::find::<gtk::Label>(window, "speed-cost-note") {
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
    DRAWER.esc(window)
}

pub(crate) fn wire_speed_esc(window: &adw::ApplicationWindow) {
    cut_form_buttons::wire_esc(window, press_speed_esc);
}

/// F3.8 S3: the band's Esc; lets the key travel on when this window holds no effect, so a form's or an arm's
/// controller (wired before this one) handles it.
pub(crate) fn wire_band_esc(window: &adw::ApplicationWindow) {
    let controller = cut_form_buttons::wire_esc(window, press_band_esc);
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
