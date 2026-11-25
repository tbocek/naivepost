//! §F2.1–§F2.3 / §F2.5 S6 / §F2.8–§F2.9: the preview player and review cut, and the ▶, ▶✂, ▶✂✂ presses.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut::{self};
use crate::cut_play;
use crate::cut_review;
use crate::preview::{self, Player, Press};
use crate::run;
use crate::ui::cut_cameras::hand_preview_back;
use crate::ui::window::{find_status, find_widget_by_name, NO_RECORDING_STATUS};
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};
use crate::ui::window_selection::preview_playhead;

pub fn play_recording_button(window: &adw::ApplicationWindow) -> Option<gtk::Button> {
    find_widget_by_name(window.upcast_ref(), "play-recording-button")?
        .downcast()
        .ok()
}

pub fn play_cut_button(window: &adw::ApplicationWindow) -> Option<gtk::Button> {
    find_widget_by_name(window.upcast_ref(), "play-cut-button")?
        .downcast()
        .ok()
}

pub fn review_cuts_button(window: &adw::ApplicationWindow) -> Option<gtk::Button> {
    find_widget_by_name(window.upcast_ref(), "review-cuts-button")?
        .downcast()
        .ok()
}

pub fn review_cut_segs() -> Vec<cut::Seg> {
    newest_review_cut().segs
}

pub fn review_cut_segs_count() -> usize {
    newest_review_cut().segs.len()
}

pub fn preview_player() -> Player {
    WINDOW_PAGE.with(
        |WindowPage {
             preview_players: slots,
             ..
         }| {
            slots
                .borrow()
                .last()
                .map(|player| *player.borrow())
                .unwrap_or_default()
        },
    )
}

pub(crate) fn live_player() -> Option<Rc<RefCell<Player>>> {
    WINDOW_PAGE.with(
        |WindowPage {
             preview_players: slots,
             ..
         }| slots.borrow().last().cloned(),
    )
}

/// Give this window its own preview slot; Narrate registers one too, as its run bar reads that transport (§5).
pub fn register_preview_player_slot() {
    WINDOW_PAGE.with(
        |WindowPage {
             preview_players: slots,
             ..
         }| {
            slots
                .borrow_mut()
                .push(Rc::new(std::cell::RefCell::new(Player::default())))
        },
    );
}

pub fn publish_preview_transport(transport: run::Transport) {
    if let Some(player) = live_player() {
        player.borrow_mut().transport = transport;
    }
}

pub fn set_playhead(window: &adw::ApplicationWindow, at: f64) {
    if let Some(player) = live_player() {
        player.borrow_mut().playhead = Some(at);
    }
    // §1's one red line is kept in two slots (the player's and the line's), so a move writes both.
    crate::ui::window_line_step::hold_line_at(at);
    show_playhead_reading(window, at);
    crate::ui::cut_view::follow_playhead(window, at);
    crate::ui::cut_picture::refresh(window);
    crate::ui::cut_preview_frame::repaint(window);
}

pub(crate) fn show_playhead_reading(window: &adw::ApplicationWindow, at: f64) {
    let name = crate::cut_screen::readout_widget("Playhead");
    if let Some(label) = crate::ui::window::find_widget_by_name(window.upcast_ref(), &name)
        .and_then(|widget| widget.downcast::<gtk::Label>().ok())
    {
        let runs = crate::timeline::filmed_runs(&crate::ui::cut_folds::page_recordings());
        let filmed = crate::timeline::filmed_seconds(&runs, at);
        label.set_text(&crate::preview::clock(Some(filmed)));
    }
}

pub fn set_preview_state(cut_only: bool, reviewing: bool, transport: run::Transport) {
    if let Some(player) = live_player() {
        let mut held = player.borrow_mut();
        held.cut_only = cut_only;
        held.reviewing = reviewing;
        held.transport = transport;
    }
}

/// F2.1's ▶; the player's `Transport` is not pushed into [`run::RunBar`], which tracks a run, not a preview.
pub fn press_play_recording(window: &adw::ApplicationWindow, runs: &[(f64, f64)]) -> Press {
    // F3.8 S5: a typed value still inside its pause lands first, so the preview plays it.
    crate::ui::cut_form_live::flush(window);
    let Some(status) = find_status(window.upcast_ref()) else {
        panic!("the window has no status line");
    };
    let Some(player) = WINDOW_PAGE.with(
        |WindowPage {
             preview_players: slots,
             ..
         }| slots.borrow().last().cloned(),
    ) else {
        panic!("the window has no preview player");
    };
    let pressed = preview::press_recording(&mut player.borrow_mut(), runs);
    // ▶ plays from the very first sample: the stretch end a ▶✂ before it silenced goes now, not on ▶'s next tick.
    if !player.borrow().cut_only {
        crate::ui::cut_record_play::silence_after(None, true);
    }
    match pressed {
        Press::SwitchedToRecording { .. } => status.set_text(preview::RECORDING_STATUS),
        Press::Playing { .. } | Press::Paused => {}
        Press::NoFootage => status.set_text(NO_RECORDING_STATUS),
    }
    pressed
}

pub fn preview_volume_scale(window: &adw::ApplicationWindow) -> Option<gtk::Scale> {
    find_widget_by_name(window.upcast_ref(), "preview-volume")?
        .downcast()
        .ok()
}

pub fn press_play_cut(window: &adw::ApplicationWindow, cut: &cut::Cut) -> cut_play::Pressed {
    // F3.8 S5: a typed answer still inside its pause lands first; the cut handed in was read before it did.
    let landed = crate::ui::cut_form_live::flush(window).then(newest_review_cut);
    let cut = landed.as_ref().unwrap_or(cut);
    let Some(status) = find_status(window.upcast_ref()) else {
        panic!("the window has no status line");
    };
    let Some(player) = live_player() else {
        panic!("the window has no preview player");
    };
    let pressed = cut_play::pressed(&mut player.borrow_mut(), cut);
    let released = hand_preview_back(window);
    if let Some(back) = &released {
        status.set_text(back);
    }
    match &pressed {
        // ▶✂ owns the player, so the press starts it (`cut_cut_play::cue_running` has no other door).
        cut_play::Pressed::SwitchedToCut { status: line, .. } => {
            crate::ui::cut_cut_play::cue_running(window, preview_playhead());
            if released.is_none() {
                status.set_text(line)
            }
        }
        cut_play::Pressed::ReviewEnded { status: ended } => {
            crate::ui::cut_cut_play::cue_running(window, preview_playhead());
            if released.is_none() {
                status.set_text(ended)
            }
        }
        cut_play::Pressed::Refused(line) => status.set_text(line),
        // S4: a pause takes the cut's processes with it; a resume re-cues at the second the press snapped to.
        cut_play::Pressed::Toggled(cut_play::Toggle::Paused) => {
            crate::ui::cut_cut_play::pause_media()
        }
        cut_play::Pressed::Toggled(cut_play::Toggle::Playing { from }) => {
            crate::ui::cut_cut_play::cue_running(window, *from);
        }
    }
    pressed
}

pub fn seed_review_cut(cut_: &cut::Cut) {
    WINDOW_PAGE.with(
        |WindowPage {
             review_cuts: slots, ..
         }| {
            if let Some(slot) = slots.borrow().last() {
                *slot.borrow_mut() = cut_.clone();
            }
        },
    );
    // F2.10/F2.11: rows and fold badges read this page's session spans; a declared session is never rewritten.
    if !crate::ui::cut_folds::session_declared() {
        crate::ui::cut_folds::set_session_recordings(&crate::ui::cut_session::session_or_kept(
            cut_,
        ));
        crate::ui::cut_clip_place::laid_with(&cut_.placed);
    }
    crate::ui::cut_clip_place::follow(cut_);
    crate::ui::cut_cut_play::repaint_soon();
}

pub fn newest_review_cut() -> cut::Cut {
    WINDOW_PAGE
        .with(
            |WindowPage {
                 review_cuts: slots, ..
             }| slots.borrow().last().map(|slot| slot.borrow().clone()),
        )
        .unwrap_or_default()
}

pub fn press_review_cuts(window: &adw::ApplicationWindow, cut_: &cut::Cut) -> cut_review::Pressed {
    // F3.8 S5: a typed answer still inside its pause lands first; the cut handed in was read before it did.
    let landed = crate::ui::cut_form_live::flush(window).then(newest_review_cut);
    let cut_ = landed.as_ref().unwrap_or(cut_);
    let Some(status_line) = find_status(window.upcast_ref()) else {
        panic!("the window has no status line");
    };
    let Some(player) = live_player() else {
        panic!("the window has no preview player");
    };
    let pressed = cut_review::pressed(&mut player.borrow_mut(), cut_);
    crate::ui::cut_review_play::answer_press(window, &status_line, &pressed, cut_);
    pressed
}
