//! F3.13 ⇆ Audio shift by hand — the page half: the press, the form, the live answers. The rules live in
//! [`crate::fx_audio_shift`]; this holds only the state a press leaves and the widgets that show it.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::fx_audio_shift::{self as shift, Form};
use crate::ui::cut_form_drawer::Drawer;
use crate::ui::widgets;

const DRAWER: Drawer<Form> = Drawer::new("audioshift", |page| &page.audio_shift_form);

pub fn audio_shift_form_open() -> Option<Form> {
    DRAWER.open()
}

fn update(change: impl FnOnce(&mut Form)) {
    if let Some(mut form) = DRAWER.open() {
        change(&mut form);
        DRAWER.set(Some(form));
    }
}

/// One answer picked from a row of joined toggles: `(widget name, words, tooltip, down)` each, `picked` run
/// with the toggle that went down and its place in the row. Nothing runs while no form is open.
fn joined_toggles(
    window: &adw::ApplicationWindow,
    toggles: Vec<(String, String, String, bool)>,
    ellipsize: Option<gtk::pango::EllipsizeMode>,
    picked: impl Fn(usize, &gtk::ToggleButton) + Clone + 'static,
) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("linked");
    let mut first: Option<gtk::ToggleButton> = None;
    for (at, (name, words, tip, down)) in toggles.into_iter().enumerate() {
        let button = gtk::ToggleButton::with_label(&words);
        button.set_widget_name(&name);
        button.set_tooltip_text(Some(&tip));
        if let (Some(mode), Some(label)) = (ellipsize, button.child().and_downcast::<gtk::Label>())
        {
            label.set_ellipsize(mode);
        }
        if let Some(group) = &first {
            button.set_group(Some(group));
        } else {
            first = Some(button.clone());
        }
        button.set_active(down);
        let win = window.clone();
        let picked = picked.clone();
        button.connect_toggled(move |button| {
            if button.is_active() && audio_shift_form_open().is_some() {
                picked(at, button);
                let _ = land_audio_shift_form(&win);
            }
        });
        row.append(&button);
    }
    row
}

/// F3.13 S1: the camera is the held scene's, else the one under the marked stretch's start, else under the line;
/// with none the press is refused. Nothing is recorded until the stepper's first step.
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
    // A stretch marked on a camera's own picture row names that camera, whichever the cut shows there.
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

/// The refusal path uses it too, so no stale form sits beside a refusal.
pub(crate) fn close_audio_shift_form(window: &adw::ApplicationWindow) {
    DRAWER.close(window);
}

/// F3.13 S3: "Audio shift, camera N"; every answer lands at once (Start after its pause).
pub(crate) fn show_audio_shift_form(window: &adw::ApplicationWindow, fx: &cut::Fx) {
    let Some(holder) = DRAWER.emptied(window) else {
        return;
    };
    let form = Form::of(fx);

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

    // The camera by the file it shows, as the row's name plate names it; with two or more, a choice of them.
    key("Camera", 0);
    let rows = camera_rows();
    let camera: gtk::Widget = if rows.len() < 2 {
        let label = gtk::Label::new(Some(&camera_file(form.cam)));
        label.set_xalign(0.0);
        label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        label.upcast()
    } else {
        let toggles = rows
            .iter()
            .map(|(row, name)| {
                (
                    format!("audioshift-camera-{row}"),
                    name.clone(),
                    format!("shift {name}: its badge stands on its own row of the band"),
                    *row == form.cam,
                )
            })
            .collect();
        let choice = joined_toggles(
            window,
            toggles,
            Some(gtk::pango::EllipsizeMode::Middle),
            move |at, button| {
                let row = rows[at].0;
                update(|form| form.cam = row);
                if let Some(holder) = button.parent() {
                    holder.set_tooltip_text(Some(&shift::form_title(row)));
                }
            },
        );
        choice.set_halign(gtk::Align::Start);
        choice.upcast()
    };
    camera.set_widget_name("audioshift-camera");
    camera.set_tooltip_text(Some(&shift::form_title(form.cam)));
    grid.attach(&camera, 1, 0, 1, 1);

    key("Applies to", 1);
    let reach = joined_toggles(
        window,
        shift::REACHES
            .iter()
            .map(|(spelled, words)| {
                (
                    format!("audioshift-reach-{}", reach_id(spelled)),
                    words.to_string(),
                    shift::reach_help(spelled, form.cam),
                    shift::reach_of(&form.reach) == *spelled,
                )
            })
            .collect(),
        Some(gtk::pango::EllipsizeMode::End),
        |at, _| update(|form| form.reach = shift::REACHES[at].0.to_string()),
    );
    reach.set_widget_name("audioshift-reach");
    // Not homogeneous: each toggle as wide as its words, so the longest one is not cut short.
    reach.set_hexpand(true);
    for toggle in widgets::children(&reach) {
        toggle.set_hexpand(true);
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

    // F3.13 S3: the picture moves by default, so the sound stays in step with the other cameras at every cut.
    key("Moves", 4);
    let moves = joined_toggles(
        window,
        shift::MOVES
            .iter()
            .map(|(spelled, words)| {
                (
                    format!("audioshift-moves-{}", shift::moves_id(spelled)),
                    words.to_string(),
                    shift::moves_help(spelled).to_string(),
                    shift::moves_of(&form.moves) == *spelled,
                )
            })
            .collect(),
        None,
        |at, _| update(|form| form.moves = shift::MOVES[at].0.to_string()),
    );
    moves.set_widget_name("audioshift-moves");
    moves.set_halign(gtk::Align::Start);
    grid.attach(&moves, 1, 4, 1, 1);

    holder.append(&grid);
    holder.append(&DRAWER.note());
    DRAWER.shown(window, &holder, form, land_audio_shift_form);
}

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

fn camera_rows() -> Vec<(i32, String)> {
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let recordings = super::cut_cameras::session_recordings(&cut_);
    let count = crate::timeline::row_count(&recordings, &cut_);
    (0..count as i32)
        .map(|row| (row, camera_file(row)))
        .collect()
}

/// Read through [`shift::reach_of`], so an older `""` is `scene`.
pub fn reach_id(spelled: &str) -> &'static str {
    shift::reach_of(spelled)
}

fn typed_start(window: &adw::ApplicationWindow, keep: f64) -> f64 {
    widgets::find::<gtk::Entry>(window, "audioshift-field-start")
        .and_then(|entry| crate::narrate_edit::parse_clock(entry.text().as_str()))
        .unwrap_or(keep)
}

fn typed_shift(window: &adw::ApplicationWindow, keep: i64) -> i64 {
    widgets::find::<gtk::Entry>(window, "audioshift-shift-entry")
        .and_then(|entry| crate::ms_stepper::parse_ms(entry.text().as_str()))
        .map(|ms| crate::ms_stepper::clamp(ms, -shift::MAX_MS, shift::MAX_MS))
        .unwrap_or(keep)
}

/// F3.13 S4: lands in place on the shift the form was opened on, or as the new one the first valid answer creates.
/// A refusal (a shift of nought, no scene of the camera at the start) writes nothing and shows in the form.
pub fn land_audio_shift_form(window: &adw::ApplicationWindow) -> String {
    // Only a form on screen has an owner here, so one sentence covers both ways of there being none.
    let Some(stored) = DRAWER.open().filter(|_| DRAWER.owned_by(window)) else {
        return "no audio shift form on this page \u{2014} press \u{21c6} Audio shift first"
            .to_string();
    };
    let form = Form {
        t: typed_start(window, stored.t),
        delay_ms: typed_shift(window, stored.delay_ms),
        ..stored
    };
    DRAWER.set(Some(form.clone()));
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let applied = shift::apply(&form, &cut_.segs);
    let placed = applied.is_ok();
    let said = DRAWER.answer(window, applied, shift::placed_status);
    // Offsets are re-read from the cut now, playing or paused; a picture shift cues it at its new second.
    if placed && crate::ui::cut_picture::video_shown() {
        let at = crate::ui::cut_record_play::playing_second()
            .unwrap_or_else(|| crate::ui::line_position().t);
        crate::ui::cut_record_play::follow_in_video(window, at);
    }
    said
}

/// Claims no other key; the shift stays as last written.
pub fn press_audio_shift_esc(window: &adw::ApplicationWindow) -> Option<String> {
    DRAWER.esc(window)
}

pub(crate) fn wire_audio_shift_esc(window: &adw::ApplicationWindow) {
    crate::ui::cut_form_buttons::wire_esc(window, press_audio_shift_esc);
}
