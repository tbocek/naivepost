// F3.6 S5 (`applied in the preview even while paused`, `overlapping gains multiply`): the gain reaches sound, read
// back as the volume property of the built-in player (a real `playbin` over a real clip).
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

/// Hand the built-in player the tape, paused at `at`: a gain is asked only of a player that holds a file.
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

fn wait_for_volume(want: &str) {
    let ok = wait_until(|| asked_volume().as_deref() == Some(want));
    assert!(
        ok,
        "the player was never set to volume {want}; it holds {:?}",
        asked_volume()
    );
}

/// Full (`cut_hear::VOLUME_DEFAULT`): a passage no volume record touches is asked for at exactly that.
fn slider_gain() -> f64 {
    ui::preview_volume()
}

fn spoken(gain: f64) -> String {
    format!("{:.3}", gain)
}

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

    // S5: a paused line inside a raised passage is heard at that loudness.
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
    // Baseline: with nothing over the second the ask is the slider's own level.
    ui::set_line_position(&window, LinePos { t: AT });
    settle();
    wait_for_volume(&flat);

    let mut cut_ = ui::window_preview::newest_review_cut();
    cut_.fx.push(volume(200.0, 4.0));
    ui::seed_review_cut(&cut_);
    ui::set_line_position(&window, LinePos { t: AT });
    settle();
    wait_for_volume(&spoken(fx_volume::DEFAULT_GAIN));
    RAN_PAUSED.store(true, Ordering::SeqCst);

    // S5: overlapping gains multiply; the second record starts earlier, so 200 % × 150 % must be 3.0.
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

    // S5: the ask stops at `cut_hear::MAX_GAIN`, the most the volume property takes.
    let mut huge = ui::window_preview::newest_review_cut();
    huge.fx.push(volume(1000.0, 6.0));
    ui::seed_review_cut(&huge);
    ui::set_line_position(&window, LinePos { t: AT });
    settle();
    wait_for_volume(&spoken(cut_hear::MAX_GAIN));
    RAN_CEILING.store(true, Ordering::SeqCst);

    // S5: 0 % is silence (§A.6), and an ask too.
    let mut quiet = ui::window_preview::newest_review_cut();
    quiet.fx = vec![volume(0.0, 6.0)];
    ui::seed_review_cut(&quiet);
    ui::set_line_position(&window, LinePos { t: AT });
    settle();
    wait_for_volume("0.000");
    RAN_SILENT.store(true, Ordering::SeqCst);

    // S5: ↶ takes the record away, so the second is the slider's own again.
    let mut plain = ui::window_preview::newest_review_cut();
    plain.fx.clear();
    ui::seed_review_cut(&plain);
    ui::set_line_position(&window, LinePos { t: AT });
    settle();
    wait_for_volume(&flat);
    RAN_UNDO.store(true, Ordering::SeqCst);

    // The wire: a percent typed into the form lands after its pause (F3.8 S5) and is the number the player gets.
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
        // The typed percent times the slider it was applied under is what the player is asked.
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

    // F2.5: a scene its badge silences is heard at 0 across the seam, by ▶ and ▶✂ alike, as the render leaves it out.
    // Its own window: a preview's ticks belong to the newest one.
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
    // Pin cwd to a temp root before anything builds, or the press writes a session folder into `rust/`.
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
