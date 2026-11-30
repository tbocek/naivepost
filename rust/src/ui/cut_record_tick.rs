//! F2.1 tick: while ▶ runs the line follows the player (S4), plays cuts and all, opens a reached folded seam, and
//! walks on at a recording's end (S3). The rules stay in [`crate::preview`]; this only sequences them.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;

use crate::cut::Cut;
use crate::play_back;
use crate::preview::{self, TICK_MS};
use crate::ui::window::{find_status, log_line};
use crate::ui::{cut_folds, cut_record_play, window as ui};

/// Mirrors [`crate::cut_play_leg::CutPreviewPage`] so a test table can drive it.
pub trait RecordingPreviewPage {
    fn is_recording_playing(&self) -> bool;
    fn playhead(&self) -> Option<f64>;
    fn set_playhead(&self, at: f64);
    fn cut(&self) -> Cut;
    fn unfold_at(&self, at: f64) -> Option<String>;
    fn say(&self, line: &str);
    /// F2.5: the second reached is heard as the render hears it (its scene's mute, the effects' gain).
    fn hear(&self, _at: f64) {}
    /// As a session second (S4); `None` advances the line by the tick.
    fn player_second(&self) -> Option<f64> {
        None
    }
}

/// Inventory §D's `followPlayback` order: walk-on, position, fold. `runs` are [`crate::timeline::filmed_runs`].
pub fn step(
    page: &dyn RecordingPreviewPage,
    runs: &[(f64, f64)],
    elapsed_secs: f64,
) -> Option<String> {
    let from = page.playhead()?;
    // F2.12 S7: a spliced card holds the footage on the wall clock (0 while one is up); asked before the advance.
    if let Some(held) = crate::ui::card_tick(&page.cut(), from, elapsed_secs, 1.0) {
        if held.advance == 0.0 {
            return held.status;
        }
    }
    // S3: never skips cuts. At the flat rate of the second the line left (§06 §2): a hand-drawn ×2 moves twice as far.
    let mut at = page
        .player_second()
        .unwrap_or_else(|| crate::cut_speed_play::advance(&page.cut().fx, from, elapsed_secs));
    at = preview::walk_on(runs, at).unwrap_or(at);
    page.set_playhead(at);
    // F2.5: after the advance, so the second reached is the one heard.
    page.hear(at);
    let player = preview::Player {
        transport: crate::run::Transport {
            playing: true,
            started: true,
        },
        cut_only: false,
        reviewing: false,
        playhead: Some(at),
        ..Default::default()
    };
    let mut folds = page.cut().folds;
    let opened = preview::walk_fold(&player, &mut folds);
    if opened.is_some() {
        let said = page.unfold_at(at);
        return said.or(opened);
    }
    None
}

/// S3: the file under the line ran out at `end`: the line goes on to the next recording's start, and moving it cues
/// that file. `false` past the last recording, where ▶ stops.
pub fn walk_past_end(page: &dyn RecordingPreviewPage, runs: &[(f64, f64)], end: f64) -> bool {
    match preview::walk_on(runs, end).filter(|next| *next > end) {
        Some(next) => {
            page.set_playhead(next);
            true
        }
        None => false,
    }
}

/// Once per window, on ▶✂'s [`TICK_MS`] cadence; each stands down when the other's preview shows.
pub fn start(window: Rc<adw::ApplicationWindow>) {
    let page = Rc::new(WindowPage(window));
    let last = Rc::new(RefCell::new(Instant::now()));
    glib::timeout_add_local(Duration::from_millis(TICK_MS), move || {
        if !crate::ui::window::window_alive(&page.0) {
            return glib::ControlFlow::Break;
        }
        // ▶ plays everything, also when it took over mid-play without a new cue (F2.1 S1).
        if !ui::preview_player().cut_only {
            cut_record_play::silence_after(None, true);
        }
        if !page.is_recording_playing() {
            return glib::ControlFlow::Continue;
        }
        let since_ms = last.borrow().elapsed().as_millis() as u64;
        *last.borrow_mut() = Instant::now();
        let runs = cut_record_play::runs_now();
        let said = step(page.as_ref(), &runs, TICK_MS as f64 / 1000.0);
        if let Some(line) = said {
            page.say(&line);
            log_line(&format!(">>> {line}"));
        }
        // S3: the file can run out between the step's read and this one; ▶ goes on to the next recording then too,
        // and stops only past the last.
        let ran_out = crate::play_built_in::ended();
        let goes_on = ran_out
            && cut_record_play::video_second()
                .is_some_and(|end| walk_past_end(page.as_ref(), &runs, end));
        if ran_out && !goes_on {
            play_back::halt();
            ui::publish_preview_transport(crate::run::Transport {
                playing: false,
                started: true,
            });
            cut_record_play::paint_transport(&page.0);
        }
        if let Some(head) = page.playhead() {
            let shown = preview::live_clock(
                head,
                since_ms,
                crate::cut_speed_play::flat_rate_at(&page.cut().fx, head),
            );
            if let Some(status) = find_status(page.0.upcast_ref()) {
                status.set_text(&clock_note(shown));
            }
        }
        glib::ControlFlow::Continue
    });
}

pub fn clock_note(clock: f64) -> String {
    format!(
        ">>> preview: {} \u{b7} the red line, session time \u{b7} the recording, cuts and all",
        preview::clock(Some(clock))
    )
}

struct WindowPage(Rc<adw::ApplicationWindow>);

impl RecordingPreviewPage for WindowPage {
    fn is_recording_playing(&self) -> bool {
        play_back::running() && {
            let player = ui::preview_player();
            player.transport.playing && !player.cut_only && !player.reviewing
        }
    }
    fn playhead(&self) -> Option<f64> {
        ui::preview_player().playhead
    }
    fn set_playhead(&self, at: f64) {
        ui::set_playhead(&self.0, at);
    }
    fn cut(&self) -> Cut {
        crate::ui::window_preview::newest_review_cut()
    }
    fn unfold_at(&self, at: f64) -> Option<String> {
        let index = self
            .cut()
            .folds
            .iter()
            .position(|[start, end]| at >= *start && at < *end)?;
        cut_folds::unfold_fold_for_playback(&self.0, index)
    }
    fn say(&self, line: &str) {
        if let Some(status) = find_status(self.0.upcast_ref()) {
            status.set_text(line);
        }
    }
    fn hear(&self, at: f64) {
        // Muted by property, never by stopping the stream (F2.5).
        let cut = self.cut();
        let mix = ui::apply_mix(&cut.segs, &cut.fx, at);
        play_back::set_volume(if mix.footage_muted { 0.0 } else { mix.gain });
    }
    fn player_second(&self) -> Option<f64> {
        cut_record_play::playing_second()
    }
}
