//! F3.4 ✐ Text (caption) by hand — the arm, the form drawer, the live answers — plus F3.2's Aspect-ratio dropdown,
//! which repaints the same readout row.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::cut_screen;
use crate::fx_aspect;
use crate::fx_record;
use crate::fx_text;
use crate::fx_zoom;
use crate::shell::Page;
use crate::ui::cut_label_hand::label_entry_of as text_entry_of;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window::{
    find_widget_by_name, log_line, record_edit, refresh_effects_lane, refresh_selection_readout,
    trim_seconds, zoom_field_row,
};
use crate::ui::{cut_form_buttons, cut_form_frame, cut_form_live};

pub fn press_text_item(window: &adw::ApplicationWindow) -> String {
    // A marked stretch outranks the line; a band under `cut_speed::MIN_MARKED_SECONDS` is not a band (as F3.3).
    let marked = cut_form_buttons::marked_band();
    match fx_text::arm(text_armed()) {
        fx_text::Press::Armed => {
            set_text_armed(true);
            fx_text::arm_words(marked)
        }
        fx_text::Press::Disarmed => {
            set_text_armed(false);
            close_text_form(window);
            // `fx_text` has no disarm sentence, so this is the shape `press_zoom_item` gives for taking an arm off.
            "text disarmed \u{2014} the picture stops waiting for a box".to_string()
        }
    }
}

fn cut_text_form_name() -> String {
    format!("text-form-{}", Page::Cut.label())
}

fn text_form_box_raw(window: &adw::ApplicationWindow) -> Option<gtk::Box> {
    let content = window.content()?;
    find_widget_by_name(&content, &cut_text_form_name())?
        .downcast::<gtk::Box>()
        .ok()
}

pub(crate) fn close_text_form(window: &adw::ApplicationWindow) {
    cut_form_live::end("text");
    set_text_form(None);
    if let Some(holder) = text_form_box_raw(window) {
        holder.set_visible(false);
    }
    crate::ui::cut_form_frame::set_pinned(
        window,
        crate::ui::cut_form_frame::open_form_title().as_deref(),
    );
}

pub(crate) fn show_text_form(window: &adw::ApplicationWindow, fx: &cut::Fx) {
    // Hidden first: while invisible its children cannot read as "already parented here" to a later pass.
    let Some(holder) = text_form_box_raw(window) else {
        return;
    };
    holder.set_visible(false);
    cut_form_frame::clear_children(&holder);
    CUT_PAGE.with(
        |CutPage {
             last_text_window: cell,
             ..
         }| *cell.borrow_mut() = Some(window.clone()),
    );

    let heading = gtk::Label::new(Some(&fx_text::form_title(fx.t)));
    heading.set_xalign(0.0);
    heading.add_css_class("title-4");
    heading.set_widget_name("text-heading");

    // A TextView, not an Entry, on purpose: Enter must start a new line inside `fx_text::WORDS_ROWS`.
    let words_row = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let words_key = gtk::Label::new(Some(fx_text::FORM_FIELDS[0]));
    words_key.set_xalign(0.0);
    let words_view = gtk::TextView::new();
    crate::ui::margins::text_box(&words_view);
    words_view.set_widget_name("text-field-words");
    words_view.set_wrap_mode(gtk::WrapMode::WordChar);
    words_view.set_tooltip_text(Some(fx_text::WORDS_HELP));
    words_view.set_size_request(-1, 18 * fx_text::WORDS_ROWS as i32);
    words_view.set_hexpand(true);
    words_view.set_halign(gtk::Align::Fill);
    if !fx.text.is_empty() {
        words_view.buffer().insert_at_cursor(&fx.text);
    }
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_child(Some(&words_view));
    scroller.set_policy(gtk::PolicyType::External, gtk::PolicyType::Automatic);
    scroller.set_hexpand(true);
    scroller.set_halign(gtk::Align::Fill);
    words_row.append(&words_key);
    words_row.append(&scroller);
    words_row.set_hexpand(true);
    words_row.set_halign(gtk::Align::Fill);

    let length = zoom_field_row(
        fx_text::FORM_FIELDS[1],
        "how long the caption stays on screen",
        "text-field-length",
        &trim_seconds(fx.dur),
    );
    let fades = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    fades.append(&zoom_field_row(
        fx_text::FORM_FIELDS[2],
        fx_text::FADES_HELP,
        "text-field-fade-in",
        &trim_seconds(fx.trans),
    ));
    fades.append(&zoom_field_row(
        fx_text::FORM_FIELDS[3],
        fx_text::FADES_HELP,
        "text-field-fade-out",
        &trim_seconds(fx.tout),
    ));
    // One curve today, shown as a label: `fx_text::apply` feeds it through `fx_zoom::curve_stored`, as zoom and speed.
    let curve_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let curve_key = gtk::Label::new(Some(fx_text::FORM_FIELDS[4]));
    curve_key.set_xalign(0.0);
    let curve_value = gtk::Label::new(Some(fx_zoom::CURVE_CHOICES[0]));
    curve_value.set_widget_name("text-field-curve");
    curve_value.set_tooltip_text(Some(fx_zoom::CURVE_HELP));
    curve_row.append(&curve_key);
    curve_row.append(&curve_value);

    // No Apply and no Cancel (F3.8 S5): every answer lands as it is given; ↶ Undo is the way back.
    let footer = super::cut_form_buttons::form_note("text");

    holder.append(&heading);
    holder.append(&words_row);
    holder.append(&length);
    holder.append(&fades);
    holder.append(&curve_row);
    holder.append(&footer);
    holder.set_visible(true);
    set_text_form(Some(caption_form_of(fx)));
    cut_form_live::begin(window, "text");
    cut_form_buttons::wire_live_fields(window, "text", |win| {
        let _ = land_text_form(win);
    });
}

fn caption_form_of(fx: &cut::Fx) -> fx_text::Form {
    fx_text::Form {
        t: fx.t,
        dur: fx.dur,
        trans: fx.trans,
        tout: fx.tout,
        curve: String::new(),
        words: fx.text.clone(),
        on: fx_text::Box_ {
            cx: fx.cx.unwrap_or(fx_text::LOWER_THIRD.cx),
            cy: fx.cy.unwrap_or(fx_text::LOWER_THIRD.cy),
            wf: fx.wf.unwrap_or(fx_text::LOWER_THIRD.wf),
            hf: fx.hf.unwrap_or(fx_text::LOWER_THIRD.hf),
        },
    }
}

pub fn text_armed() -> bool {
    CUT_PAGE.with(
        |CutPage {
             text_armed: cell, ..
         }| cell.get(),
    )
}

pub fn release_text_arm_only() {
    set_text_armed(false);
}

fn set_text_armed(armed: bool) {
    CUT_PAGE.with(
        |CutPage {
             text_armed: cell, ..
         }| cell.set(armed),
    );
}

pub fn text_form_open() -> Option<fx_text::Form> {
    CUT_PAGE.with(
        |CutPage {
             text_form: cell, ..
         }| cell.borrow().clone(),
    )
}

fn set_text_form(form: Option<fx_text::Form>) {
    CUT_PAGE.with(
        |CutPage {
             text_form: cell, ..
         }| *cell.borrow_mut() = form,
    );
}

fn text_entry(name: &str) -> Option<gtk::Entry> {
    text_entry_of(&current_text_window().unwrap_or_default(), name)
}

fn current_text_window() -> Option<adw::ApplicationWindow> {
    CUT_PAGE.with(
        |CutPage {
             last_text_window: cell,
             ..
         }| cell.borrow().clone(),
    )
}

fn text_form_owner(window: &adw::ApplicationWindow) -> bool {
    CUT_PAGE.with(
        |CutPage {
             last_text_window: cell,
             ..
         }| cut_form_buttons::owns_form(&cell.borrow(), window),
    )
}

/// F3.4 S3: one answer through [`fx_text::apply`] (no words is a refusal), landed in place on the caption the form
/// was opened on, or as the new one the first valid answer creates.
pub fn land_text_form(window: &adw::ApplicationWindow) -> String {
    if !text_form_owner(window) {
        return "no caption form on this page \u{2014} press \u{275d} Text first".to_string();
    }
    let Some(stored) = text_form_open() else {
        return "no caption form open \u{2014} press \u{275d} Text first".to_string();
    };
    // A non-parsing entry keeps what the form held, so a half-typed number cannot place a 0-second caption.
    let read = |name: &str, keep: f64| -> f64 {
        text_entry(name)
            .map(|entry| entry.text().trim().to_string())
            .and_then(|text| text.parse::<f64>().ok())
            .unwrap_or(keep)
    };
    let form = fx_text::Form {
        t: stored.t,
        dur: read("text-field-length", stored.dur),
        trans: read("text-field-fade-in", stored.trans),
        tout: read("text-field-fade-out", stored.tout),
        curve: stored.curve.clone(),
        words: text_words().unwrap_or(stored.words.clone()),
        on: stored.on,
    };
    set_text_form(Some(form.clone()));
    match fx_text::apply(&form) {
        Ok(fx) => {
            // `fx_record`'s own sentence: a hand-placed caption and a dropdown-recorded one are the same news.
            let said = fx_record::recorded_status(cut::EffectKind::Text);
            cut_form_live::land(window, "text", fx, &said);
            set_text_armed(false);
            said
        }
        Err(reason) => {
            cut_form_live::refuse(window, "text", &reason);
            reason
        }
    }
}

pub fn text_type_words(window: &adw::ApplicationWindow, words: &str) -> String {
    find_widget_by_name(window.upcast_ref(), "text-field-words")
        .and_then(|w| w.downcast::<gtk::TextView>().ok())
        .map(|view| {
            view.buffer().set_text(words);
            // The page watches this buffer (`note_typing`), so the repaint is the one a keystroke gets.
            format!("typed {words}")
        })
        .unwrap_or_else(|| {
            "no caption form on this page \u{2014} press \u{275d} Text first".to_string()
        })
}

fn text_words() -> Option<String> {
    CUT_PAGE.with(
        |CutPage {
             last_text_window: cell,
             ..
         }| {
            cell.borrow()
                .as_ref()
                .and_then(|w| find_widget_by_name(w.upcast_ref(), "text-field-words"))
                .and_then(|w| w.downcast::<gtk::TextView>().ok())
                .map(|view| {
                    let buffer = view.buffer();
                    let (start, end) = buffer.bounds();
                    buffer.text(&start, &end, true).to_string()
                })
        },
    )
}

pub fn press_text_esc(window: &adw::ApplicationWindow) -> Option<String> {
    if text_form_open().is_some() && text_form_owner(window) {
        let said = cut_form_live::closed_words("text");
        close_text_form(window);
        set_text_armed(false);
        return Some(said);
    }
    if text_armed() {
        set_text_armed(false);
        return Some("text released \u{2014} no box was drawn".to_string());
    }
    None
}

pub(crate) fn wire_text_esc(window: &adw::ApplicationWindow) {
    cut_form_buttons::wire_esc(window, press_text_esc);
}

pub fn text_drag_ended_with_source(
    window: &adw::ApplicationWindow,
    from: (f64, f64),
    to: (f64, f64),
    source: (f64, f64),
) -> String {
    let choice = fx_text::drag_choice(from, to);
    let line = cut_form_buttons::known_line();
    let selection = cut_form_buttons::marked_band();
    match fx_text::place(choice, line, selection, source) {
        Some(fx) => {
            show_text_form(window, &fx);
            format!(
                "{} \u{2014} type the words; they land on the picture as you type",
                fx_text::form_title(fx.t)
            )
        }
        // No line and no selection: no form, since a chooser with no moment cannot be answered. §F3.4 spells no
        // refusal for this, so it shares ⊕ Zoom's `fx_zoom::NO_LINE`.
        None => fx_zoom::NO_LINE.to_string(),
    }
}

pub fn text_drag_ended(
    window: &adw::ApplicationWindow,
    from: (f64, f64),
    to: (f64, f64),
) -> String {
    let (from, to, picture) = crate::ui::cut_preview_frame::drag_on_picture(window, from, to);
    text_drag_ended_with_source(window, from, to, picture)
}

fn record_box(record: &cut::Fx) -> fx_text::Box_ {
    let (cx, cy) = record.centre();
    fx_text::Box_ {
        cx,
        cy,
        wf: record.wf.unwrap_or(fx_text::LOWER_THIRD.wf),
        hf: record.hf.unwrap_or(fx_text::LOWER_THIRD.hf),
    }
}

/// F3.4 S5 / F3.8 S3: with the caption form open on that record the new box lands through [`land_text_form`];
/// with none, the gesture is a step of its own. A box that moved nowhere writes nothing.
pub(crate) fn write_text_record(window: &adw::ApplicationWindow, index: usize, record: &cut::Fx) {
    let mut edited = crate::ui::window_preview::newest_review_cut();
    let Some(was) = edited.fx.get(index).cloned() else {
        return;
    };
    if was == *record {
        return;
    }
    let aimed = cut_form_live::target()
        .filter(|target| target.kind == "text")
        .and_then(|target| target.record)
        .is_some_and(|aimed| aimed == was);
    if let Some(mut form) = text_form_open().filter(|_| aimed && text_form_owner(window)) {
        form.on = record_box(record);
        set_text_form(Some(form));
        let _ = land_text_form(window);
        return;
    }
    edited.fx[index] = record.clone();
    record_edit(window, &edited);
    refresh_effects_lane(window);
}

pub fn press_aspect(window: &adw::ApplicationWindow, choice: &str) -> String {
    let mut cut_ = crate::ui::window_preview::newest_review_cut();
    let status = fx_aspect::apply(&mut cut_, choice);
    record_edit(window, &cut_);
    refresh_effects_lane(window);
    // The aspect row repaints from the live cut, so ↶ never leaves a stale 9:16 showing.
    refresh_selection_readout(window);
    log_line(&status);
    status
}

pub(crate) fn refresh_aspect_readout(window: &adw::ApplicationWindow) {
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let name = cut_screen::readout_widget("Aspect ratio");
    if let Some(label) = find_widget_by_name(window.upcast_ref(), &name) {
        if let Ok(label) = label.downcast::<gtk::Label>() {
            label.set_text(&cut_screen::aspect_shown(&cut_.aspect));
        }
    }
}
