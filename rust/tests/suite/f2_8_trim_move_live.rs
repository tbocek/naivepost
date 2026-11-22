//! F2.8 (Trim) — the page's half of the flow: a trim actually landing in cut.json at the edge the picture is
//! asked for, and the running player re-seeked at most every `cut_trim::SCRUB_MS`.
//!
//! `tests/suite/cut_trim_move.rs` pins the rules in `cut_trim`; `tests/suite/cut_trim_move_widgets.rs` pins
//! that a drag arrives. (The right-drag slide this file also covered was removed 2026-11-19.)
//!
//! ONE application, one `connect_activate`, exactly one window `#[test]`: the check mutates process-shared
//! state (this window's cut slot, the session recording list and the cwd the session is resolved from).
//!
//! The strip draws at `ui::cut_view::strip_pps()` = `ZOOM_AT_OPEN (4 px/s).clamp(floor_pps(450 px view),
//! ZOOM_MAX)`, and `floor_pps` is `450 / (the merged tape's seconds)` — so the tape this file seeds (70 s +
//! 50 s = 120 s merged) floors at 3.75 and leaves the zoom at EXACTLY 4 px/s.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{self, Cut, Lane, Seg};
use naivepost::cut_trim::{self, Border};
use naivepost::shell::Page;
use naivepost::timeline::Recording;
use naivepost::ui;
use naivepost::ui::cut_trim_press;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, settle};

static RAN_PERSIST: AtomicBool = AtomicBool::new(false);

/// The strip's pixels-per-second, pinned to §2's open zoom by the tape lengths documented above.
const PPS: f64 = naivepost::cut_screen::ZOOM_AT_OPEN;

fn footage(s: f64, e: f64) -> Seg {
    Seg {
        s,
        e,
        cam: 0,
        ..Default::default()
    }
}

fn lane(name: &str, at: f64, dur: f64) -> Lane {
    Lane {
        name: name.into(),
        src: format!("project:sources/{name}.wav"),
        at,
        dur,
        ..Default::default()
    }
}

fn recording(base: &str, start: f64, end: f64) -> Recording {
    Recording {
        base: base.into(),
        start,
        end,
    }
}

/// The session's tape: the lecture take over the cut's own footage plus a second take past it. Together they
/// merge to 120 s, which is what holds the strip at 4 px/s (see the module note).
fn tape() -> Vec<Recording> {
    vec![
        recording("lecture", 0.0, 70.0),
        recording("cam9", 90.0, 140.0),
    ]
}

/// Three scenes plus two separate lanes. Both plates (96..116 s, 120..140 s) lie past the last scene, so a
/// press inside one is far from any clip border.
fn lanes_cut() -> Cut {
    Cut {
        segs: vec![footage(0.0, 9.5), footage(10.0, 30.0), footage(40.0, 70.0)],
        lanes: vec![lane("mic-main", 96.0, 20.0), lane("mic-boom", 120.0, 20.0)],
        ..Default::default()
    }
}

/// A project folder of our own with the `session.naivepost` layout the save doors write into: the doors save
/// through `std::env::current_dir()`, so a persistence check pins the cwd here and reads the same file back.
fn stage(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("naivepost-f28live-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let session = naivepost::startup::session_dir(&root);
    std::fs::create_dir_all(session.join("cut")).expect("a session cut folder");
    std::fs::create_dir_all(session.join("prepare")).expect("a session prepare folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
    root
}

/// What the doors wrote, read back through the same loader the app uses at open.
fn saved_cut() -> Cut {
    let tree = naivepost::layout::Tree::new(naivepost::startup::session_dir(
        &std::env::current_dir().expect("a cwd"),
    ))
    .expect("the staged folder is a project");
    cut::load(&tree).expect("cut.json parses")
}

/// A window on the Cut page over a staged project: `seeded` as its live cut, `recordings` as the tape the page
/// lays out. Returns the
/// zoom the strip really drew at so a check converts seconds with THAT number.
fn cut_window(
    app: &adw::Application,
    tag: &str,
    seeded: &Cut,
    recordings: &[Recording],
) -> (adw::ApplicationWindow, f64) {
    stage(tag);
    release_last_window();
    let mut model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    model.sources = vec![naivepost::project::Source {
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
    ui::set_session_recordings(recordings);
    ui::seed_review_cut(seeded);
    settle();
    let pps = naivepost::ui::cut_view::strip_pps();
    assert!(
        (pps - PPS).abs() < 1e-9,
        "this file's pixels are `{PPS}` px/s; the strip drew at {pps}, so the tape no longer merges to 120 s"
    );
    (window, pps)
}

/// S1 persistence: a trim's trimmed seconds are IN cut.json, so a reopen reads them back, and the second the
/// picture is asked for is the edge the cut holds.
fn f2_8_s1_a_trim_survives_reopen(app: &adw::Application) {
    let cut_ = lanes_cut();
    let tape = tape();
    let (window, _pps) = cut_window(app, "persist", &cut_, &tape);
    let landed = ui::press_trim_border(&window, 0, Border::Start, 1.25);
    // S1's other half, measured where it is decided: the second the picture must show is the second the CUT
    // holds after the write, not the pixel the pointer happened to reach.
    let edge = cut_trim_press::edge_second(0, Border::Start);
    assert!(
        (edge - landed).abs() < 1e-9,
        "the edge the picture must show is the edge the cut holds, not the pixel the pointer reached: {edge} vs {landed}"
    );
    settle();

    let on_disk = saved_cut();
    assert!(
        (on_disk.segs[0].s - landed).abs() < 1e-9,
        "the trimmed seconds are in the file: file {} vs landed {landed}",
        on_disk.segs[0].s
    );
    assert!(
        (on_disk.segs[0].s - 1.25).abs() < 1e-9,
        "at the edge the hand asked for: {}",
        on_disk.segs[0].s
    );
    drop(window);
}

/// S1 ("picture scrubs live (throttled)"): the running picture is re-seeked at most once per
/// `cut_trim::SCRUB_MS`, so a drag that fires an update per mouse-move event does not spend one accurate seek
/// — and one pipeline flush — per pixel. The throttle is the whole of S1's "live" rule that lives in `src` as
/// a pure decision, so it is checked here as one; what the seek is pointed AT is `edge_second`, asserted in
/// [`f2_8_s1_a_trim_survives_reopen`] against the seconds the cut actually holds.
#[test]
fn f2_8_s1_a_live_scrub_is_offered_at_most_one_seek_per_scrub_window() {
    let first = cut_trim::scrubs(None, 50);
    let too_soon = cut_trim::scrubs(Some(0), 50);
    let due = cut_trim::scrubs(Some(0), cut_trim::SCRUB_MS);
    println!(
        "SCRUB THROTTLE: never-scrubbed={first} at 50 ms={too_soon} at {} ms={due}",
        cut_trim::SCRUB_MS
    );
    assert!(first, "a drag that has not scrubbed yet always does");
    assert!(
        !too_soon,
        "and {} ms after a seek the picture waits",
        cut_trim::SCRUB_MS
    );
    assert!(
        due,
        "one SCRUB_MS window later it goes again — exactly one seek per window"
    );
}

// The live-player leg of S1 — the running built-in player sought to the edge (`cut_trim_press::scrub_picture`)
// — is NOT covered by this file: it needs a playing preview over a session file on disk.

#[test]
fn f2_8_s1_the_page_writes_what_a_trim_landed_on() {
    let app = adw::Application::builder()
        .application_id("org.naivepost.F2_8Live")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    naivepost::ui::cut_view::hold_open_zoom_for_test(true);
    app.connect_activate(|app| {
        f2_8_s1_a_trim_survives_reopen(app);
        RAN_PERSIST.store(true, Ordering::SeqCst);
        app.quit();
    });
    app.run_with_args::<String>(&[]);
    assert!(
        RAN_PERSIST.load(Ordering::SeqCst),
        "the persistence check never ran"
    );
}
