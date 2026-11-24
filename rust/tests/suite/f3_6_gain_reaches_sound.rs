// F3.6 S5 (`applied in the preview even while paused`, `overlapping gains multiply`) — the gain reaches SOUND.
//
// `tests/suite/volume_form_widgets.rs` proves the form: its five fields, the refusal, the landed answer's status line and one ↶
// taking the record back. `tests/suite/cut_volume_hand.rs` proves `fx_volume`'s arithmetic. Neither proves the clause
// this file is about, because until now nothing consumed the answer at all: `ui::paused_preview_gain` had no
// caller, so a parked red line inside a raised passage computed 2.0 and told nobody. What closes that gap is
// `ui::cut_volume_hear::apply_paused_gain` handing the number to the footage leg, and the only honest proof of
// a hand is the receiving player: here the built-in player (`play_built_in`, a real `playbin` over a real clip),
// whose volume PROPERTY this test reads back. (Until 2026-11-19 the receiver was a named player program's
// `--volume` argv; the footage plays only through the built-in player now.)
//
// One `#[test]`, ordered blocks: the player's pipeline belongs to the thread the window runs on.

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use adw::prelude::*;

use naivepost::cut::{Cut, Fx};
use naivepost::cut_hear;
use naivepost::cut_line::LinePos;
use naivepost::fx_volume;
use naivepost::play_back;
use naivepost::ui;

use crate::common;
use common::{cut_page_unpainted as cut_page, entry, settle, status_text};

static RAN_PAUSED: AtomicBool = AtomicBool::new(false);
static RAN_MULTIPLY: AtomicBool = AtomicBool::new(false);
static RAN_CEILING: AtomicBool = AtomicBool::new(false);
static RAN_SILENT: AtomicBool = AtomicBool::new(false);
static RAN_UNDO: AtomicBool = AtomicBool::new(false);
static RAN_WIRE: AtomicBool = AtomicBool::new(false);
static RAN_SCENE_MUTE: AtomicBool = AtomicBool::new(false);

/// A second inside every passage this file builds, comfortably past any fade and before any fade-out.
const AT: f64 = 10.0;

/// Bounded wait for what the player holds: no bare sleep, and the loop exits the moment the value is there.
fn wait_until(what: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        if what() {
            return true;
        }
        settle();
        std::thread::sleep(Duration::from_millis(20));
    }
    what()
}

/// A real 12 s clip with sound, so the built-in player has a file to hold and `AT` lies inside it.
fn write_tape(tape: &std::path::Path) {
    let made = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=160x90:rate=5:duration=12",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=12",
            "-shortest",
        ])
        .arg(tape)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the test clip was written");
}

/// Hand the built-in player the tape, paused at `at`: a gain is asked of the player that holds a file, which ▶
/// establishes in the app before its tick hands one.
fn cue_footage(tape: &str, at: f64) {
    assert!(
        naivepost::play_built_in::available(),
        "this box has GStreamer with playbin and gtk4paintablesink"
    );
    naivepost::play_built_in::cue(tape, at, false).expect("the built-in player took the tape");
}

/// The player's volume property as the app rounds a gain (`{:.3}`), or nothing before a pipeline exists.
fn asked_volume() -> Option<String> {
    naivepost::play_built_in::volume_for_test().map(spoken)
}

/// Wait for the loudness this second deserves, and fail with what the player DOES hold if it never arrives.
fn wait_for_volume(want: &str) {
    let ok = wait_until(|| asked_volume().as_deref() == Some(want));
    assert!(
        ok,
        "the player was never set to volume {want}; it holds {:?}",
        asked_volume()
    );
}

/// The gain the slider holds by default: full, i.e. `cut_hear::VOLUME_DEFAULT`, so a passage untouched by any
/// volume record is asked for at exactly that number.
fn slider_gain() -> f64 {
    ui::preview_volume()
}

/// How the player must be asked for a gain: three decimals, the app's own rounding.
fn spoken(gain: f64) -> String {
    format!("{:.3}", gain)
}

/// A volume record over `AT`, built the way `fx_volume::apply` builds one (so the numbers are the record's, not
/// a fixture's), from a percent rather than a factor.
fn volume(percent: f64, dur: f64) -> Fx {
    fx_volume::apply(&fx_volume::Form {
        t: AT - 1.0,
        percent,
        dur,
        trans: 0.0,
        tout: 0.0,
        curve: String::new(),
    })
    .expect("a volume record over the parked second")
}

fn round(app: &adw::Application) {
    let root = naivepost::startup::session_dir(
        &std::env::temp_dir().join(format!("np-f36-sound-{}", std::process::id())),
    );
    std::fs::create_dir_all(&root).expect("root");
    std::env::set_current_dir(&root).expect("cwd pinned to this root");
    let tape = root.join("tape.mkv");
    write_tape(&tape);

    // --- S5: a PAUSED line inside a raised passage is heard at that loudness --------------------------
    // The window is on the Cut page with a plain cut; the footage leg is started through the program's own cue
    // door, and the transport is left NOT playing, which is the state §S5 names.
    let window = cut_page(app, &Cut::default());
    assert!(
        !ui::preview_player().transport.playing,
        "this check is about the PAUSED case, so the transport must be still"
    );
    let tape_text = tape.display().to_string();
    cue_footage(&tape_text, AT);
    // A loudness nobody asks for, so the baseline below is the line's own ask and not the player's default.
    play_back::set_volume(0.123);
    let flat = spoken(slider_gain());
    // Baseline: with nothing over the second the ask is the slider's own level, and moving the line asks it
    // even there.
    ui::set_line_position(&window, LinePos { t: AT });
    settle();
    wait_for_volume(&flat);

    let mut cut_ = ui::window_preview::newest_review_cut();
    cut_.fx.push(volume(200.0, 4.0));
    ui::seed_review_cut(&cut_);
    // The line moves INSIDE the raised passage while paused: this is the press §S5 is about.
    ui::set_line_position(&window, LinePos { t: AT });
    settle();
    wait_for_volume(&spoken(fx_volume::DEFAULT_GAIN));
    RAN_PAUSED.store(true, Ordering::SeqCst);

    // --- S5: overlapping gains MULTIPLY ---------------------------------------------------------------
    // A second record over the same seconds, deliberately starting earlier so the line's move alone cannot be
    // what changes the answer: 200 % × 150 % is 3.0, not 2.5 and not whichever was placed last.
    let mut both = ui::window_preview::newest_review_cut();
    both.fx.push({
        let mut second = volume(150.0, 8.0);
        second.t = AT - 4.0;
        second
    });
    ui::seed_review_cut(&both);
    ui::set_line_position(&window, LinePos { t: AT });
    settle();
    let product = fx_volume::DEFAULT_GAIN * fx_volume::gain_of_percent(150.0);
    wait_for_volume(&spoken(product));
    RAN_MULTIPLY.store(true, Ordering::SeqCst);

    // --- S5: the ceiling is playbin's, not the multiplication's --------------------------------------
    // Two big lifts would multiply past what the volume property takes; the ask stops at `cut_hear::MAX_GAIN`.
    let mut huge = ui::window_preview::newest_review_cut();
    huge.fx.push(volume(1000.0, 6.0));
    ui::seed_review_cut(&huge);
    ui::set_line_position(&window, LinePos { t: AT });
    settle();
    wait_for_volume(&spoken(cut_hear::MAX_GAIN));
    RAN_CEILING.store(true, Ordering::SeqCst);

    // --- S5: silence is an ask too ---------------------------------------------------------------------
    // A passage recorded too loudly is turned down to nothing; §A.6 counts 0 % as silence, and silence that
    // never reaches the player is just a quieter bug.
    let mut quiet = ui::window_preview::newest_review_cut();
    quiet.fx = vec![volume(0.0, 6.0)];
    ui::seed_review_cut(&quiet);
    ui::set_line_position(&window, LinePos { t: AT });
    settle();
    wait_for_volume("0.000");
    RAN_SILENT.store(true, Ordering::SeqCst);

    // --- S5: ↶ puts the recorded loudness back ---------------------------------------------------------
    // Undo took the record away, so the second is the slider's own again. Asked through the same move-the-line
    // door, because that is the only way a person finds out.
    let mut plain = ui::window_preview::newest_review_cut();
    plain.fx.clear();
    ui::seed_review_cut(&plain);
    ui::set_line_position(&window, LinePos { t: AT });
    settle();
    wait_for_volume(&flat);
    RAN_UNDO.store(true, Ordering::SeqCst);

    // --- the wire: the typed percent is the number the player gets ----------------------------------------
    // Mark a band, open the form the way the dropdown row does, type a percent into the field and let it land
    // after the form's pause (F3.8 S5: no Apply) — and read the result off the player rather than off a slot. This is the half no widget test can see:
    // `volume_form_widgets.rs` already pins the status line and the record, so nothing is repeated here except
    // the sentence that says WHY the gain is safe to try, checked once to tie the two halves together.
    {
        let wired = cut_page(app, &Cut::default());
        let band = ui::draw_selection(
            &wired,
            naivepost::cut_select::Surface::SelectionBand,
            None,
            AT - 1.0,
            AT + 3.0,
        );
        assert!(band.is_some(), "the band was drawn");
        settle();
        ui::line_step_button(&wired, "effect-item-volume")
            .expect("the cut toolbar offers Volume")
            .emit_by_name::<()>("clicked", &[]);
        settle();
        let typed = 300.0;
        entry(&wired, "volume-field-percent").set_text(&format!("{typed:.0}"));
        common::wait_until("the typed percent landed as a volume record", || {
            ui::window_preview::newest_review_cut()
                .fx
                .iter()
                .any(|fx| fx.kind == "volume")
        });
        assert!(
            status_text(&wired).contains(fx_volume::PICTURE_UNTOUCHED),
            "the landed answer's own sentence ties the record to this file's claim: {}",
            status_text(&wired)
        );
        // The record exists (the form's job) and the line lands inside it (this file's job): the percent typed into
        // the field is the number the player is asked for, multiplied by the slider it was applied under.
        let placed_cut = ui::window_preview::newest_review_cut();
        let placed = placed_cut
            .fx
            .iter()
            .find(|fx| fx.kind == "volume")
            .expect("the typed percent put a volume record on the cut");
        ui::set_line_position(&wired, LinePos { t: AT });
        settle();
        let expected = cut_hear::mix_gain(slider_gain(), placed.gain);
        wait_for_volume(&spoken(expected));
        assert!(
            (placed.gain - fx_volume::gain_of_percent(typed)).abs() < 1e-9,
            "the record carries the percent that was typed, not a rounded guess"
        );
        RAN_WIRE.store(true, Ordering::SeqCst);
        play_back::halt();
        wired.close();
    }

    // --- F2.5: a scene its badge silences is heard at 0, by ▶ and by ▶✂ alike -------------------------
    // A heard scene up to AT and a silenced one after it; each preview plays across the seam on its own tick,
    // and the player must go to 0 there, as the render leaves that scene's sound out. (2026-11-23: ▶'s tick had
    // asked the player nothing since the cut's lanes went, and ▶✂ never asked the scene's mute at all.)
    // Its own window: a preview's ticks belong to the newest one, and the wire block's has just closed.
    let seamed = cut_page(
        app,
        &Cut {
            segs: vec![
                naivepost::cut::Seg {
                    s: 0.0,
                    e: AT,
                    ..Default::default()
                },
                naivepost::cut::Seg {
                    s: AT,
                    e: 12.0,
                    mute: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    for cut_only in [false, true] {
        let from = AT - 0.3;
        ui::set_line_position(&seamed, LinePos { t: from });
        settle();
        wait_for_volume(&flat);
        naivepost::play_built_in::cue(&tape_text, from, true).expect("the tape plays");
        ui::set_preview_state(
            cut_only,
            false,
            naivepost::run::Transport {
                playing: true,
                started: true,
            },
        );
        let ok = wait_until(|| asked_volume().as_deref() == Some("0.000"));
        assert!(
            ok,
            "{} played the silenced scene at {:?}",
            if cut_only {
                "\u{25b6}\u{2702}"
            } else {
                "\u{25b6}"
            },
            asked_volume()
        );
        play_back::halt();
        ui::set_preview_state(false, false, Default::default());
    }
    seamed.close();
    RAN_SCENE_MUTE.store(true, Ordering::SeqCst);

    play_back::halt();
    window.close();
}

#[test]
fn f3_6_s5_the_gain_reaches_sound() {
    // Pin cwd to our own temp root BEFORE anything builds: the press resolves the project through
    // `startup::session_dir(current_dir())`, and leaving it at `rust/` writes a stray session folder into the repo.
    let root = naivepost::startup::session_dir(
        &std::env::temp_dir().join(format!("np-f36-sound-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("root");
    std::env::set_current_dir(&root).expect("cwd pinned to this root");

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(round);
        app.run_with_args::<&str>(&[]);
    });

    let missing = [
        (RAN_PAUSED.load(Ordering::SeqCst), "paused"),
        (RAN_MULTIPLY.load(Ordering::SeqCst), "multiply"),
        (RAN_CEILING.load(Ordering::SeqCst), "ceiling"),
        (RAN_SILENT.load(Ordering::SeqCst), "silent"),
        (RAN_UNDO.load(Ordering::SeqCst), "undo"),
        (RAN_WIRE.load(Ordering::SeqCst), "wire"),
        (RAN_SCENE_MUTE.load(Ordering::SeqCst), "scene mute"),
    ]
    .iter()
    .filter(|(ran, _)| !*ran)
    .map(|(_, name)| *name)
    .collect::<Vec<_>>();
    assert!(missing.is_empty(), "blocks that never ran: {missing:?}");
}
