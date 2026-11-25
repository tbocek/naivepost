//! F2.3's page half: ▶✂✂'s button face, its grey, and the tick that makes a review advance.

use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;

use crate::ui::window::find_status;
use crate::{cut, cut_play_leg, cut_review, cut_screen, preview, ui};
pub const PLAY_LABEL: &str = crate::cut_screen::PLAY_GLYPH_REVIEW;
pub const PAUSE_LABEL: &str = "\u{23f8}\u{2702}\u{2702}";

fn held() -> &'static std::sync::Mutex<Option<cut_review::Review>> {
    static HELD: std::sync::OnceLock<std::sync::Mutex<Option<cut_review::Review>>> =
        std::sync::OnceLock::new();
    HELD.get_or_init(|| std::sync::Mutex::new(None))
}

/// Called by the press with what [`cut_review::start`] decided about the red line.
pub fn begin(review: cut_review::Review) {
    *held().lock().expect("the review slot") = Some(review);
}

pub fn clear() {
    *held().lock().expect("the review slot") = None;
}

pub fn answer_press(
    window: &adw::ApplicationWindow,
    status_line: &gtk4::Label,
    pressed: &cut_review::Pressed,
    cut_: &cut::Cut,
) {
    match pressed {
        cut_review::Pressed::Started {
            status, seek_to, ..
        } => {
            crate::ui::cut_cut_play::cue_running(window, seek_to.unwrap_or_else(playhead_of));
            begin(cut_review::start(cut_, playhead_of()));
            status_line.set_text(status)
        }
        cut_review::Pressed::PausedAndEnded { status } => {
            clear();
            crate::ui::cut_cut_play::pause_media();
            status_line.set_text(status)
        }
        cut_review::Pressed::Refused(reason) => status_line.set_text(reason),
    }
    crate::ui::cut_record_play::paint_transport(window);
}

fn playhead_of() -> f64 {
    ui::preview_player().playhead.unwrap_or(0.0)
}

/// Reads rather than remembers (§5: the UI renders state).
pub fn paint(window: &adw::ApplicationWindow) {
    let Some(button) = ui::review_cuts_button(window) else {
        return;
    };
    button.set_sensitive(cut_screen::can_review(
        &ui::window_preview::newest_review_cut(),
    ));
    let player = ui::preview_player();
    // ⏸ also needs the transport playing, since a parked review owes a ▶.
    let [_recording_lit, _cut_lit, ours_lit] =
        crate::tab_states::preview_lits(&crate::cut_screen::Preview {
            cut_only: player.cut_only,
            reviewing: player.reviewing,
        });
    crate::ui::cut_record_play::set_steady_label(
        &button,
        if ours_lit && player.transport.playing {
            PAUSE_LABEL
        } else {
            PLAY_LABEL
        },
        &[PLAY_LABEL, PAUSE_LABEL],
    );
    crate::ui::cut_record_play::light_lit(window);
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Still hearing this join, or the review's own seek has not landed yet.
    Stay,
    /// S3: go to the next join's run-up (`to` in session seconds).
    SeekTo { to: f64, status: String },
    /// S4: the last join has been heard.
    Finished { status: String },
    /// S5: somebody moved the line.
    LineMoved { status: &'static str },
}

pub fn step(cut_: &cut::Cut, review: &mut cut_review::Review, from: f64) -> Outcome {
    let head = cut_play_leg::tick(cut_, from, preview::TICK_MS).head;
    match cut_review::tick(cut_, review, head) {
        cut_review::Move::Stay => Outcome::Stay,
        cut_review::Move::Seek => Outcome::SeekTo {
            // Clamped to the clips: what lies before an earlier clip is a removed stretch.
            to: cut_review::window(&cut_.segs, review.join).from,
            status: cut_review::reviewing_status(cut_, review.join),
        },
        cut_review::Move::Done => Outcome::Finished {
            status: cut_review::reviewed_all(cut_),
        },
        cut_review::Move::Lost => Outcome::LineMoved {
            status: cut_review::LINE_MOVED,
        },
    }
}

/// The Cut page has no review readout; every preview sentence goes to the status row (§D).
fn say(window: &adw::ApplicationWindow, line: &str) {
    if let Some(status) = find_status(window.upcast_ref()) {
        status.set_text(line);
    }
}

pub fn tick_once(window: &adw::ApplicationWindow) {
    let player = ui::preview_player();
    if !player.reviewing || !player.transport.playing {
        return;
    }
    let Some(mut review) = held().lock().expect("the review slot").take() else {
        return;
    };
    let cut_ = ui::window_preview::newest_review_cut();
    let from = crate::ui::cut_record_play::playing_second()
        .or(player.playhead)
        .unwrap_or(0.0);
    match step(&cut_, &mut review, from) {
        Outcome::Stay => {
            let head = cut_play_leg::tick(&cut_, from, preview::TICK_MS).head;
            ui::set_playhead(window, head);
            // F2.2 S5: the next run-up is prerolled, so the seek below is a swap and not a reload.
            if let Some(at) = cut_review::seek_ahead(&cut_, &review, head) {
                crate::ui::cut_cut_play::preroll_spare_once(at);
            }
            *held().lock().expect("the review slot") = Some(review);
        }
        Outcome::SeekTo { to, status } => {
            // With the built-in player the line's move is the seek (`cut_picture::refresh` cues there);
            // cueing again would reload what was just swapped in.
            ui::set_playhead(window, to);
            crate::ui::cut_record_play::follow_in_video(window, to);
            crate::ui::cut_cut_play::forget_review_arm();
            say(window, &status);
            *held().lock().expect("the review slot") = Some(review);
        }
        Outcome::Finished { status } => {
            ui::set_preview_state(
                true,
                false,
                crate::run::Transport {
                    playing: false,
                    started: true,
                },
            );
            crate::ui::cut_cut_play::pause_media();
            say(window, &status);
            crate::ui::cut_record_play::paint_transport(window);
        }
        Outcome::LineMoved { status } => {
            ui::set_preview_state(
                true,
                false,
                crate::run::Transport {
                    playing: true,
                    started: true,
                },
            );
            say(window, status);
            crate::ui::cut_record_play::paint_transport(window);
        }
    }
}

pub fn start(window: Rc<adw::ApplicationWindow>) {
    glib::timeout_add_local(Duration::from_millis(preview::TICK_MS), move || {
        if !crate::ui::window::window_alive(&window) {
            return glib::ControlFlow::Break;
        }
        tick_once(&window);
        glib::ControlFlow::Continue
    });
}
