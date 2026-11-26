//! §F4.6 — the take band and the sample plate: ＋, －, ▶ on a take, and ▶ / ⏹ / ⟳ on the sample sentence.
//! All state lives in `NarrateState` behind `read_state` / `mutate`.

use adw::prelude::*;
use gtk4 as gtk;

use crate::narrate_details;
use crate::narrate_sample;
use crate::narrate_screen::{self};
use crate::ui::narrate_page::NarrateState;
use crate::ui::narrate_page::{mutate, read_state, refresh, say, widget_in};
use crate::ui::narrate_page_state::{NarratePage, PAGE as NARRATE_PAGE};

pub fn press_take_add(window: &adw::ApplicationWindow, selection: (f64, f64)) -> String {
    // §6: no drag on the band is a different sentence from "too short" — it names the button to use.
    if selection.1 <= selection.0 {
        return say(window, narrate_details::take_add_hint());
    }
    if !narrate_screen::can_make_take(selection) {
        let seconds = selection.1 - selection.0;
        return say(window, &narrate_screen::take_too_short(seconds));
    }
    let takes = mutate(|s| {
        s.takes = narrate_screen::add_takes(&s.takes, selection);
        s.takes.clone()
    });
    if let Some(why) = crate::ui::narrate_seed::note_takes_for_session(&takes) {
        say(window, &format!("could not save the takes \u{2014} {why}"));
    }
    refresh(window);
    say(
        window,
        &format!(
            "take added: {}–{} \u{2014} {}",
            crate::tools::mm_ss(selection.0),
            crate::tools::mm_ss(selection.1),
            // §6's mark is `P.machine.refWantSeconds` (14 s), not the ＋ press's own floor.
            narrate_details::commit_status(
                "takes",
                takes.len(),
                takes.iter().map(|(a, b)| b - a).sum(),
                narrate_details::REFERENCE_WANTED_SECONDS,
            )
        ),
    )
}

pub fn press_take_remove(window: &adw::ApplicationWindow, selection: (f64, f64)) -> String {
    if selection.1 <= selection.0 {
        return say(window, narrate_details::take_remove_hint());
    }
    if narrate_screen::remove_takes(&read_state().takes, selection) == read_state().takes {
        return say(window, narrate_details::nothing_picked());
    }
    let takes = mutate(|s| {
        s.takes = narrate_screen::remove_takes(&s.takes, selection);
        s.takes.clone()
    });
    if let Some(why) = crate::ui::narrate_seed::note_takes_for_session(&takes) {
        return say(window, &format!("could not save the takes \u{2014} {why}"));
    }
    refresh(window);
    if takes.is_empty() {
        return say(window, narrate_details::no_takes_left());
    }
    say(
        window,
        &narrate_details::commit_status(
            "takes",
            takes.len(),
            takes.iter().map(|(a, b)| b - a).sum(),
            narrate_details::REFERENCE_WANTED_SECONDS,
        ),
    )
}

struct Played {
    file: std::path::PathBuf,
    from: f64,
    to: f64,
    band: f64,
}

pub(crate) struct Walk {
    spans: Vec<Played>,
    at: usize,
    began: std::time::Instant,
    /// How long past a span's end the clock waits: ffplay told `-t` gets half a second to exit; `gst-play-1.0`,
    /// which cannot be told, is ended by the clock at the end itself.
    slack: f64,
}

pub fn walking() -> bool {
    NARRATE_PAGE.with(|NarratePage { walk, .. }| walk.borrow().is_some())
}

fn paint_take_play(window: &adw::ApplicationWindow) {
    if let Some(button) = crate::ui::line_step_button(window, "take-play") {
        crate::ui::cut_record_play::set_steady_label(
            &button,
            if walking() { "\u{23f9}" } else { "\u{25b6}" },
            &["\u{25b6}", "\u{23f9}"],
        );
    }
}

pub fn press_take_play(window: &adw::ApplicationWindow) -> String {
    if walking() {
        NARRATE_PAGE.with(|NarratePage { walk, .. }| walk.borrow_mut().take());
        narrate_sample::stop();
        crate::ui::narrate_band::set_walk_head(None);
        paint_take_play(window);
        crate::ui::narrate_band::repaint(window);
        return say(window, narrate_details::takes_stopped());
    }
    let s = read_state();
    let Some(tree) = crate::ui::window::narrate_session_tree() else {
        return say(window, "no project folder is open \u{2014} nothing to play");
    };
    let project = crate::project::load(tree.dir()).unwrap_or_default();
    let tape = crate::narrate_band_face::tape(&tree, &project, &s.voice);
    if tape.is_empty() {
        return say(
            window,
            "this voice has no recording to play \u{2014} tag one on the Prepare step",
        );
    }
    let from = crate::ui::narrate_band::red_bar_or(s.session);
    let (queued, takes) = narrate_screen::take_queue(&s.takes, from, tape.length());
    let spans: Vec<Played> = queued
        .iter()
        .flat_map(|span| {
            tape.pieces(*span)
                .into_iter()
                .map(|(stretch, from, to, band)| Played {
                    file: stretch.file.clone(),
                    from,
                    to,
                    band,
                })
        })
        .collect();
    let Some(first) = spans.first().map(|played| played.band) else {
        return say(
            window,
            "the red bar is at the end of the recording \u{2014} click the band where ▶ should start",
        );
    };
    narrate_sample::stop();
    if let Err(why) = narrate_sample::play_span(&spans[0].file, spans[0].from, spans[0].to) {
        return say(window, &why);
    }
    let total: f64 = queued.iter().map(|(a, b)| b - a).sum();
    NARRATE_PAGE.with(|NarratePage { walk, .. }| {
        *walk.borrow_mut() = Some(Walk {
            spans,
            at: 0,
            began: std::time::Instant::now(),
            slack: if crate::narrate_preview_leg::voice_player_bounds_spans() {
                0.5
            } else {
                0.0
            },
        })
    });
    crate::ui::narrate_band::set_walk_head(Some(first));
    paint_take_play(window);
    walk_on(window);
    let count = if takes { queued.len() } else { 0 };
    say(window, &narrate_details::playing_takes(count, total, first))
}

pub fn band_clicked(window: &adw::ApplicationWindow, band_second: f64) {
    if walking() {
        press_take_play(window);
        press_take_play(window);
    }
    let Some(tree) = crate::ui::window::narrate_session_tree() else {
        return;
    };
    let project = crate::project::load(tree.dir()).unwrap_or_default();
    let tape = crate::narrate_band_face::tape(&tree, &project, &read_state().voice);
    if let Some(session) = tape.session_at(band_second) {
        crate::ui::narrate_page_seek::seek_preview(window, session, None, true);
    }
}

fn walk_on(window: &adw::ApplicationWindow) {
    let window = window.clone();
    glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
        enum Beat {
            Gone,
            At(f64),
            Next(std::path::PathBuf, f64, f64, f64),
            Done,
        }
        let beat = NARRATE_PAGE.with(|NarratePage { walk, .. }| {
            let mut walk = walk.borrow_mut();
            let Some(held) = walk.as_mut() else {
                return Beat::Gone;
            };
            let played = &held.spans[held.at];
            let (start, end) = (played.band, played.band + played.to - played.from);
            let at = start + held.began.elapsed().as_secs_f64();
            if (narrate_sample::all_finished() && at > start + 0.2) || at >= end + held.slack {
                if held.at + 1 >= held.spans.len() {
                    *walk = None;
                    return Beat::Done;
                }
                held.at += 1;
                held.began = std::time::Instant::now();
                let next = &held.spans[held.at];
                return Beat::Next(next.file.clone(), next.from, next.to, next.band);
            }
            Beat::At(at.min(end))
        });
        match beat {
            Beat::Gone => return glib::ControlFlow::Break,
            Beat::At(at) => crate::ui::narrate_band::set_walk_head(Some(at)),
            Beat::Next(file, start, end, band) => {
                narrate_sample::stop();
                crate::ui::narrate_band::set_walk_head(Some(band));
                if let Err(why) = narrate_sample::play_span(&file, start, end) {
                    NARRATE_PAGE.with(|NarratePage { walk, .. }| walk.borrow_mut().take());
                    crate::ui::narrate_band::set_walk_head(None);
                    paint_take_play(&window);
                    say(&window, &why);
                    crate::ui::narrate_band::repaint(&window);
                    return glib::ControlFlow::Break;
                }
            }
            Beat::Done => {
                narrate_sample::stop();
                crate::ui::narrate_band::set_walk_head(None);
                paint_take_play(&window);
                say(&window, narrate_details::takes_played());
                crate::ui::narrate_band::repaint(&window);
                return glib::ControlFlow::Break;
            }
        }
        crate::ui::narrate_band::repaint(&window);
        glib::ControlFlow::Continue
    });
}

pub fn press_sample_play(window: &adw::ApplicationWindow) -> String {
    // §6's three states of a playing sample: ▶ over a held one thaws it.
    if narrate_sample::hold_paused(false).is_some() {
        return say(window, narrate_details::sample_playing_status());
    }
    let text = widget_in(window, "sample-sentence")
        .and_then(|w| w.downcast::<gtk::Entry>().ok())
        .map(|e| e.text().to_string())
        .unwrap_or_default();
    // §6's refusals come before anything is heard: a busy page says "still synthesizing" even with a cached take.
    let said = sample_ladder(&read_state(), &text);
    if said != narrate_details::sample_status() {
        return say(window, said);
    }
    // Already playing: §6 makes this press a pause, not a second synthesis.
    if narrate_sample::hold_paused(true).is_some() {
        return say(window, narrate_details::sample_paused_status());
    }
    // A take on disk answers at once without setting `busy`: a cache hit leaves nothing running.
    if let Some(heard) = sample_heard_if_any(&text) {
        return say(window, &heard);
    }
    say(window, said);
    run_sample_leg(window, 0);
    said.to_string()
}

fn sample_heard_if_any(text: &str) -> Option<String> {
    let voice = read_state().voice;
    let tree = crate::ui::window::narrate_session_tree()?;
    narrate_sample::already_heard(&tree, &voice, text)
}

fn run_sample_leg(window: &adw::ApplicationWindow, roll: usize) {
    let s = read_state();
    let text = widget_in(window, "sample-sentence")
        .and_then(|w| w.downcast::<gtk::Entry>().ok())
        .map(|e| e.text().to_string())
        .unwrap_or_default();
    let Some(tree) = crate::ui::window::narrate_session_tree() else {
        say(
            window,
            "no project folder is open \u{2014} nowhere to keep the sample",
        );
        return;
    };
    mutate(|state| state.sample_busy = true);
    let held = window.clone();
    crate::ui::background::run(
        "sample",
        move || narrate_sample::speak(&tree, &s.voice, s.pitch, &text, roll),
        move |outcome| {
            if !read_state().sample_busy {
                narrate_sample::stop();
                return;
            }
            mutate(|state| state.sample_busy = false);
            match outcome {
                Ok(status) => say(&held, &status),
                Err(why) => say(&held, &why),
            };
        },
    );
}

fn sample_ladder(s: &NarrateState, text: &str) -> &'static str {
    if s.sample_busy {
        return narrate_details::busy_sample_status();
    }
    if s.voice == narrate_screen::CAPTIONS {
        return narrate_details::no_voice_to_sample_refusal();
    }
    if s.voice.is_empty() {
        return narrate_details::pick_a_voice_refusal();
    }
    if text.trim().is_empty() {
        return narrate_details::empty_sample_refusal();
    }
    narrate_details::sample_status()
}

pub fn press_sample_stop(window: &adw::ApplicationWindow) -> String {
    let killed = narrate_sample::stop();
    mutate(|s| s.sample_busy = false);
    if killed > 0 {
        return say(
            window,
            &format!(
                "{} \u{2014} {} player(s) stopped",
                narrate_details::sample_stopped_status(),
                killed
            ),
        );
    }
    say(window, narrate_details::sample_stopped_status())
}

pub fn press_sample_reroll(window: &adw::ApplicationWindow) -> String {
    let text = widget_in(window, "sample-sentence")
        .and_then(|w| w.downcast::<gtk::Entry>().ok())
        .map(|e| e.text().to_string())
        .unwrap_or_default();
    let said = sample_ladder(&read_state(), &text);
    if said != narrate_details::sample_status() {
        return say(window, said);
    }
    // ⟳ is a new take: the roll count keys a fresh file and the log says `take 2`, never the cache.
    say(window, said);
    run_sample_leg(window, 1);
    said.to_string()
}
