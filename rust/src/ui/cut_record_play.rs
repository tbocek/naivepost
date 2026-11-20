//! F2.1's page half: what ▶ does after [`crate::preview`] has decided what the press means.

use adw::prelude::*;

use crate::narrate_preview_media::file_stem;
use crate::preview::{self, Press};
use crate::ui::cut_folds;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::window::log_line;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};
use crate::{layout, play_back, timeline, ui};

/// The label the toolbar ships (§1's transport table): ▶ while nothing of ours runs.
pub const PLAY_LABEL: &str = crate::cut_screen::PLAY_GLYPH_RECORDING;
/// Inventory §D's three-▶ rule: "each wears ⏸ only while its thing runs".
pub const PAUSE_LABEL: &str = "\u{23f8}";

pub fn runs_now() -> Vec<(f64, f64)> {
    timeline::filmed_runs(&cut_folds::page_recordings())
}

fn source_file(base: &str) -> Option<String> {
    recording_file(base).map(|path| path.to_string_lossy().into_owned())
}

/// The file on disk a recording (by its base, the file's stem) is played and pictured from: the
/// open project's source of that name, resolved by §2's one path rule.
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

/// How near the line must be to the player's own second to be the player's move rather than a
/// person's: two ticks.
const SAME_SECOND_S: f64 = 0.25;

/// F2.1 through the built-in player: the recording the picture shows at session second `at`, from
/// that second of its file, playing or held on the frame, on the preview's own picture.
pub fn play_in_preview(window: &adw::ApplicationWindow, at: f64, play: bool) -> bool {
    if !crate::play_built_in::available() {
        say_unavailable_once();
        return false;
    }
    // F3.13 (2026-11-20): `local` is the second of the file the picture shows — on by the lead of a shift that moves
    // the picture; the moved sound ([`apply_audio_shift`]) brings the camera's sound back onto the session clock.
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
    // The file starts at `at - local` on the session clock; the wanted silence goes on its clock before it decodes.
    // Only ▶✂ silences past a stretch's end; ▶ plays everything, cuts and all.
    let cutting = crate::ui::preview_player().cut_only;
    let silence = WANTED_SILENCE
        .with(|cell| cell.get())
        .filter(|_| cutting)
        .map(|t| t - (at - local));
    // F2.2 S5: the jump the spare was prerolled for — the pipelines swap, nothing reloads, and the picture never shows
    // the next file's first frame on the way to the seeked one.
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

/// What the log says, once per process, when GStreamer has no `playbin` or no GTK4 sink: no other player
/// stands in for the built-in one (removed 2026-11-19: a named player program in a process of its own).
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
    /// The session second ▶✂ wants the sound silenced from: what the next cue installs before it decodes.
    static WANTED_SILENCE: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
    /// A jump was crossed by swapping the spare in since the tick last asked ([`take_swapped`]).
    static SWAPPED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// F3.13 (2026-11-20): the lead the picture playing was cued at; where the lead changes the picture is cued again.
    static LEAD: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

/// F2.2 S5 through the built-in player: preroll the spare at session second `at` — the recording the picture will
/// show there, at that second of its file, silenced from the end of the kept stretch it starts. Answers whether a
/// pipeline is (or already was) prerolling there.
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

/// Whether a swap crossed a join since this was last asked; the tick reads it once per step.
pub fn take_swapped() -> bool {
    SWAPPED.with(|cell| cell.replace(false))
}

/// Silence the built-in player's sound from this session second on (F2.2 S5). It is what every later cue installs
/// before the pipeline decodes ([`play_in_preview`]); `now` also applies it to the file playing, on its own clock — not
/// at a jump, where the stretch being left must stay silenced until the seek has flushed it.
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
        // The player stops here and the preview falls back to still frames, with no sound: said once per
        // recording, so a camera that goes quiet in the preview names why (10-interview 2026-11-19: a row
        // whose name matched no file of the project played silent with nothing in the log).
        if crate::play_built_in::playing() {
            say_no_file(&recording.base);
        }
        return false;
    };
    let same = crate::play_built_in::file().as_deref() == Some(file.as_str());
    let there = video_second().is_some_and(|stands| (stands - at).abs() < SAME_SECOND_S);
    // A shift that moves the picture starts or ends here: the same file, read at another second.
    let led =
        (crate::ui::cut_picture::picture_lead(at) - LEAD.with(|cell| cell.get())).abs() < 1e-6;
    if same && there && led {
        apply_audio_shift(at);
        return true;
    }
    play_in_preview(window, at, crate::play_built_in::playing())
}

/// F3.13: the audio shift covering session second `at` on the camera the preview shows there, handed to the built-in
/// player's moved sound ([`crate::play_shift`]: a second, sound-only pipeline from picture − delay); 0 where none
/// covers it. Asked at every cue, swap and follow tick, so the sound switches where a shift starts or ends.
pub fn apply_audio_shift(at: f64) -> f64 {
    let cut = crate::ui::window::newest_review_cut();
    let cam = crate::ui::preview_row() as i32;
    let delay = crate::fx_audio_shift::delay_at(&cut.segs, &cut.fx, cam, at);
    crate::play_shift::set_sound_shift(delay);
    delay
}

/// Where the built-in player stands, as a session second: what ▶'s line follows (F2.1 S4).
pub fn video_second() -> Option<f64> {
    let (start, end) = CUT_PAGE.with(|CutPage { in_video: cell, .. }| cell.get())?;
    if crate::play_built_in::ended() {
        return Some(end);
    }
    crate::play_built_in::position().map(|local| start + local)
}

/// [`video_second`] while the built-in player is actually playing in the preview, `None` otherwise:
/// what every preview tick starts its line from, so the line cannot drift from the picture.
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
            // The footage plays only in the preview's own picture (the built-in player). Where GStreamer
            // lacks it, the press says so once in the log and the transport is left alone: the line still
            // moves and every other preview rule still holds, which is the "carry on elsewhere" half of §0.
            play_in_preview(window, *from, true);
        }
        Press::Paused => {
            play_back::halt();
            crate::lane_hear::halt_all();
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

/// The button's face follows the preview's state, never its own memory: ⏸ only while OUR preview
/// runs.
pub fn paint_button(window: &adw::ApplicationWindow) {
    let Some(button) = ui::play_recording_button(window) else {
        return;
    };
    let player = ui::preview_player();
    let [ours_lit, _cut_lit, _review_lit] =
        crate::tab_states::preview_lits(&crate::cut_screen::Preview {
            cut_only: player.cut_only,
            reviewing: player.reviewing,
        });
    set_steady_label(
        &button,
        if ours_lit && player.transport.playing {
            PAUSE_LABEL
        } else {
            PLAY_LABEL
        },
        &[PLAY_LABEL, PAUSE_LABEL],
    );
    light_lit(window);
}

/// Show `text` on a transport button whose face swaps (▶ and ⏸): its label is sized for the largest
/// of `all`, so the swap never resizes the button. ⏸ comes from another font than ▶ and stands a
/// pixel taller, so every press grew or shrank the button by a pixel.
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

/// All three are restated from [`crate::tab_states::preview_lits`] whichever button was painted,
/// because a press on one changes which of the others is lit.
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

/// The line [`follow_in_video`] logs for a row with no file behind it.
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
