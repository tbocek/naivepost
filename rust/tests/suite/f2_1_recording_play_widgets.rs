//! F2.1 through the widgets, on top of what part 1 wired: a real click hands the press REAL filmed runs,
//! starts and stops the preview, and the button wears ⏸ while our preview runs. (Removed 2026-11-19: the checks
//! on a named player program's argv; the footage plays only through the built-in player, which
//! `tests/suite/f2_1_built_in_player.rs` drives over a real file.)
//!
//! One application, one `connect_activate`, exactly one `#[test]`: every check moves process-shared state
//! (the window's player slot, its cut slot, the cwd the session is resolved from), so they run in sequence in this binary alone — the arrangement `tests/suite/cut_play_recording_widgets.rs` uses.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::play_back;
use naivepost::project::Source;
use naivepost::shell::Page;
use naivepost::timeline::Recording;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, settle};

static RAN_S3: AtomicBool = AtomicBool::new(false);
static RAN_LABEL: AtomicBool = AtomicBool::new(false);
static RAN_S1: AtomicBool = AtomicBool::new(false);

/// The tape this round plays: two minutes of `lecture.mkv`, filmed whole.
const TAPE_END: f64 = 120.0;

fn main_round() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            check_s3_a_press_gives_the_window_real_filmed_runs(app);
            RAN_S3.store(true, Ordering::SeqCst);
            check_the_button_wears_the_pause_label(app);
            RAN_LABEL.store(true, Ordering::SeqCst);
            check_s1_switches_and_carries_on(app);
            RAN_S1.store(true, Ordering::SeqCst);
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
}

/// A root whose session folder holds a real footage file, with the cwd pinned there — that is where the
/// press resolves `project:sources/…` from, exactly as `tests/suite/f1_7_describe_press_widgets.rs` pins it.
fn pin_session(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("naivepost-f21w-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = naivepost::startup::session_dir(&root);
    std::fs::create_dir_all(dir.join("sources")).expect("session + sources folders");
    std::fs::write(dir.join("sources/lecture.mkv"), b"mkv-bytes").expect("the recording");
    std::env::set_current_dir(&root).expect("cwd pinned to the session root");
    root
}

/// A Cut-page window over a session whose tape is `project:sources/lecture.mkv`, whole and filmed.
fn cut_window(app: &adw::Application, tag: &str) -> (adw::ApplicationWindow, PathBuf) {
    let root = pin_session(tag);
    let mut model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    model.sources = vec![Source {
        path: "project:sources/lecture.mkv".into(),
        footage: true,
        narrator: 0,
        sepvoice: false,
        tracks: vec![],
        sound_off: false,
        sound_from: Vec::new(),
        group: String::new(),
        clip: false,
    }];
    release_last_window();
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    assert_eq!(
        ui::state(&window).page,
        Page::Cut,
        "the Cut tab is live with footage"
    );
    ui::set_session_recordings(&[Recording {
        base: "lecture".into(),
        start: 0.0,
        end: TAPE_END,
    }]);
    settle();
    (window, root)
}

/// S2/S3: the press got REAL runs, so it played instead of refusing. The old code handed an empty list
/// here, so this press could only ever answer "nothing was filmed".
fn check_s3_a_press_gives_the_window_real_filmed_runs(app: &adw::Application) {
    let (window, _root) = cut_window(app, "runs");
    ui::set_playhead(&window, 0.0);
    let button = ui::play_recording_button(&window).expect("the Cut page's ▶");
    button.emit_by_name::<()>("clicked", &[]);
    settle();

    let player = ui::preview_player();
    assert!(
        player.transport.playing,
        "with real runs the press plays, it does not refuse"
    );
    // The second press pauses: the transport clears.
    button.emit_by_name::<()>("clicked", &[]);
    settle();
    assert!(
        !ui::preview_player().transport.playing,
        "the second click paused it"
    );
    assert!(!play_back::running(), "and nothing plays");
    window.close();
    settle();
}

/// Inventory §D's three-▶ rule on THIS button: it wears ⏸ only while our preview runs, and comes back to
/// ▶ when it stops. The run bar's ▶ keeps its own icon swap; this face belongs to the preview.
fn check_the_button_wears_the_pause_label(app: &adw::Application) {
    let (window, _root) = cut_window(app, "label");
    let button = ui::play_recording_button(&window).expect("▶");
    assert!(
        button.label().is_some_and(|l| l.starts_with('\u{25b6}')),
        "at rest it says ▶: {:?}",
        button.label()
    );
    button.emit_by_name::<()>("clicked", &[]);
    settle();
    assert!(
        button.label().is_some_and(|l| l.contains('\u{23f8}')),
        "while our preview runs it wears the pause glyph: {:?}",
        button.label()
    );
    button.emit_by_name::<()>("clicked", &[]);
    settle();
    assert!(
        button.label().is_some_and(|l| l.starts_with('\u{25b6}')),
        "paused, it says ▶ again: {:?}",
        button.label()
    );
    play_back::halt();
    window.close();
    settle();
}

/// S1 through the widget: from the ✂ preview, ▶ switches back and CARRIES ON — the transport it found
/// playing stays playing, and the sentence is §D's. The window opens with the cut previewed (the ✂ face),
/// so `cut_only` is read back as false rather than poked: the press itself is what changes it.
fn check_s1_switches_and_carries_on(app: &adw::Application) {
    let (window, _root) = cut_window(app, "switch");
    ui::set_preview_state(
        true,
        false,
        naivepost::run::Transport {
            playing: true,
            started: true,
        },
    );
    assert!(
        ui::preview_player().cut_only,
        "the ✂ preview is showing to start with"
    );
    let button = ui::play_recording_button(&window).expect("▶");
    button.emit_by_name::<()>("clicked", &[]);
    settle();
    let after = ui::preview_player();
    assert!(!after.cut_only, "the preview is the recording now");
    assert!(
        after.transport.playing,
        "\"already playing: carry on\" — it did not stop"
    );
    assert!(
        common::status_text(&window).contains("preview is the recording again"),
        "and says so: {:?}",
        common::status_text(&window)
    );
    // And because ours is now the running preview, the button wears ⏸ rather than lying about ▶.
    assert!(
        button.label().is_some_and(|l| l.contains('\u{23f8}')),
        "the face followed the switch"
    );
    play_back::halt();
    window.close();
    settle();
}

#[test]
fn f2_1_s3_a_press_gives_the_window_real_filmed_runs_and_starts_the_player() {
    main_round();
    assert!(RAN_S3.load(Ordering::SeqCst), "the runs half ran");
    assert!(RAN_LABEL.load(Ordering::SeqCst), "the label half ran");
    assert!(RAN_S1.load(Ordering::SeqCst), "the switch half ran");
}
