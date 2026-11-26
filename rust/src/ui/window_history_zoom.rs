//! §05-cut#1-screen: the history buttons and the zoom pair, from a press to the rule and back to the screen.

use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::cut_screen;
use crate::fx_aspect;
use crate::fx_zoom;
use crate::ui::cut_folds::page_recordings;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::cut_svg::{svg_armed, svg_drag_ended};
use crate::ui::cut_text_hand::{press_aspect, text_armed, text_drag_ended};
use crate::ui::cut_zoom_hand::{
    preview_panel, set_camera_layer_down, set_zoom_armed, set_zoom_form, zoom_armed,
    zoom_drag_ended, zoom_entry, zoom_form_box, zoom_form_open,
};
use crate::ui::window as ui;
use crate::ui::window_bench::refresh_cut_readouts;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

pub(crate) fn cut_history(
    _window: &adw::ApplicationWindow,
) -> Rc<std::cell::RefCell<cut::History>> {
    let held = WINDOW_PAGE.with(
        |WindowPage {
             cut_histories: slot,
             ..
         }| slot.borrow().last().cloned(),
    );
    if let Some(held) = held {
        return held;
    }
    let fresh = Rc::new(std::cell::RefCell::new(cut::History::open(
        &ui::newest_review_cut(),
    )));
    WINDOW_PAGE.with(
        |WindowPage {
             cut_histories: slot,
             ..
         }| slot.borrow_mut().push(fresh.clone()),
    );
    fresh
}

pub fn reopen_history_on(cut_: &cut::Cut) {
    WINDOW_PAGE.with(
        |WindowPage {
             cut_histories: slot,
             ..
         }| {
            let fresh = Rc::new(std::cell::RefCell::new(cut::History::open(cut_)));
            let mut slot = slot.borrow_mut();
            if let Some(latest) = slot.last_mut() {
                *latest = fresh;
            } else {
                slot.push(fresh);
            }
        },
    );
}

pub fn press_undo(window: &adw::ApplicationWindow) -> String {
    // F3.8 S5: a pending typed answer lands first, joining the form's step, so ↶ takes the whole edit back.
    crate::ui::cut_form_live::flush(window);
    let history = cut_history(window);
    let back = history.borrow_mut().undo();
    match back {
        Some(snapshot) => {
            let mut cut_ = ui::newest_review_cut();
            snapshot.restore(&mut cut_);
            land_history(window, &cut_);
            let said = cut::undone(cut_.segs.len());
            ui::log_line(&said);
            said
        }
        None => {
            let said = cut::NOTHING_TO_UNDO.to_string();
            ui::log_line(&said);
            said
        }
    }
}

pub fn press_redo(window: &adw::ApplicationWindow) -> String {
    // F3.8 S5: a pending typed answer is forgotten; landing it would throw away the step this redoes.
    crate::ui::cut_form_live::drop_pending(window);
    let history = cut_history(window);
    let forward = history.borrow_mut().redo();
    match forward {
        Some(snapshot) => {
            let mut cut_ = ui::newest_review_cut();
            snapshot.restore(&mut cut_);
            land_history(window, &cut_);
            let said = cut::undone(cut_.segs.len());
            ui::log_line(&said);
            said
        }
        None => {
            let said = "nothing to redo \u{2014} a new edit threw that branch away".to_string();
            ui::log_line(&said);
            said
        }
    }
}

pub fn press_revert(window: &adw::ApplicationWindow) -> String {
    // F3.8 S5: nothing typed lands after the cut went back to its base.
    crate::ui::cut_form_live::drop_pending(window);
    let history = cut_history(window);
    let already_base = history
        .borrow()
        .base_is_the_screen(&ui::newest_review_cut());
    if already_base {
        let said = cut::NOTHING_TO_REVERT.to_string();
        ui::log_line(&said);
        return said;
    }
    let had = ui::newest_review_cut();
    let snapshot = history.borrow_mut().revert();
    let mut cut_ = had.clone();
    snapshot.restore(&mut cut_);
    land_history(window, &cut_);
    let said = cut::reverted(snapshot.segs.len(), had.segs.len());
    ui::log_line(&said);
    said
}

pub fn press_clear_cut(window: &adw::ApplicationWindow) -> String {
    // F3.8 S5: nothing typed lands into the cleared cut (an answer whose record is gone would place it anew).
    crate::ui::cut_form_live::drop_pending(window);
    let had = ui::newest_review_cut();
    if had.segs.is_empty() && had.fx.is_empty() {
        let said = cut::NOTHING_TO_CLEAR.to_string();
        ui::log_line(&said);
        return said;
    }
    let cleared = crate::cut::cleared(&had);
    let history = cut_history(window);
    history.borrow_mut().push(&cleared);
    land_history(window, &cleared);
    let said = cut::cleared_message(had.segs.len(), had.fx.len());
    ui::log_line(&said);
    said
}

fn land_history(window: &adw::ApplicationWindow, cut_: &cut::Cut) {
    let cut_ = &folds_synced(cut_);
    publish_cut(cut_);
    ui::save_insert_cut(cut_);
    ui::set_held_clip(None);
    ui::set_held_edge(None);
    ui::set_held_effect(None);
    ui::refresh_effects_lane(window);
    refresh_cut_readouts(window);
    crate::ui::cut_folds::refresh_fold_badges(window);
    crate::ui::cut_cameras::refresh_camera_rows(window);
    refresh_history_buttons(window);
}

pub(crate) fn publish_cut(cut_: &cut::Cut) {
    WINDOW_PAGE.with(
        |WindowPage {
             review_cuts: slots, ..
         }| {
            if let Some(slot) = slots.borrow().last() {
                *slot.borrow_mut() = cut_.clone();
            }
        },
    );
    // F2.10 S5: a clip from elsewhere follows this cut, so ↶ takes a drag of its grip back.
    crate::ui::cut_clip_place::follow(cut_);
    crate::ui::cut_cut_play::repaint_soon();
}

/// §05 F2.11: a fold hides only what the cut dropped; every door a cut takes onto the page passes through here.
pub(crate) fn folds_synced(cut_: &cut::Cut) -> cut::Cut {
    let mut synced = cut_.clone();
    crate::ui::cut_folds::sync_page_folds(&mut synced);
    synced
}

pub fn record_edit(window: &adw::ApplicationWindow, cut_: &cut::Cut) {
    let cut_ = &folds_synced(cut_);
    let before = ui::newest_review_cut();
    publish_cut(cut_);
    // The one door every edit takes, so no edit reaches the screen and misses the file; mid-drag the writer waits.
    ui::save_insert_cut(cut_);
    // Whether this was an edit is the history's question: a drag released where it was takes no step.
    cut_history(window).borrow_mut().note_change(cut_);
    refresh_history_buttons(window);
    // The form column is built once for an empty cut; without this its readings lag the timeline.
    refresh_cut_readouts(window);
    crate::ui::cut_form_live::follow(window, &before, cut_);
}

pub(crate) fn amend_edit(window: &adw::ApplicationWindow, cut_: &cut::Cut) {
    let cut_ = &folds_synced(cut_);
    let before = ui::newest_review_cut();
    crate::ui::window::seed_review_cut(cut_);
    ui::save_insert_cut(cut_);
    cut_history(window).borrow_mut().amend(cut_);
    refresh_history_buttons(window);
    refresh_cut_readouts(window);
    crate::ui::cut_form_live::follow(window, &before, cut_);
}

pub fn press_zoom(window: &adw::ApplicationWindow, inward: bool) -> String {
    let view = crate::ui::cut_view::wheel_gestures_view(window);
    let runs = crate::timeline::filmed_runs(&page_recordings());
    let filmed = crate::ui::cut_view::filmed_seconds();
    let before = crate::ui::cut_view::pps();
    let line = ui::line_position().t;
    let gutter = crate::ui::cut_view::gutter_px();
    let line_x = crate::ui::cut_tracks::band_x(&crate::ui::cut_view::band_scene_for(), line)
        - crate::ui::cut_view::origin();
    let (next, _) = crate::ui::cut_view::zoom_step(
        inward,
        &runs,
        crate::ui::cut_view::total_px(filmed, before),
        view,
    );
    let on_screen = line_x >= gutter && line_x <= gutter + view;
    let wanted_x = if on_screen {
        line_x
    } else {
        gutter + view / 2.0
    };
    let after = crate::ui::cut_tracks::band_x(&crate::ui::cut_view::band_scene_for(), line);
    crate::ui::cut_view::set_origin(
        after - wanted_x,
        crate::ui::cut_view::total_px(filmed, next),
        view,
    );
    crate::ui::cut_view::repaint_page(window);
    let said = if (next - before).abs() > 1e-9 {
        format!("zoom {:.1} px a second", next)
    } else if inward {
        format!("zoom {:.1} px a second -- as close as it goes", next)
    } else {
        format!(
            "zoom {:.1} px a second -- the whole session is on screen",
            next
        )
    };
    ui::log_line(&said);
    said
}

pub(crate) fn wire_wheel_gestures(window: &adw::ApplicationWindow) {
    crate::ui::cut_view::attach_wheel(
        window,
        &[
            ("group-transport", cut_screen::WheelOver::Transport),
            ("preview-panel", cut_screen::WheelOver::Preview),
            // `attach_wheel` skips a widget that already carries a controller, so listing both cannot double-attach.
            ("track-band", cut_screen::WheelOver::Tracks),
            ("track-strip", cut_screen::WheelOver::Tracks),
        ],
        |win, frames| {
            let _ = ui::step_frames_of(win, frames);
        },
    );
}
pub(crate) fn wire_history_and_zoom(window: &adw::ApplicationWindow) {
    for (name, seam) in [
        (
            "undo-button",
            press_undo as fn(&adw::ApplicationWindow) -> String,
        ),
        ("redo-button", press_redo),
        ("revert-button", press_revert),
        ("clear-cut-button", press_clear_cut),
    ] {
        if let Some(button) = ui::line_step_button(window, name) {
            let win = window.clone();
            button.connect_clicked(move |_| {
                let status = seam(&win);
                if let Some(status_line) = ui::find_status(win.upcast_ref()) {
                    status_line.set_text(&status);
                }
                refresh_history_buttons(&win);
            });
        }
    }
    for (name, inward) in [("zoom-out-button", false), ("zoom-in-button", true)] {
        if let Some(button) = ui::line_step_button(window, name) {
            let win = window.clone();
            button.connect_clicked(move |_| {
                let status = press_zoom(&win, inward);
                if let Some(status_line) = ui::find_status(win.upcast_ref()) {
                    status_line.set_text(&status);
                }
            });
        }
    }
}

pub fn press_wave(window: &adw::ApplicationWindow, px: f64) -> f64 {
    let held = crate::ui::cut_tracks::row_wave_px();
    crate::ui::cut_tracks::set_row_wave_px(px);
    let now = crate::ui::cut_tracks::row_wave_px();
    if now != held {
        crate::ui::cut_view::repaint_page(window);
        crate::ui::cut_cameras::refresh_camera_rows(window);
    }
    let shown = now.round();
    let said = if px > now {
        format!("sound strip at its largest, {shown} px")
    } else if px < now {
        format!("sound strip at its smallest, {shown} px")
    } else {
        format!("sound strip {shown} px")
    };
    if let Some(status_line) = ui::find_status(window.upcast_ref()) {
        status_line.set_text(&said);
    }
    now
}

pub fn press_thumb(window: &adw::ApplicationWindow, px: u32) -> u32 {
    let held = crate::ui::cut_tracks::thumb_px();
    crate::ui::cut_tracks::set_thumb_px(px);
    let now = crate::ui::cut_tracks::thumb_px();
    if now != held {
        crate::ui::cut_view::repaint_page(window);
        crate::ui::cut_cameras::refresh_camera_rows(window);
    }
    // Shorter rows hand their height to the picture: the handle goes as far down as the new minimum lets it.
    if now < held {
        if let Some(split) = crate::ui::find_source_widget(window, "cut-page-split")
            .and_then(|found| found.downcast::<gtk::Paned>().ok())
        {
            split.set_position(split.height());
        }
    }
    let said = if now == cut_screen::THUMB_MAX && px >= now {
        format!("thumbnails at their largest, {now} px")
    } else if now == cut_screen::THUMB_MIN && px <= now {
        format!("thumbnails at their smallest, {now} px")
    } else {
        format!("thumbnails {now} px")
    };
    if let Some(status_line) = ui::find_status(window.upcast_ref()) {
        status_line.set_text(&said);
    }
    now
}

/// Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y: the cut's history, on the Cut page only.
pub fn history_key(
    window: &adw::ApplicationWindow,
    key: gtk::gdk::Key,
    mods: gtk::gdk::ModifierType,
) -> glib::Propagation {
    let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
    let shift = mods.contains(gtk::gdk::ModifierType::SHIFT_MASK);
    if !ctrl || !crate::ui::window_doors::cut_page_shown(window) {
        return glib::Propagation::Proceed;
    }
    let status = match key {
        // Z alone undoes; Shift+Z and Y both redo (§1 spells both).
        gtk::gdk::Key::z | gtk::gdk::Key::Z if !shift => press_undo(window),
        gtk::gdk::Key::z | gtk::gdk::Key::Z if shift => press_redo(window),
        gtk::gdk::Key::y | gtk::gdk::Key::Y => press_redo(window),
        _ => return glib::Propagation::Proceed,
    };
    if let Some(status_line) = ui::find_status(window.upcast_ref()) {
        status_line.set_text(&status);
    }
    refresh_history_buttons(window);
    glib::Propagation::Stop
}

pub(crate) fn wire_history_keys(window: &adw::ApplicationWindow) {
    let controller = gtk::EventControllerKey::new();
    let win = window.clone();
    controller.connect_key_pressed(move |_ctrl, key, _code, mods| history_key(&win, key, mods));
    window.add_controller(controller.clone());
    WINDOW_PAGE.with(
        |WindowPage {
             history_keys: cell, ..
         }| *cell.borrow_mut() = Some(controller),
    );
}

pub fn history_key_controller() -> Option<gtk::EventControllerKey> {
    WINDOW_PAGE.with(
        |WindowPage {
             history_keys: cell, ..
         }| cell.borrow().clone(),
    )
}

pub fn zoom_gesture() -> Option<gtk::GestureDrag> {
    WINDOW_PAGE.with(
        |WindowPage {
             zoom_gestures: cell,
             ..
         }| cell.borrow().clone(),
    )
}

pub(crate) fn wire_zoom_drag(window: &adw::ApplicationWindow) {
    let Some(panel) = preview_panel(window).and_then(|w| w.downcast::<gtk::Widget>().ok()) else {
        return;
    };
    let gesture = gtk::GestureDrag::new();
    gesture.set_button(1);
    let _win = window.clone();
    // `drag-begin` carries the absolute press position, `drag-end` the offset from it.
    let start = std::rc::Rc::new(std::cell::Cell::new((0.0f64, 0.0f64)));
    let start_begin = start.clone();
    gesture.connect_drag_begin(move |_g, x, y| {
        start_begin.set((x, y));
    });
    let start_update = start.clone();
    let win_update = window.clone();
    gesture.connect_drag_update(move |_g, dx, dy| {
        let (sx, sy) = start_update.get();
        // §F3.4 S5: dragging a placed caption shows where it lands and its snap lines. Asked before the armed
        // dispatch; the door answers `None` for every other press.
        let at = crate::ui::cut_paste_line::paste_line();
        // Measured on the picture, as the release is (F3.8 S3); the shown box goes back into the panel's px.
        let (from, to, fit) = crate::ui::cut_preview_frame::drag_on_picture(
            &win_update,
            (sx, sy),
            (sx + dx, sy + dy),
        );
        if let Some((x, y, w, h)) =
            crate::ui::cut_preview_press::box_edit_preview(at, fit, from, to)
        {
            let ((ox, oy), _) = crate::ui::cut_preview_frame::picture_on_panel(&win_update);
            crate::ui::cut_preview_frame::note_edit(true);
            crate::ui::cut_preview_frame::note_box(Some((x + ox, y + oy, w, h)), &win_update);
            return;
        }
        crate::ui::cut_preview_frame::note_box(Some((sx, sy, dx, dy)), &win_update);
    });
    let win_end = window.clone();
    gesture.connect_drag_end(move |_g, dx, dy| {
        let (sx, sy) = start.get();
        let say = if svg_armed() {
            svg_drag_ended(&win_end, (sx, sy), (sx + dx, sy + dy))
        } else if text_armed() {
            text_drag_ended(&win_end, (sx, sy), (sx + dx, sy + dy))
        } else {
            // §F3.4 S5 ahead of F3.1's framing: a release that started on a placed box edits it. Every box is measured
            // on the picture (past the letterbox bars), the one mapping drawing, moving and sizing share.
            let at = crate::ui::cut_paste_line::paste_line();
            let (from, to, fit) = crate::ui::cut_preview_frame::drag_on_picture(
                &win_end,
                (sx, sy),
                (sx + dx, sy + dy),
            );
            match crate::ui::cut_preview_press::box_edit_on_release(&win_end, at, fit, from, to) {
                Some(said) => said,
                None => match crate::ui::cut_zoom_hand::zoom_box_edit_on_release(
                    &win_end, at, fit, from, to,
                ) {
                    Some(said) => said,
                    None => zoom_drag_ended(&win_end, (sx, sy), (sx + dx, sy + dy)),
                },
            }
        };
        if let Some(status_line) = ui::find_status(win_end.upcast_ref()) {
            status_line.set_text(&say);
        }
        crate::ui::cut_preview_frame::note_edit(false);
        crate::ui::cut_preview_frame::note_box(None, &win_end);
    });
    panel.add_controller(gesture.clone());
    WINDOW_PAGE.with(
        |WindowPage {
             zoom_gestures: cell,
             ..
         }| *cell.borrow_mut() = Some(gesture),
    );
}

pub(crate) fn wire_aspect_choice(window: &adw::ApplicationWindow) {
    let Some(widget) = ui::find_widget_by_name(window.upcast_ref(), "aspect-choice") else {
        return;
    };
    let Ok(choice) = widget.downcast::<gtk::DropDown>() else {
        return;
    };
    let win = window.clone();
    choice.connect_selected_notify(move |picker| {
        if picker.selected() == gtk::INVALID_LIST_POSITION {
            return;
        }
        let picked = fx_aspect::ASPECTS
            .get(picker.selected() as usize)
            .copied()
            .unwrap_or(fx_aspect::SOURCE);
        let say = press_aspect(&win, picked);
        if let Some(status_line) = ui::find_status(win.upcast_ref()) {
            status_line.set_text(&say);
        }
    });
}

pub(crate) fn zoom_form_owner(window: &adw::ApplicationWindow) -> bool {
    CUT_PAGE.with(
        |CutPage {
             last_zoom_window: cell,
             ..
         }| {
            cell.borrow()
                .as_ref()
                .map(|w: &adw::ApplicationWindow| w.as_ptr() == window.as_ptr())
                .unwrap_or(false)
        },
    )
}

/// F3.1 S4: one answer of the zoom form, landed in place or as the new zoom; a refusal writes nothing.
pub fn land_zoom_form(window: &adw::ApplicationWindow) -> String {
    if !zoom_form_owner(window) {
        return "no zoom form on this page \u{2014} drag a box first".to_string();
    }
    let Some(stored) = zoom_form_open() else {
        return "no zoom form open \u{2014} drag a box first".to_string();
    };
    // An entry that does not parse keeps what the form held, so a half-typed number cannot place a 0-second move.
    let read = |name: &str, keep: f64| -> f64 {
        zoom_entry(name)
            .map(|entry| entry.text().trim().to_string())
            .and_then(|text| text.parse::<f64>().ok())
            .unwrap_or(keep)
    };
    let stay = zoom_check("zoom-end-stay-on-it").map_or(stored.stay, |check| check.is_active());
    let form = fx_zoom::Form {
        at: stored.at,
        dur: read("zoom-field-length", stored.dur),
        stay,
        trans: read("zoom-field-fade-in", stored.trans),
        tout: read("zoom-field-fade-out", stored.tout),
        curve: stored.curve.clone(),
        cx: stored.cx,
        cy: stored.cy,
        hf: stored.hf,
        row: stored.row,
    };
    set_zoom_form(Some(form.clone()));
    let mut effect = match fx_zoom::apply(&form) {
        Ok(effect) => effect,
        Err(reason) => {
            crate::ui::cut_form_live::refuse(window, "zoom", &reason);
            return reason;
        }
    };
    let cut_ = ui::newest_review_cut();
    let mut said = fx_zoom::placed_status(effect.t, effect.stay);
    // §9: a zoom does not cross into another camera's clip; trimmed inside this edit, so one ↶ takes it all back.
    if let Some((trimmed, _switched)) =
        crate::effect_overlap::trim_at_lens_switch(&effect, &cut_.segs)
    {
        effect.dur = trimmed;
        said = crate::effect_overlap::lens_switch(effect.t, effect.cam);
    }
    crate::ui::cut_form_live::land(window, "zoom", effect, &said);
    said
}

pub fn close_zoom_form(window: &adw::ApplicationWindow) {
    crate::ui::cut_form_live::end("zoom");
    set_zoom_form(None);
    if let Some(holder) = zoom_form_box(window) {
        holder.set_visible(false);
    }
    crate::ui::cut_form_frame::set_pinned(
        window,
        crate::ui::cut_form_frame::open_form_title().as_deref(),
    );
}

pub(crate) fn zoom_check(name: &str) -> Option<gtk::CheckButton> {
    CUT_PAGE.with(
        |CutPage {
             last_zoom_window: cell,
             ..
         }| {
            cell.borrow()
                .as_ref()
                .and_then(|w| ui::find_widget_by_name(w.upcast_ref(), name))
                .and_then(|w| w.downcast::<gtk::CheckButton>().ok())
        },
    )
}

pub fn press_zoom_esc(window: &adw::ApplicationWindow) -> Option<String> {
    if !zoom_armed() {
        // No arm up: Esc closes an open zoom form this window drew, as ✕ does; the record stays as last written.
        if zoom_form_open().is_some() && zoom_form_owner(window) {
            let said = crate::ui::cut_form_live::closed_words("zoom");
            close_zoom_form(window);
            return Some(said);
        }
        return None;
    }
    set_zoom_armed(false);
    set_camera_layer_down(window, false);
    Some("zoom released \u{2014} no box was drawn".to_string())
}

pub(crate) fn wire_zoom_esc(window: &adw::ApplicationWindow) {
    crate::ui::cut_form_buttons::wire_esc(window, press_zoom_esc);
}

pub(crate) fn refresh_history_buttons(window: &adw::ApplicationWindow) {
    let history = cut_history(window);
    let held = history.borrow();
    let undo_left = usize::from(held.can_undo());
    let redo_left = usize::from(held.can_redo());
    let ever_edited = held.depth() > 1 || !held.base_is_the_screen(&ui::newest_review_cut());
    let mut live = cut_screen::history_buttons_enabled(undo_left, redo_left, ever_edited);
    // F2.13: Revert is greyed whenever the screen is the base, including right after a Revert.
    live[2] = !held.base_is_the_screen(&ui::newest_review_cut());
    for (tool, is_live) in cut_screen::HISTORY_BUTTONS.iter().zip(live) {
        if let Some(button) = ui::line_step_button(window, tool.name) {
            button.set_sensitive(is_live);
        }
    }
}
