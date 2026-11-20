//! F3.13 ⇆ Audio shift by hand — the page half of the flow: the press, the form, the live answers.
//!
//! The rules live in [`crate::fx_audio_shift`] (which scene a press takes its camera from, which scenes a shift
//! reaches, which one wins, the record and its refusals); the stepper is [`crate::ui::ms_stepper`]. What is here
//! is only the state a press leaves behind and the widgets that show it.

use std::cell::RefCell;

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::fx_audio_shift::{self as shift, Form};
use crate::shell::Page;
use crate::ui::cut_form_live;
use crate::ui::window::find_widget_by_name;

thread_local! {
    /// The form waiting on the page, and the window that drew it.
    static FORM: RefCell<Option<(Form, adw::ApplicationWindow)>> = const { RefCell::new(None) };
}

fn holder_name() -> String {
    format!("audioshift-form-{}", Page::Cut.label())
}

fn holder(window: &adw::ApplicationWindow) -> Option<gtk::Box> {
    let content = window.content()?;
    find_widget_by_name(&content, &holder_name())?
        .downcast::<gtk::Box>()
        .ok()
}

/// F3.13 S2/S3: the form open on the page, as its latest answer left it.
pub fn audio_shift_form_open() -> Option<Form> {
    FORM.with(|cell| cell.borrow().as_ref().map(|(form, _)| form.clone()))
}

fn owns(window: &adw::ApplicationWindow) -> bool {
    FORM.with(|cell| {
        cell.borrow()
            .as_ref()
            .is_some_and(|(_, owner)| owner.as_ptr() == window.as_ptr())
    })
}

fn update(change: impl FnOnce(&mut Form)) {
    FORM.with(|cell| {
        if let Some((form, _)) = cell.borrow_mut().as_mut() {
            change(form);
        }
    });
}

/// F3.13 S1: what pressing ⇆ Audio shift did. The camera is the held scene's, else the one under the marked
/// stretch's start, else the one under the line; with none of them the press is refused before any form opens.
/// NOTHING is recorded on the press: until a shift is given there is nothing to place; the first step of the
/// stepper creates the record.
pub fn press_audio_shift_item(window: &adw::ApplicationWindow) -> String {
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let held = crate::ui::cut_hand::held_clip_or_edge();
    let band = super::cut_form_buttons::marked_band().map(|(start, _)| start);
    let line = super::cut_form_buttons::known_line();
    let Some(mut fx) = shift::pressed_scene(&cut_, held.as_ref(), band, line)
        .and_then(|scene| shift::initial(&cut_, scene, band.or(line)))
    else {
        close_audio_shift_form(window);
        return shift::NO_SCENE.to_string();
    };
    // A stretch marked on a camera's own row of pictures names that camera (2026-11-20), whichever camera the cut shows
    // there: the way to shift the lower camera where the upper one is shown.
    if let (Some(_), crate::cut_select::Surface::PictureRow(row)) =
        (band, crate::ui::window_selection::selection_surface())
    {
        if camera_rows().iter().any(|(at, _)| *at == row as i32) {
            fx.cam = row as i32;
        }
    }
    show_audio_shift_form(window, &fx);
    format!(
        "{} \u{2014} step the shift; it is heard as you step",
        shift::form_title(fx.cam)
    )
}

/// Hide and empty the form; the refusal path uses it too, so no stale form sits beside a refusal.
pub(crate) fn close_audio_shift_form(window: &adw::ApplicationWindow) {
    cut_form_live::end("audioshift");
    FORM.with(|cell| *cell.borrow_mut() = None);
    if let Some(holder) = holder(window) {
        holder.set_visible(false);
    }
    // The form is gone, so the pinned heading goes with it and the readings come back (as the zoom's does).
    crate::ui::cut_form_frame::set_pinned(
        window,
        crate::ui::cut_form_frame::open_form_title().as_deref(),
    );
}

/// F3.13 S3: the form "Audio shift, camera N": Camera, Applies to, Start, Shift (the stepper), Moves (the picture or
/// the sound), and the note under them; every answer lands at once (the Start field after its pause). Opened by the press and by a click on a placed shift's bar.
pub(crate) fn show_audio_shift_form(window: &adw::ApplicationWindow, fx: &cut::Fx) {
    let Some(holder) = holder(window) else {
        return;
    };
    holder.set_visible(false);
    while let Some(child) = holder.first_child() {
        holder.remove(&child);
    }
    let form = Form::of(fx);
    FORM.with(|cell| *cell.borrow_mut() = Some((form.clone(), window.clone())));

    // One grid: the keys in a narrow column on the left, the answers filling the column's width on the right, so
    // nothing runs past the pane (first build: a heading repeating the pinned one, and four buttons in one row
    // wider than the column, the last one cut off under a horizontal scrollbar).
    let grid = gtk::Grid::new();
    grid.set_widget_name("audioshift-grid");
    grid.set_row_spacing(6);
    grid.set_column_spacing(12);
    grid.set_hexpand(true);
    let key = |words: &str, row: i32| {
        let label = gtk::Label::new(Some(words));
        label.set_xalign(0.0);
        label.set_valign(gtk::Align::Center);
        label.add_css_class("dim-label");
        grid.attach(&label, 0, row, 1, 1);
    };

    // The camera by the file it shows, as the row's name plate names it; with two or more cameras, one choice of them
    // (2026-11-20: the camera was only the one of the scene under the line, so the lower camera could not be shifted
    // where the upper one is shown).
    key("Camera", 0);
    let rows = camera_rows();
    let camera: gtk::Widget = if rows.len() < 2 {
        let label = gtk::Label::new(Some(&camera_file(form.cam)));
        label.set_xalign(0.0);
        label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        label.upcast()
    } else {
        let choice = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        choice.add_css_class("linked");
        choice.set_halign(gtk::Align::Start);
        let mut first: Option<gtk::ToggleButton> = None;
        for (row, name) in rows {
            let button = gtk::ToggleButton::with_label(&name);
            button.set_widget_name(&format!("audioshift-camera-{row}"));
            button.set_tooltip_text(Some(&format!(
                "shift {name}: its badge stands on its own row of the band"
            )));
            if let Some(label) = button.child().and_downcast::<gtk::Label>() {
                label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            }
            if let Some(group) = &first {
                button.set_group(Some(group));
            } else {
                first = Some(button.clone());
            }
            button.set_active(row == form.cam);
            let win = window.clone();
            button.connect_toggled(move |button| {
                if button.is_active() && audio_shift_form_open().is_some() {
                    update(|form| form.cam = row);
                    if let Some(holder) = button.parent() {
                        holder.set_tooltip_text(Some(&shift::form_title(row)));
                    }
                    let _ = land_audio_shift_form(&win);
                }
            });
            choice.append(&button);
        }
        choice.upcast()
    };
    camera.set_widget_name("audioshift-camera");
    camera.set_tooltip_text(Some(&shift::form_title(form.cam)));
    grid.attach(&camera, 1, 0, 1, 1);

    // F3.13 S3: the reach, one choice of three, one linked row (2026-11-19: four choices laid two by two before).
    key("Applies to", 1);
    let reach = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    reach.set_widget_name("audioshift-reach");
    reach.add_css_class("linked");
    // Not homogeneous: each toggle as wide as its words, so the longest one is not cut short.
    reach.set_hexpand(true);
    let mut first: Option<gtk::ToggleButton> = None;
    for (spelled, words) in shift::REACHES {
        let button = gtk::ToggleButton::with_label(words);
        button.set_widget_name(&format!("audioshift-reach-{}", reach_id(spelled)));
        button.set_tooltip_text(Some(&shift::reach_help(spelled, form.cam)));
        button.set_hexpand(true);
        if let Some(label) = button.child().and_downcast::<gtk::Label>() {
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        }
        if let Some(group) = &first {
            button.set_group(Some(group));
        } else {
            first = Some(button.clone());
        }
        button.set_active(shift::reach_of(&form.reach) == spelled);
        let win = window.clone();
        button.connect_toggled(move |button| {
            if button.is_active() && audio_shift_form_open().is_some() {
                update(|form| form.reach = spelled.to_string());
                let _ = land_audio_shift_form(&win);
            }
        });
        reach.append(&button);
    }
    grid.attach(&reach, 1, 1, 1, 1);

    key("Start", 2);
    let start = gtk::Entry::new();
    start.set_widget_name("audioshift-field-start");
    start.set_text(&shift::clock(form.t));
    start.set_tooltip_text(Some(shift::START_HELP));
    start.set_width_chars(8);
    start.set_halign(gtk::Align::Start);
    grid.attach(&start, 1, 2, 1, 1);

    key("Shift", 3);
    let stepper = crate::ui::ms_stepper::ms_stepper(
        "audioshift-shift",
        form.delay_ms,
        -shift::MAX_MS,
        shift::MAX_MS,
        shift::SHIFT_HELP,
        {
            let win = window.clone();
            move |ms| {
                update(|form| form.delay_ms = ms);
                let _ = land_audio_shift_form(&win);
            }
        },
    );
    stepper.set_halign(gtk::Align::Start);
    grid.attach(&stepper, 1, 3, 1, 1);

    // F3.13 S3 (2026-11-20): what is moved to bring sound and picture together — the picture by default, so the sound
    // stays in step with the other cameras at every cut; the sound as the other choice (the first build's only way).
    key("Moves", 4);
    let moves = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    moves.set_widget_name("audioshift-moves");
    moves.add_css_class("linked");
    moves.set_halign(gtk::Align::Start);
    let mut first: Option<gtk::ToggleButton> = None;
    for (spelled, words) in shift::MOVES {
        let button = gtk::ToggleButton::with_label(words);
        button.set_widget_name(&format!("audioshift-moves-{}", shift::moves_id(spelled)));
        button.set_tooltip_text(Some(shift::moves_help(spelled)));
        if let Some(group) = &first {
            button.set_group(Some(group));
        } else {
            first = Some(button.clone());
        }
        button.set_active(shift::moves_of(&form.moves) == spelled);
        let win = window.clone();
        button.connect_toggled(move |button| {
            if button.is_active() && audio_shift_form_open().is_some() {
                update(|form| form.moves = spelled.to_string());
                let _ = land_audio_shift_form(&win);
            }
        });
        moves.append(&button);
    }
    grid.attach(&moves, 1, 4, 1, 1);

    // No Apply and no Cancel (F3.8 S5): every answer lands as it is given, and ↶ Undo is the way back.
    let footer = super::cut_form_buttons::form_note("audioshift");

    holder.append(&grid);
    holder.append(&footer);
    holder.set_visible(true);
    cut_form_live::begin(window, "audioshift");
    // The Start entry lands on a pause like every other form's field.
    super::cut_form_buttons::wire_live_fields(window, "audioshift", |win| {
        let _ = land_audio_shift_form(win);
    });
}

/// The file a camera row shows, as its name plate says it; "camera N" when no recording sits on that row.
fn camera_file(cam: i32) -> String {
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let recordings = super::cut_cameras::session_recordings(&cut_);
    let rows = crate::timeline::rows_for(&recordings, &cut_);
    let name = crate::cut_cam::row_name(cam, &recordings, &rows);
    if name.starts_with("row ") {
        shift::camera_name(cam)
    } else {
        name
    }
}

/// The camera rows of the cut, each by the file it shows: what the form's Camera choice offers.
fn camera_rows() -> Vec<(i32, String)> {
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let recordings = super::cut_cameras::session_recordings(&cut_);
    let count = crate::timeline::row_count(&recordings, &cut_);
    (0..count as i32)
        .map(|row| (row, camera_file(row)))
        .collect()
}

/// A reach's widget name: the record's spelling, read through [`shift::reach_of`] (so an older `""` is `scene`).
pub fn reach_id(spelled: &str) -> &'static str {
    shift::reach_of(spelled)
}

/// The start as typed, or the form's when it does not read as a time.
fn typed_start(window: &adw::ApplicationWindow, keep: f64) -> f64 {
    find_widget_by_name(window.upcast_ref(), "audioshift-field-start")
        .and_then(|w| w.downcast::<gtk::Entry>().ok())
        .and_then(|entry| crate::narrate_edit::parse_clock(entry.text().as_str()))
        .unwrap_or(keep)
}

/// The shift as the stepper's field reads right now — a value typed but not yet past its pause counts.
fn typed_shift(window: &adw::ApplicationWindow, keep: i64) -> i64 {
    find_widget_by_name(window.upcast_ref(), "audioshift-shift-entry")
        .and_then(|w| w.downcast::<gtk::Entry>().ok())
        .and_then(|entry| crate::ms_stepper::parse_ms(entry.text().as_str()))
        .map(|ms| crate::ms_stepper::clamp(ms, -shift::MAX_MS, shift::MAX_MS))
        .unwrap_or(keep)
}

/// F3.13 S4: one answer. Reads the form back, hands it to [`shift::apply`] and lands the record through
/// [`cut_form_live::land`] — in place on the shift the form was opened on, or as the new one the first valid answer
/// creates. A refusal (a shift of nought, no scene of the camera at the start) writes nothing and shows in the form.
pub fn land_audio_shift_form(window: &adw::ApplicationWindow) -> String {
    if !owns(window) {
        return "no audio shift form on this page \u{2014} press \u{21c6} Audio shift first"
            .to_string();
    }
    let Some(stored) = audio_shift_form_open() else {
        return "no audio shift form open \u{2014} press \u{21c6} Audio shift first".to_string();
    };
    let form = Form {
        t: typed_start(window, stored.t),
        delay_ms: typed_shift(window, stored.delay_ms),
        ..stored
    };
    update(|kept| *kept = form.clone());
    let cut_ = crate::ui::window_preview::newest_review_cut();
    match shift::apply(&form, &cut_.segs) {
        Ok(effect) => {
            let said = shift::placed_status(&effect);
            cut_form_live::land(window, "audioshift", effect, &said);
            // Heard and seen at once: the player's offsets are re-read from the cut now, playing or paused, without
            // waiting for the next tick or cue (the 2026-11-19 report: a shift set to 5 s changed nothing that could
            // be heard). A shift that moves the picture cues the picture again at its new second.
            if crate::ui::cut_picture::video_shown() {
                let at = crate::ui::cut_record_play::playing_second()
                    .unwrap_or_else(|| crate::ui::line_position().t);
                crate::ui::cut_record_play::follow_in_video(window, at);
            }
            said
        }
        Err(reason) => {
            cut_form_live::refuse(window, "audioshift", &reason);
            reason
        }
    }
}

/// Esc closes an open form, and claims no other key; the shift stays as last written.
pub fn press_audio_shift_esc(window: &adw::ApplicationWindow) -> Option<String> {
    if audio_shift_form_open().is_none() || !owns(window) {
        return None;
    }
    let said = cut_form_live::closed_words("audioshift");
    close_audio_shift_form(window);
    Some(said)
}

/// Esc releases an open form, wired after `set_content` like every other control.
pub(crate) fn wire_audio_shift_esc(window: &adw::ApplicationWindow) {
    crate::ui::cut_form_buttons::wire_esc(window, press_audio_shift_esc);
}
