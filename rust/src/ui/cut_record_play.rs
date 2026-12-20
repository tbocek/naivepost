//! F2.1's page half: what ▶ does after [`crate::preview`] has decided what the press means.

use adw::prelude::*;

use crate::narrate_preview_media::file_stem;
use crate::preview::{self, Press};
use crate::ui::cut_folds;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window::log_line;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};
use crate::{layout, play_back, timeline, ui};

pub const PLAY_LABEL: &str = crate::cut_screen::PLAY_GLYPH_RECORDING;
/// Inventory §D: "each wears ⏸ only while its thing runs".
pub const PAUSE_LABEL: &str = "\u{23f8}";

pub fn runs_now() -> Vec<(f64, f64)> {
    timeline::filmed_runs(&cut_folds::page_recordings())
}

fn source_file(base: &str) -> Option<String> {
    recording_file(base).map(|path| path.to_string_lossy().into_owned())
}

pub(crate) fn recording_file(base: &str) -> Option<std::path::PathBuf> {
    let root = std::env::current_dir().unwrap_or_default();
    let written = WINDOW_PAGE.with(|WindowPage { session: slots, .. }| {
        slots.borrow().last().and_then(|project| {
            project
                .borrow()
                .sources
                .iter()
                .map(|source| source.path.clone())
                .find(|path| file_stem(path.rsplit('/').next().unwrap_or(path)) == base)
        })
    })?;
    let path = layout::resolve(&root, &crate::startup::open_dir(), &written);
    path.is_file().then_some(path)
}

/// Nearer than this (two ticks), the line's move is the player's rather than a person's.
const SAME_SECOND_S: f64 = 0.25;

/// F2.1 through the built-in player: the recording the picture shows at session second `at`, playing or held.
pub fn play_in_preview(window: &adw::ApplicationWindow, at: f64, play: bool) -> bool {
    if !crate::play_built_in::available() {
        say_unavailable_once();
        return false;
    }
    // F3.13: `local` is on by the lead of a shift that moves the picture; [`apply_audio_shift`] brings the sound back.
    let Some((recording, local, lead)) = crate::ui::cut_picture::shown_source(at) else {
        log_line(&preview::playback_failure(
            "Cut",
            &format!("nothing filmed at {at:.1} s"),
        ));
        return false;
    };
    let Some(file) = source_file(&recording.base) else {
        log_line(&preview::playback_failure(
            "Cut",
            &format!("{} is not on disk", recording.base),
        ));
        return false;
    };
    // Only ▶✂ silences past a stretch's end; ▶ plays everything, cuts and all.
    let cutting = crate::ui::preview_player().cut_only;
    let silence = WANTED_SILENCE
        .with(|cell| cell.get())
        .filter(|_| cutting)
        .map(|t| t - (at - local));
    // F2.2 S5: the pipelines swap, nothing reloads, so the next file's first frame never shows on the way.
    if play && crate::play_built_in::swap_in(&file, local, silence) {
        apply_audio_shift(at);
        LEAD.with(|cell| cell.set(lead));
        CUT_PAGE.with(|CutPage { in_video: cell, .. }| {
            cell.set(Some((at - local, recording.end - lead)))
        });
        crate::ui::cut_picture::show_video(window);
        SWAPPED.with(|cell| cell.set(true));
        return true;
    }
    match crate::play_built_in::cue_silenced(&file, local, play, silence) {
        Ok(()) => {
            apply_audio_shift(at);
            LEAD.with(|cell| cell.set(lead));
            CUT_PAGE.with(|CutPage { in_video: cell, .. }| {
                cell.set(Some((at - local, recording.end - lead)))
            });
            crate::ui::cut_picture::show_video(window);
            true
        }
        Err(why) => {
            log_line(&preview::playback_failure("Cut", &why));
            false
        }
    }
}

pub const UNAVAILABLE: &str =
    "GStreamer has no playbin or no gtk4paintablesink, so the preview cannot play the footage";

fn say_unavailable_once() {
    thread_local! {
        static SAID: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if !SAID.with(|said| said.replace(true)) {
        log_line(&preview::playback_failure("Cut", UNAVAILABLE));
    }
}

thread_local! {
    static WANTED_SILENCE: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
    static SWAPPED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// F3.13: where the lead changes, the picture is cued again.
    static LEAD: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

/// F2.2 S5: silenced from the end of the kept stretch it starts. Answers whether a pipeline is prerolling there.
pub fn preroll_in_preview(at: f64) -> bool {
    let Some((recording, local, _)) = crate::ui::cut_picture::shown_source(at) else {
        log_line(&format!(
            "    built-in player: no spare for the join at {}: nothing filmed there",
            crate::tools::mm_ss(at)
        ));
        return false;
    };
    let Some(file) = source_file(&recording.base) else {
        log_line(&format!(
            "    built-in player: no spare for the join at {}: {} is not on disk",
            crate::tools::mm_ss(at),
            recording.base
        ));
        return false;
    };
    let cut = crate::ui::window::newest_review_cut();
    let silence = crate::cut_play_leg::stretch_end(&cut, at).map(|end| end - (at - local));
    match crate::play_built_in::preroll(&file, local, silence) {
        Ok(()) => true,
        Err(why) => {
            log_line(&format!(
                "    built-in player: no spare for the join at {}: {why}",
                crate::tools::mm_ss(at)
            ));
            false
        }
    }
}

pub fn take_swapped() -> bool {
    SWAPPED.with(|cell| cell.replace(false))
}

/// F2.2 S5: what every later cue installs. `now` also applies it to the file playing — not at a jump, where the
/// stretch being left must stay silenced until the seek has flushed it.
pub fn silence_after(session: Option<f64>, now: bool) {
    WANTED_SILENCE.with(|cell| cell.set(session));
    if now {
        let start = CUT_PAGE
            .with(|CutPage { in_video: cell, .. }| cell.get())
            .map(|(start, _)| start);
        crate::play_built_in::silence_from(session.zip(start).map(|(t, start)| t - start));
    }
}

pub fn follow_in_video(window: &adw::ApplicationWindow, at: f64) -> bool {
    let Some((recording, _)) = crate::ui::cut_picture::picture_source(at) else {
        return false;
    };
    let Some(file) = source_file(&recording.base) else {
        // Said once per recording, so a camera that goes quiet in the preview names why.
        if crate::play_built_in::playing() {
            say_no_file(&recording.base);
        }
        return false;
    };
    let same = crate::play_built_in::file().as_deref() == Some(file.as_str());
    let there = video_second().is_some_and(|stands| (stands - at).abs() < SAME_SECOND_S);
    let led =
        (crate::ui::cut_picture::picture_lead(at) - LEAD.with(|cell| cell.get())).abs() < 1e-6;
    if same && there && led {
        apply_audio_shift(at);
        return true;
    }
    play_in_preview(window, at, crate::play_built_in::playing())
}

/// F3.13: the shift under `at` on the shown camera, for [`crate::play_shift`]'s moved sound; 0 where none covers it.
/// Asked at every cue, swap and follow tick, so the sound switches where a shift starts or ends.
pub fn apply_audio_shift(at: f64) -> f64 {
    let cut = crate::ui::window::newest_review_cut();
    let cam = crate::ui::preview_row() as i32;
    let delay = crate::fx_audio_shift::delay_at(&cut.segs, &cut.fx, cam, at);
    crate::play_shift::set_sound_shift(delay);
    delay
}

pub fn video_second() -> Option<f64> {
    let (start, end) = CUT_PAGE.with(|CutPage { in_video: cell, .. }| cell.get())?;
    if crate::play_built_in::ended() {
        return Some(end);
    }
    crate::play_built_in::position().map(|local| start + local)
}

/// What every preview tick starts its line from, so the line cannot drift from the picture.
pub fn playing_second() -> Option<f64> {
    if crate::ui::cut_picture::video_shown() && crate::play_built_in::playing() {
        video_second()
    } else {
        None
    }
}

pub fn after_press(window: &adw::ApplicationWindow, pressed: &Press) {
    let pressed = &match pressed {
        Press::SwitchedToRecording {
            started: Some(from),
            ..
        } => Press::Playing { from: *from },
        other => *other,
    };
    match pressed {
        Press::Playing { from } => {
            // Without GStreamer's player: said once, transport left alone, the line still moves (§0).
            play_in_preview(window, *from, true);
        }
        Press::Paused => {
            play_back::halt();
        }
        Press::SwitchedToRecording { .. } | Press::NoFootage => {}
    }
    paint_transport(window);
}

pub fn paint_transport(window: &adw::ApplicationWindow) {
    paint_button(window);
    crate::ui::cut_cut_play::paint(window);
    crate::ui::cut_review_play::paint(window);
    crate::ui::window_bench::repaint_run_bar(window);
}

pub fn paint_button(window: &adw::ApplicationWindow) {
    let Some(button) = ui::play_recording_button(window) else {
        return;
    };
    paint_face(window, &button, 0, PLAY_LABEL, PAUSE_LABEL);
}

/// The face of one of the three preview buttons, `mode` in [`crate::tab_states::preview_lits`]' order: §2's "one
/// lit", and ⏸ only while this mode is lit AND actually playing (a parked one owes a ▶).
pub(crate) fn paint_face(
    window: &adw::ApplicationWindow,
    button: &gtk4::Button,
    mode: usize,
    play: &str,
    pause: &str,
) {
    let player = ui::preview_player();
    let lits = crate::tab_states::preview_lits(&crate::cut_screen::Preview {
        cut_only: player.cut_only,
        reviewing: player.reviewing,
    });
    let face = if lits[mode] && player.transport.playing {
        pause
    } else {
        play
    };
    set_steady_label(button, face, &[play, pause]);
    light_lit(window);
}

/// Sized for the largest of `all`: ⏸ comes from another font and stands a pixel taller, so the swap would resize.
pub fn set_steady_label(button: &gtk4::Button, text: &str, all: &[&str]) {
    button.set_label(text);
    let Some(label) = button
        .child()
        .and_then(|child| child.downcast::<gtk4::Label>().ok())
    else {
        return;
    };
    let (wide, high) = all.iter().fold((0, 0), |(wide, high), face| {
        let (w, h) = label.create_pango_layout(Some(face)).pixel_size();
        (wide.max(w), high.max(h))
    });
    label.set_size_request(wide, high);
}

/// All three are restated whichever button was painted: a press on one changes which of the others is lit.
pub fn light_lit(window: &adw::ApplicationWindow) {
    let player = ui::preview_player();
    let lits = crate::tab_states::preview_lits(&crate::cut_screen::Preview {
        cut_only: player.cut_only,
        reviewing: player.reviewing,
    });
    let buttons = [
        ui::play_recording_button(window),
        ui::play_cut_button(window),
        ui::review_cuts_button(window),
    ];
    for (button, lit) in buttons.into_iter().zip(lits) {
        if let Some(button) = button {
            if lit {
                button.add_css_class("suggested-action");
            } else {
                button.remove_css_class("suggested-action");
            }
        }
    }
}

thread_local! {
    static SAID_NO_FILE: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn no_file_line(base: &str) -> String {
    format!("!!! preview: {base} names no file of the project -- its scenes are shown as still frames, with no sound")
}

fn say_no_file(base: &str) {
    let first = SAID_NO_FILE.with(|said| {
        let mut said = said.borrow_mut();
        let first = !said.iter().any(|each| each == base);
        if first {
            said.push(base.to_string());
        }
        first
    });
    if first {
        crate::ui::window_logs::log_line(&no_file_line(base));
    }
}
