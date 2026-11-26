//! §05-cut#1-screen: the selection band, the held effect and its live form, and the preview's volume.

use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;

use crate::cut_hear;
use crate::cut_line;
use crate::cut_select;
use crate::cut_verbs;
use crate::fx_band;
use crate::fx_record;
use crate::fx_zoom;
use crate::narration::Narration;
use crate::preview;
use crate::ui::cut_cameras::refresh_camera_rows;
use crate::ui::cut_form_frame;
use crate::ui::cut_label_hand::{close_label_form, label_form_open, show_label_form};
use crate::ui::cut_speed_hand::{close_speed_form, show_speed_form, speed_form_open};
use crate::ui::cut_svg::{
    close_svg_form, press_svg_esc, release_svg_arm_only, show_svg_form, svg_armed, svg_form_open,
};
use crate::ui::cut_text_hand::{
    close_text_form, press_text_esc, refresh_aspect_readout, release_text_arm_only, show_text_form,
    text_armed, text_form_open,
};
use crate::ui::cut_volume_hand::{close_volume_form, show_volume_form, volume_form_open};
use crate::ui::window as ui;
use crate::ui::window::refresh_effects_lane;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

pub(crate) fn held_narration() -> Option<Rc<std::cell::RefCell<Narration>>> {
    WINDOW_PAGE.with(
        |WindowPage {
             held_narration: held,
             ..
         }| held.borrow().last().cloned(),
    )
}
/// F2.6 S1: a left-drag selected what it was drawn on ([`cut_select::draw`]; the effects lane leaves no band).
pub fn draw_selection(
    window: &adw::ApplicationWindow,
    surface: cut_select::Surface,
    recording: Option<&str>,
    from: f64,
    to: f64,
) -> Option<cut_select::Selection> {
    let band = cut_select::draw(surface, recording, from, to);
    WINDOW_PAGE.with(
        |WindowPage {
             selected: slots, ..
         }| {
            if let Some(slot) = slots.borrow().last() {
                *slot.borrow_mut() = band.clone();
            }
        },
    );
    WINDOW_PAGE.with(
        |WindowPage {
             select_surfaces: slots,
             ..
         }| {
            if let Some(slot) = slots.borrow().last() {
                *slot.borrow_mut() = Some(surface);
            }
        },
    );
    refresh_selection_readout(window);
    band
}

pub fn selection() -> Option<cut_select::Selection> {
    WINDOW_PAGE.with(
        |WindowPage {
             selected: slots, ..
         }| slots.borrow().last().and_then(|s| s.borrow().clone()),
    )
}

pub fn selection_surface() -> cut_select::Surface {
    WINDOW_PAGE
        .with(
            |WindowPage {
                 select_surfaces: slots,
                 ..
             }| slots.borrow().last().and_then(|s| *s.borrow()),
        )
        .unwrap_or(cut_select::Surface::Ruler)
}

/// F2.6 S2: the ✕; returns whether anything was cleared (which also greys the button).
pub fn clear_selection(window: &adw::ApplicationWindow) -> bool {
    let had = selection().is_some();
    WINDOW_PAGE.with(
        |WindowPage {
             selected: slots, ..
         }| {
            if let Some(slot) = slots.borrow().last() {
                *slot.borrow_mut() = cut_select::clear(selection());
            }
        },
    );
    refresh_selection_readout(window);
    had
}

/// F2.6 S2: drag one part of the band to `to` (session seconds) at `pps`; `Part::Outside` moves nothing.
pub fn nudge_selection(window: &adw::ApplicationWindow, part: cut_select::Part, to: f64, pps: f64) {
    let Some(band) = selection() else {
        return;
    };
    let cut_ = selection_snap_inputs(window);
    let recordings = crate::ui::cut_cameras::session_recordings(&cut_);
    let marks = cut_select::selection_snap_marks(&cut_, &recordings, preview_playhead());
    let moved = match part {
        cut_select::Part::Start => cut_select::resize(&band, false, to, &marks, pps),
        cut_select::Part::End => cut_select::resize(&band, true, to, &marks, pps),
        cut_select::Part::Middle => cut_select::move_band(&band, to, &marks, pps),
        cut_select::Part::Outside => return,
    };
    WINDOW_PAGE.with(
        |WindowPage {
             selected: slots, ..
         }| {
            if let Some(slot) = slots.borrow().last() {
                *slot.borrow_mut() = Some(moved);
            }
        },
    );
    refresh_selection_readout(window);
}

pub fn selection_verbs(window: &adw::ApplicationWindow) -> cut_select::Verbs {
    let cut_ = selection_snap_inputs(window);
    let has_footage = !cut_.segs.is_empty();
    cut_select::verbs(selection().as_ref(), has_footage)
}

fn selection_snap_inputs(_window: &adw::ApplicationWindow) -> cut::Cut {
    WINDOW_PAGE.with(
        |WindowPage {
             review_cuts: slots, ..
         }| {
            slots
                .borrow()
                .last()
                .map(|slot| slot.borrow().clone())
                .unwrap_or_default()
        },
    )
}

/// F2.7: (add, split, remove); Split stays live with no band (one border at the red line, right half in hand).
pub fn verb_buttons_state(window: &adw::ApplicationWindow) -> (bool, bool, bool) {
    let verbs = selection_verbs(window);
    let split_live = match selection() {
        Some(_) => verbs.split,
        None => true,
    };
    (verbs.add, split_live, verbs.remove)
}

pub(crate) fn refresh_verb_buttons(window: &adw::ApplicationWindow) {
    let (add, split, remove) = verb_buttons_state(window);
    let sensitivity = [add, split, remove];
    for ((name, _, _), live) in cut_verbs::BUTTONS.iter().zip(sensitivity) {
        if let Some(button) = ui::line_step_button(window, name) {
            button.set_sensitive(live);
        }
    }
    if let Some(button) = ui::line_step_button(window, "add-button") {
        let tip = cut_verbs::add_tip_now(selection().as_ref())
            .unwrap_or_else(|| cut_verbs::BUTTONS[0].2.to_string());
        button.set_tooltip_text(Some(&tip));
    }
    crate::ui::cut_cut_play::paint(window);
    crate::ui::cut_review_play::paint(window);
}

/// F2.7 S3: the readout is the band's marks (`cut_select::marks`); also sets the ✕'s sensitivity.
pub(crate) fn refresh_selection_readout(window: &adw::ApplicationWindow) {
    let band = selection();
    let text = match cut_select::marks(band.as_ref()) {
        Some((start, end)) => {
            let runs = crate::timeline::filmed_runs(&crate::ui::cut_folds::page_recordings());
            format!(
                "{} {} \u{2013} {}",
                cut_select::READOUT_PREFIX,
                preview::clock(Some(crate::timeline::filmed_seconds(&runs, start))),
                preview::clock(Some(crate::timeline::filmed_seconds(&runs, end)))
            )
        }
        None => cut_select::READOUT_NONE.to_string(),
    };
    if let Some(label) = ui::find_widget_by_name(window.upcast_ref(), "selection-readout") {
        if let Ok(label) = label.downcast::<gtk::Label>() {
            label.set_text(&text);
        }
    }
    if let Some(button) = ui::find_widget_by_name(window.upcast_ref(), "clear-selection") {
        if let Ok(button) = button.downcast::<gtk::Button>() {
            button.set_sensitive(band.is_some());
        }
    }
    refresh_aspect_readout(window);
    refresh_verb_buttons(window);
    ui::refresh_insert_button(window);
    ui::refresh_copy_buttons(window);
    ui::refresh_history_buttons(window);
    refresh_camera_rows(window);
    // F2.6 S3: the in/out marks are painted on the band, so every change queues a repaint.
    crate::ui::cut_view::repaint_page(window);
    refresh_effects_lane(window);
}

pub fn preview_playhead() -> f64 {
    ui::live_player()
        .map(|player| player.borrow().playhead.unwrap_or(0.0))
        .unwrap_or(0.0)
}

pub fn selection_gesture() -> Option<gtk::GestureDrag> {
    WINDOW_PAGE.with(
        |WindowPage {
             select_gestures: cell,
             ..
         }| cell.borrow().clone(),
    )
}
pub fn pressed_surface() -> Option<cut_select::Surface> {
    WINDOW_PAGE.with(
        |WindowPage {
             select_surfaces: slots,
             ..
         }| slots.borrow().last().and_then(|s| *s.borrow()),
    )
}

pub(crate) fn set_pressed_surface(surface: cut_select::Surface) {
    WINDOW_PAGE.with(
        |WindowPage {
             select_surfaces: slots,
             ..
         }| {
            if let Some(slot) = slots.borrow().last() {
                *slot.borrow_mut() = Some(surface);
            }
        },
    );
}

pub(crate) fn close_any_effect_form(window: &adw::ApplicationWindow) {
    if ui::zoom_form_open().is_some() {
        ui::close_zoom_form(window);
    }
    if speed_form_open().is_some() {
        close_speed_form(window);
    }
    if text_form_open().is_some() {
        close_text_form(window);
    }
    if svg_form_open().is_some() {
        close_svg_form(window);
    }
    if volume_form_open().is_some() {
        close_volume_form(window);
    }
    if label_form_open().is_some() {
        close_label_form(window);
    }
    if crate::ui::cut_audio_shift_hand::audio_shift_form_open().is_some() {
        crate::ui::cut_audio_shift_hand::close_audio_shift_form(window);
    }
    cut_form_frame::set_pinned(window, None);
}

/// F3.8 S5: one effect form at a time; every form but `keep`'s kind closes.
pub(crate) fn close_effect_forms_but(window: &adw::ApplicationWindow, keep: &str) {
    if keep != "zoom" && ui::zoom_form_open().is_some() {
        ui::close_zoom_form(window);
    }
    if keep != "speed" && speed_form_open().is_some() {
        close_speed_form(window);
    }
    if keep != "text" && text_form_open().is_some() {
        close_text_form(window);
    }
    if keep != "svg" && svg_form_open().is_some() {
        close_svg_form(window);
    }
    if keep != "volume" && volume_form_open().is_some() {
        close_volume_form(window);
    }
    if keep != "label" && label_form_open().is_some() {
        close_label_form(window);
    }
    if keep != "audioshift" && crate::ui::cut_audio_shift_hand::audio_shift_form_open().is_some() {
        crate::ui::cut_audio_shift_hand::close_audio_shift_form(window);
    }
}

pub(crate) fn close_effect_form_of(window: &adw::ApplicationWindow, kind: cut::EffectKind) {
    use cut::EffectKind as K;
    let open = match kind {
        K::Zoom => ui::zoom_form_open().is_some(),
        K::Speed => speed_form_open().is_some(),
        K::Text => text_form_open().is_some(),
        K::Svg => svg_form_open().is_some(),
        K::Volume => volume_form_open().is_some(),
        K::Label => label_form_open().is_some(),
        K::AudioShift => crate::ui::cut_audio_shift_hand::audio_shift_form_open().is_some(),
    };
    if open {
        close_any_effect_form(window);
    }
}

pub fn any_effect_form_open() -> bool {
    ui::zoom_form_open().is_some()
        || speed_form_open().is_some()
        || text_form_open().is_some()
        || svg_form_open().is_some()
        || volume_form_open().is_some()
        || label_form_open().is_some()
        || crate::ui::cut_audio_shift_hand::audio_shift_form_open().is_some()
}

/// F3.8 S1: the one door from a band to its kind's form (`None`: no form); answers rewrite that record in place.
pub fn open_effect_form(window: &adw::ApplicationWindow, fx: &cut::Fx) -> Option<&'static str> {
    let opened = open_effect_form_of(window, fx)?;
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let index = cut_
        .fx
        .iter()
        .position(|effect| effect == fx)
        .or_else(|| crate::effect_rules::find_by_value(&cut_.fx, &fx.kind, fx.t));
    if let Some(index) = index {
        crate::ui::cut_form_live::aim_at(index, &cut_.fx[index]);
    }
    Some(opened)
}

fn open_effect_form_of(window: &adw::ApplicationWindow, fx: &cut::Fx) -> Option<&'static str> {
    let kind = fx.effect_kind()?;
    match kind {
        cut::EffectKind::Zoom => {
            let form = fx_zoom::Form {
                at: fx.t,
                dur: fx.dur,
                stay: fx.stay,
                trans: fx.trans,
                tout: fx.tout,
                curve: fx.ease.clone(),
                cx: fx.cx.unwrap_or(0.5),
                cy: fx.cy.unwrap_or(0.5),
                hf: fx.hf.unwrap_or(0.5),
                // The record's own camera: an edit in place must not move the zoom onto the row pressed last.
                row: fx.cam.max(0) as usize,
            };
            ui::show_zoom_form(window, &form);
            Some("zoom")
        }
        cut::EffectKind::Speed => {
            show_speed_form(window, fx);
            Some("speed")
        }
        cut::EffectKind::Text => {
            show_text_form(window, fx);
            Some("text")
        }
        cut::EffectKind::Svg => {
            show_svg_form(window, fx);
            Some("svg")
        }
        cut::EffectKind::Volume => {
            show_volume_form(window, fx);
            Some("volume")
        }
        cut::EffectKind::Label => {
            show_label_form(window, fx);
            Some("label")
        }
        cut::EffectKind::AudioShift => {
            crate::ui::cut_audio_shift_hand::show_audio_shift_form(window, fx);
            Some("audio shift")
        }
    }
}

pub fn press_effect_bar(
    window: &adw::ApplicationWindow,
    index: usize,
    x_px: f64,
    width_px: f64,
    travel_px: f64,
    over_kill: bool,
) -> fx_band::Press {
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let Some(fx) = cut_.fx.get(index).cloned() else {
        return fx_band::Press::Dropped;
    };
    let grab = fx_band::grab_at(x_px, width_px);
    let answer = fx_band::press_band(fx.t, width_px, travel_px, over_kill, true, grab);
    match answer {
        fx_band::Press::ClickForm => {
            open_effect_form(window, &fx);
            cut_form_frame::set_pinned(
                window,
                Some(&format!(
                    "edit {}",
                    fx_record::label_of(fx.effect_kind().unwrap_or(cut::EffectKind::Zoom))
                )),
            );
        }
        fx_band::Press::Hold { t, from_end: _ } => {
            ui::set_held_effect(Some(fx.clone()));
            ui::set_line_position(window, cut_line::LinePos { t });
            ui::refresh_insert_button(window);
            refresh_effects_lane(window);
            let said = fx_band::picked_up(fx_record::label_of(
                fx.effect_kind().unwrap_or(cut::EffectKind::Zoom),
            ));
            // A pick-up changes nothing in the cut: the status line says it, the log keeps only the move it ends in.
            if let Some(status_line) = ui::find_status(window.upcast_ref()) {
                status_line.set_text(&said);
            }
        }
        fx_band::Press::Kill => {
            let said = remove_effect_at(window, index);
            if let Some(status_line) = ui::find_status(window.upcast_ref()) {
                status_line.set_text(&said);
            }
        }
        fx_band::Press::Dropped => {
            ui::set_held_effect(None);
            refresh_effects_lane(window);
        }
    }
    answer
}

/// F3.8 S3: take one record out via `ui::record_edit`, never `ui::seed_review_cut`, so ↶ restores it.
pub fn remove_effect_at(window: &adw::ApplicationWindow, index: usize) -> String {
    crate::ui::window_insert::close_insert_form_on(window, index);
    let mut cut_ = crate::ui::window_preview::newest_review_cut();
    if index >= cut_.fx.len() {
        return fx_band::GONE.to_string();
    }
    let taken = cut_.fx.remove(index);
    ui::save_insert_cut(&cut_);
    ui::record_edit(window, &cut_);
    if crate::ui::cut_hand::held_effect()
        .is_some_and(|held| held.kind == taken.kind && held.t == taken.t)
    {
        ui::set_held_effect(None);
    }
    refresh_effects_lane(window);
    ui::refresh_insert_button(window);
    let label = fx_record::label_of(taken.effect_kind().unwrap_or(cut::EffectKind::Zoom));
    let said = fx_band::removed(label);
    ui::log_line(&said);
    said
}

/// F3.8 S3: the held record is found in the live cut by kind + start, never by a remembered index.
pub fn remove_held_effect(window: &adw::ApplicationWindow) -> String {
    let Some(held) = crate::ui::cut_hand::held_effect() else {
        return fx_band::GONE.to_string();
    };
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let Some(index) = crate::effect_rules::find_by_value(&cut_.fx, &held.kind, held.t) else {
        return fx_band::GONE.to_string();
    };
    remove_effect_at(window, index)
}

/// F3.8 S2: frame steps and ←/→ nudge a held effect unsnapped; the band moves, never stretches.
pub fn nudge_held_effect(window: &adw::ApplicationWindow, delta: f64) -> String {
    let Some(held) = crate::ui::cut_hand::held_effect() else {
        return fx_band::GONE.to_string();
    };
    let mut cut_ = crate::ui::window_preview::newest_review_cut();
    let Some(index) = crate::effect_rules::find_by_value(&cut_.fx, &held.kind, held.t) else {
        return fx_band::GONE.to_string();
    };
    let (t, dur) = fx_band::nudged(&held, delta);
    cut_.fx[index].t = t;
    cut_.fx[index].dur = dur;
    ui::save_insert_cut(&cut_);
    ui::record_edit(window, &cut_);
    ui::set_held_effect(Some(cut_.fx[index].clone()));
    ui::set_line_position(window, cut_line::LinePos { t });
    refresh_effects_lane(window);
    let said = fx_band::moved(fx_record::label_of(
        held.effect_kind().unwrap_or(cut::EffectKind::Zoom),
    ));
    if let Some(status_line) = ui::find_status(window.upcast_ref()) {
        status_line.set_text(&said);
    }
    ui::log_line(&said);
    said
}

/// F3.8 S2: drag the record in hand; `None` slides the whole band snapped to `marks`, `Some(end)` moves that end.
/// `marks` must not include the moved effect's own two ends (§A.9).
pub fn drag_held_band(
    window: &adw::ApplicationWindow,
    to: f64,
    marks: &[f64],
    pps: f64,
    session_end: f64,
    from_end: Option<bool>,
) -> String {
    let Some(held) = crate::ui::cut_hand::held_effect() else {
        return fx_band::GONE.to_string();
    };
    let mut cut_ = crate::ui::window_preview::newest_review_cut();
    let Some(index) = crate::effect_rules::find_by_value(&cut_.fx, &held.kind, held.t) else {
        return fx_band::GONE.to_string();
    };
    let (t, dur) = match from_end {
        None => fx_band::move_whole(&held, to, marks, pps, session_end),
        Some(end) => fx_band::resize_end(&held, end, to),
    };
    cut_.fx[index].t = t;
    cut_.fx[index].dur = dur;
    ui::save_insert_cut(&cut_);
    // §7 one Undo per drag: the first tick of a bar gesture spends the history entry; a direct call keeps recording.
    if !crate::ui::cut_band_press::band_drag_in_flight()
        || crate::ui::cut_band_press::take_history_step()
    {
        ui::record_edit(window, &cut_);
    } else {
        crate::ui::window_history_zoom::amend_edit(window, &cut_);
    }
    ui::set_held_effect(Some(cut_.fx[index].clone()));
    // The line rides with the band, else the refresh reads the old line against the new position and drops the hold.
    ui::set_line_position(window, cut_line::LinePos { t });
    refresh_effects_lane(window);
    let label = fx_record::label_of(held.effect_kind().unwrap_or(cut::EffectKind::Zoom));
    let said = match from_end {
        None => fx_band::moved(label),
        Some(_) => fx_band::resized(label),
    };
    if let Some(status_line) = ui::find_status(window.upcast_ref()) {
        status_line.set_text(&said);
    }
    if !crate::ui::cut_band_press::band_drag_in_flight() {
        ui::log_line(&said);
    }
    said
}

/// F3.8 S4: reopen the held record's form; a miss changes nothing, and the box comes from the live effect.
pub fn press_edit_effect(window: &adw::ApplicationWindow) -> String {
    let Some(held) = crate::ui::cut_hand::held_effect() else {
        return fx_band::GONE.to_string();
    };
    let cut_ = crate::ui::window_preview::newest_review_cut();
    let Some(index) = crate::effect_rules::find_by_value(&cut_.fx, &held.kind, held.t) else {
        ui::log_line(fx_band::GONE);
        return fx_band::GONE.to_string();
    };
    let live = &cut_.fx[index];
    let stale = (
        held.cx.unwrap_or(0.0),
        held.cy.unwrap_or(0.0),
        held.wf.unwrap_or(0.0),
        held.hf.unwrap_or(0.0),
    );
    let (cx, cy, wf, hf) = fx_band::live_box(live, Some(stale));
    let mut shown = live.clone();
    shown.cx = cx;
    shown.cy = cy;
    shown.wf = wf;
    shown.hf = hf;
    ui::set_held_effect(Some(shown.clone()));
    close_any_effect_form(window);
    open_effect_form(window, &shown);
    cut_form_frame::set_pinned(
        window,
        Some(&format!(
            "edit {}",
            fx_record::label_of(shown.effect_kind().unwrap_or(cut::EffectKind::Zoom))
        )),
    );
    let said = format!(
        "editing {} \u{2014} {}",
        fx_record::label_of(shown.effect_kind().unwrap_or(cut::EffectKind::Zoom)),
        fx_band::KEPT_AS_YOU_TYPE
    );
    if let Some(status_line) = ui::find_status(window.upcast_ref()) {
        status_line.set_text(&said);
    }
    ui::log_line(&said);
    said
}

/// F3.8 S3: Esc drops the hold and disarms; `None` when nothing is held, so the key travels on (wired first).
pub fn press_band_esc(window: &adw::ApplicationWindow) -> Option<String> {
    let _ = crate::ui::cut_hand::held_effect()?;
    if ui::zoom_armed() {
        let _ = ui::press_zoom_esc(window);
    }
    if text_armed() && press_text_esc(window).is_none() {
        release_text_arm_only();
    }
    if svg_armed() && press_svg_esc(window).is_none() {
        release_svg_arm_only();
    }
    ui::set_held_effect(None);
    refresh_effects_lane(window);
    ui::refresh_insert_button(window);
    Some(fx_band::CANCELLED.to_string())
}

pub fn live_form_answer_is_undo(_window: &adw::ApplicationWindow) -> bool {
    WINDOW_PAGE.with(
        |WindowPage {
             live_form: cell, ..
         }| cell.borrow_mut().first_answer(),
    )
}

/// F2.6 S1: a press on the effects lane puts a held effect down; it draws no band, so the selection stays.
pub fn press_fx_lane(window: &adw::ApplicationWindow) -> cut_select::FxLanePress {
    let answer = cut_select::fx_lane_press(crate::ui::cut_hand::held_effect().is_some());
    match answer {
        cut_select::FxLanePress::PutsHeldEffectDown => {
            ui::set_held_effect(None);
            ui::log_line("effect put down on the effects lane");
            refresh_effects_lane(window);
        }
        cut_select::FxLanePress::Nothing => {}
    }
    answer
}

/// The placeholder track area's rows, read by y: a 48 px ruler, one picture row with its wave strip, the fx lane.
pub(crate) fn placeholder_surface_bands() -> (cut_select::SurfaceBands, usize) {
    (
        cut_select::PLACEHOLDER_BANDS,
        crate::ui::cut_line_press::STRIP_PICTURE_ROWS,
    )
}

pub fn clear_selection_button(window: &adw::ApplicationWindow) -> Option<gtk::Button> {
    ui::find_widget_by_name(window.upcast_ref(), "clear-selection")?
        .downcast()
        .ok()
}

pub fn selection_readout(window: &adw::ApplicationWindow) -> Option<gtk::Label> {
    ui::find_widget_by_name(window.upcast_ref(), "selection-readout")?
        .downcast()
        .ok()
}

pub fn select_surface(window: &adw::ApplicationWindow) -> Option<gtk::DrawingArea> {
    ui::find_widget_by_name(window.upcast_ref(), "select-surface")?
        .downcast()
        .ok()
}

/// F2.5 S6: set the preview volume from a slider percent (0..100); returns the gain written (`0..=1`).
pub fn set_preview_volume(percent: f64) -> f64 {
    let volume =
        WINDOW_PAGE.with(
            |WindowPage {
                 preview_volumes: slots,
                 ..
             }| {
                slots.borrow().last().cloned().unwrap_or_else(|| {
                    Rc::new(std::cell::RefCell::new(cut_hear::PreviewVolume::new()))
                })
            },
        );
    volume.borrow_mut().set_percent(percent);
    let gain = volume.borrow().value();
    if let Some(player) = ui::live_player() {
        player.borrow_mut().volume = Some(gain);
    }
    gain
}

pub fn preview_volume() -> f64 {
    WINDOW_PAGE.with(
        |WindowPage {
             preview_volumes: slots,
             ..
         }| {
            slots
                .borrow()
                .last()
                .map(|v| v.borrow().value())
                .unwrap_or(cut_hear::VOLUME_DEFAULT)
        },
    )
}

pub fn apply_mix(segs: &[cut::Seg], fx: &[cut::Fx], t: f64) -> cut_hear::Mix {
    let mut mix = cut_hear::mix_at(segs, fx, t, preview_volume());
    // F2.5 S6a: a quiet recording is played louder, on top of the slider and the cut's gain, under the ceiling.
    let sources = crate::ui::window::session_handle().borrow().sources.clone();
    mix.gain = crate::preview_level::levelled(
        &sources,
        &crate::ui::window::newest_review_cut().placed,
        mix.gain,
        t,
    );
    // F2.12 S7: while a spliced card plays, the footage is held on the wall clock and muted, never the card.
    let held_by_card = crate::ui::cut_card_preview::card_hearing(
        &cut::Cut {
            segs: segs.to_vec(),
            ..Default::default()
        },
        t,
    )
    .is_some_and(|hearing| hearing.footage_held);
    if held_by_card {
        mix.footage_muted = true;
    }
    // §05-cut#8: one line per change of the footage mute, asked before the answer is overwritten.
    crate::ui::preview_sound::report_mute_change(
        crate::ui::preview_sound::heard_before(),
        crate::ui::preview_sound::heard_now(&mix),
        held_by_card,
        &|line| ui::log_line(line),
    );
    // §06-effects#2: a speed with sound at 1× needs a clock this preview lacks; it plays with the picture and says so.
    crate::ui::preview_sound::report_sound_clock_change(
        crate::ui::preview_sound::sound_clock_noticed(),
        mix.sound_needs_two_clocks,
        crate::ui::preview_sound::unpreviewable_snd_under(fx, t).unwrap_or(""),
        &|line| ui::log_line(line),
    );
    if let Some(player) = ui::live_player() {
        player.borrow_mut().footage_muted = mix.footage_muted;
    }
    mix
}
