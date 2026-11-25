//! §07-narrate#5-rules: the preview's transport — the doors that change `playing` and `started`, and the call
//! that hands them to the run bar, so a press and the bar cannot disagree.

use crate::narrate_preview::{self};
use crate::narrate_preview_leg;
use crate::narrate_screen;
use crate::ui::narrate_page::{self, NarrateState};

/// Empty (unpublished) means full coverage: the refusal is for a recording that does not reach the cue.
fn preview_covered(s: &NarrateState) -> Vec<(f64, f64)> {
    if s.covered_spans.is_empty() {
        return s.segs.iter().map(|seg| (seg.s, seg.e)).collect();
    }
    s.covered_spans.clone()
}

/// F4.5 S1: one click on the picture, or the transport's ▶ — the same door. Says the refusal verbatim or the
/// second playback starts from.
pub fn press_preview_picture(window: &adw::ApplicationWindow) -> String {
    let s = narrate_page::read_state();
    narrate_preview_leg::set_voice(&s.voice);
    let cue = narrate_preview::cue_from(s.session, &s.segs, &s.entries);
    let pressed = narrate_preview::press_picture(s.playing, &s.segs, cue, &preview_covered(&s));
    let next_playing = pressed.playing();
    narrate_page::mutate(|state| state.playing = next_playing);
    // §5: the bar follows this press before any arm below can return early.
    publish_transport();
    match pressed {
        narrate_preview::Pressed::Refused(why) => narrate_page::say(window, &why),
        narrate_preview::Pressed::Playing { from } => {
            // F4.5 S6: a press over a held preview thaws the same players; a re-cue would be a black frame.
            if narrate_preview_leg::hold_paused(false) == Some(true) {
                note_started();
                return narrate_page::say(
                    window,
                    &format!(
                        "playing on from {} \u{2014} \u{23f9} stops both players",
                        narrate_screen::time_field(from)
                    ),
                );
            }
            // F4.5 S1: a picture that will not spawn is said, not swallowed.
            if let Some(tree) = crate::ui::window::narrate_session_tree() {
                let cut = crate::cut::load(&tree).unwrap_or_default();
                let driver = narrate_page::PageDriver::for_window(window);
                if let Err(why) = narrate_preview_leg::start_running(
                    &tree,
                    &cut,
                    from,
                    narrate_preview_leg::PreviewPage::game_volume(&driver),
                    narrate_preview_leg::PreviewPage::volume(&driver),
                    &mut narrate_preview_leg::spawn_player,
                ) {
                    return narrate_page::say(window, &why);
                }
                note_started();
            }
            narrate_page::say(
                window,
                &format!(
                    "playing the cut from {} \u{2014} \u{23f9} stops both players",
                    narrate_screen::time_field(from)
                ),
            )
        }
        narrate_preview::Pressed::Paused => {
            // S6's pause is a hold (`SIGSTOP`); with nothing in the slot, what ran is still owed to ⏹'s door.
            if narrate_preview_leg::hold_paused(true).is_none() {
                let _ = narrate_preview_leg::stop_running();
            }
            narrate_page::say(window, "paused \u{2014} \u{25b6} plays on from here")
        }
    }
}

/// The run bar asks before reading ⏹ as the end of a run (F4.5 S6).
pub fn narrate_preview_playing() -> bool {
    narrate_page::read_state().playing
}

/// §5: `started` is set by the doors that cue players and cleared only by ⏹, so a paused preview keeps ⏸/⏹ up.
pub(crate) fn publish_transport() {
    let s = narrate_page::read_state();
    let window = crate::ui::window::main_window();
    crate::ui::window::publish_preview_transport(crate::run::Transport {
        playing: s.playing,
        started: s.started,
    });
    narrate_page::paint_play_face(&window, s.playing);
    crate::ui::window_bench::repaint_run_bar(&window);
}

fn note_started() {
    narrate_page::mutate(|state| state.started = true);
    publish_transport();
}

/// F4.5 S6: ⏹ stops the picture and the voice and hands ▶ back to the step.
pub fn press_preview_stop(window: &adw::ApplicationWindow) -> String {
    // Read the pids before the stop: afterwards the slot is empty (§F4.5 S6, §F0.3).
    let pids = narrate_preview_leg::running_children();
    let (stopped, killed) = narrate_preview_leg::stop_running();
    narrate_page::mutate(|state| {
        state.playing = false;
        state.started = false;
        // A row's take still on a worker is given up: filed when it lands, not played.
        state.busy = false;
    });
    publish_transport();
    let said = narrate_preview::hand_play_back(stopped)
        .unwrap_or("the preview did not stop \u{2014} see log")
        .to_string();
    crate::ui::window::log_line(&format!(
        "stopped the preview players {} -> {} killed",
        pids.iter()
            .map(|pid| pid.to_string())
            .collect::<Vec<_>>()
            .join(" "),
        killed.len()
    ));
    narrate_page::say(window, &said)
}
