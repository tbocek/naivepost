//! F2.2's page half for ▶✂: the two states the spec puts ON the button, and the clock's own tooltip.

use adw::prelude::*;

use crate::ui::window::live_player;
use crate::{cut_play, tools, ui};

pub const PLAY_LABEL: &str = crate::cut_screen::PLAY_GLYPH_CUT;
/// Inventory §D: "each wears ⏸ only while its thing runs"; this button's face changes here and nowhere else.
pub const PAUSE_LABEL: &str = "\u{23f8}\u{2702}";

pub fn paint(window: &adw::ApplicationWindow) {
    let Some(button) = ui::play_cut_button(window) else {
        return;
    };
    button.set_sensitive(!cut_play::empty(&ui::window_preview::newest_review_cut()));
    let player = ui::preview_player();
    // §2's "one lit" ([`crate::tab_states::preview_lits`]); ⏸ only while this mode is lit AND actually playing.
    let [_recording_lit, ours_lit, _review_lit] =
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

/// ▶✂ and ▶✂✂ read the same cut slot, filled only after the page's first refresh, so they repaint together.
pub fn paint_both_skipping_buttons(window: &adw::ApplicationWindow) {
    paint(window);
    crate::ui::cut_review_play::paint(window);
}

/// On the next idle turn: whatever wrote the slot may still hold the player or the page borrowed, and several
/// writes in one turn take one repaint.
pub fn repaint_soon() {
    thread_local! {
        static PENDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if PENDING.with(|pending| pending.replace(true)) {
        return;
    }
    glib::idle_add_local_once(|| {
        PENDING.with(|pending| pending.set(false));
        if let Some(window) = crate::ui::window_policy::built_window() {
            paint_both_skipping_buttons(&window);
        }
    });
}

pub fn preroll_spare(at: f64) -> bool {
    // The spare is a second pipeline prerolled at the join; the swap happens in `play_in_preview` when the line jumps.
    ui::cut_record_play::preroll_in_preview(at)
}

/// F2.3 S3: asked every tick, it arms once per second, so the spare is not prerolled ten times a second.
pub fn preroll_spare_once(at: f64) -> bool {
    if REVIEW_ARMED
        .with(|cell| cell.get())
        .is_some_and(|armed| (armed - at).abs() < 1e-6)
    {
        return true;
    }
    let armed = preroll_spare(at);
    REVIEW_ARMED.with(|cell| cell.set(armed.then_some(at)));
    armed
}

pub fn forget_review_arm() {
    REVIEW_ARMED.with(|cell| cell.set(None));
}

thread_local! {
    static REVIEW_ARMED: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

/// Answers whether a spare was there to swap.
pub fn swap_spare() -> bool {
    // The swap already happened as the line jumped (`play_in_preview`); this only reports it.
    ui::cut_record_play::take_swapped()
}

pub fn freeze(hold: bool) -> bool {
    if crate::play_built_in::file().is_none() {
        HELD.with(|held| held.set(false));
        return false;
    }
    let (step, released) = crate::cut_play_leg::still_step(HELD.with(std::cell::Cell::get), hold);
    match step {
        crate::cut_play_leg::StillStep::Hold => {
            crate::play_built_in::pause();
        }
        crate::cut_play_leg::StillStep::Release => {
            crate::play_built_in::resume();
        }
        crate::cut_play_leg::StillStep::Nothing => {}
    }
    HELD.with(|held| held.set(hold));
    released
}

thread_local! {
    static HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// S4: a paused preview must not keep a prerolled pipeline holding a file for a jump that will never happen.
pub fn pause_media() {
    crate::play_built_in::pause();
    crate::play_built_in::drop_spare();
    forget_review_arm();
}

/// S5 "speed effects at their flat rate", as a flushing seek. Answers whether a pipeline was there to take it.
pub fn hand_rate(rate: f64) -> bool {
    crate::play_built_in::file().is_some() && crate::play_built_in::set_rate(rate)
}

pub fn hand_gain(gain: f64, at_secs: f64) {
    // F2.5: the scene under the line is heard as the render hears it, through the rule ▶'s tick asks (`apply_mix`).
    let cut = crate::ui::window::newest_review_cut();
    let gain = if crate::ui::apply_mix(&cut.segs, &cut.fx, at_secs).footage_muted {
        0.0
    } else {
        gain
    };
    // F2.5 S6a: every gain the cut preview hands its player comes through here, so the recording's own level holds
    // from the first second on.
    let sources = crate::ui::window::session_handle().borrow().sources.clone();
    let gain = crate::preview_level::levelled(
        &sources,
        &crate::ui::window::newest_review_cut().placed,
        gain,
        at_secs,
    );
    if let Some(player) = live_player() {
        player.borrow_mut().volume = Some(gain);
    }
    // Asked whether or not it plays: F3.6 S5 hears a parked second at its gain.
    crate::play_back::set_volume(gain);
}

pub fn cue_running(window: &adw::ApplicationWindow, at: f64) -> bool {
    let cued = ui::cut_record_play::play_in_preview(window, at, true);
    // §05-cut#8 bullet 2: the log carries the reason (`play_in_preview` wrote it) and the status says where to find it.
    if !cued {
        if let Some(status) = ui::find_status(window.upcast_ref()) {
            status.set_text(&crate::preview::playback_status("Cut"));
        }
    }
    cued
}

/// §D: the line's second of the finished video, its length, and the session second, so a person can translate back.
pub fn clock_tooltip(into_cut: f64, of_cut: f64, session_t: f64) -> String {
    format!(
        "{} into the cut, of {} \u{2014} the finished video's own clock (the \u{25b6}\u{2702} preview), \
         the speed effects included. Session time here is {}.",
        tools::tenths(into_cut),
        tools::tenths(of_cut),
        tools::tenths(session_t)
    )
}

/// The ✂ clock has no widget of its own on this page, so the explanation goes on the transport button.
pub fn set_clock_tooltip(
    window: &adw::ApplicationWindow,
    into_cut: f64,
    of_cut: f64,
    session_t: f64,
) {
    if let Some(button) = ui::play_cut_button(window) {
        button.set_tooltip_text(Some(&clock_tooltip(into_cut, of_cut, session_t)));
    }
}
