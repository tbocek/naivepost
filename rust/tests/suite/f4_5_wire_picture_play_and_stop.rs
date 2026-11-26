//! F4.5 S1/S6 over a socket: the page's own `press_preview_picture` / `press_preview_stop` against a real window, with
//! a fake audio.cpp answering the health probe and the speech POST. One scenario per binary.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::Seg;
use naivepost::narration::Entry;
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use crate::suite::speak_tts_wire_harness as harness;

use common::{hold_last_window, release_last_window, settle};

static RAN_PLAY: AtomicBool = AtomicBool::new(false);
static RAN_STOP: AtomicBool = AtomicBool::new(false);
static RAN_SAW_REQUESTS: AtomicBool = AtomicBool::new(false);

fn run_round(app: &adw::Application) {
    let script = harness::Script::healthy();
    let fake = harness::fake_audio(script);
    let fixture = harness::fixture("s1s6-play-and-stop");
    harness::point_at(&fake.url());
    harness::point_model_at("index-tts2");
    // `/bin/true` players: a long-lived stub kept this binary at 60 s+; the setting is the app's own seam (§02#1).
    unsafe {
        std::env::set_var("NAIVEPOST_PICTURE_PLAYER", "/bin/true");
        std::env::set_var("NAIVEPOST_VOICE_PLAYER", "/bin/true");
    }
    // A cut with two clips and three lines. The first line's take is the one the fake will serve.
    let segs = vec![
        Seg {
            s: 0.0,
            e: 10.0,
            ins: "a.mp4".into(),
            dur: 10.0,
            ..Default::default()
        },
        Seg {
            s: 10.0,
            e: 20.0,
            ins: "b.mp4".into(),
            dur: 10.0,
            ..Default::default()
        },
    ];
    // The play seam reads the cut off disk, and S1 needs a footage row whose file exists, or nothing spawns.
    naivepost::cut::save(
        &naivepost::cut::Cut {
            segs: segs.clone(),
            ..Default::default()
        },
        &fixture.tree,
    )
    .expect("cut written");
    std::fs::write(fixture.root.join("cam0.mp4"), b"stub footage").expect("footage on disk");
    let project = naivepost::project::Project {
        sources: vec![naivepost::project::Source {
            path: "cam0.mp4".into(),
            footage: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    naivepost::project::save(&project, fixture.tree.dir()).expect("project written");
    harness::write_reference(&fixture, b"RIFF fake voice reference");
    let entries = vec![
        Entry {
            s: 0.0,
            e: 10.0,
            at: 0.5,
            text: "first line".into(),
            emotion: String::new(),
            pos: String::new(),
            roll: 0,
        },
        Entry {
            s: 10.0,
            e: 20.0,
            at: 0.5,
            text: "second line".into(),
            emotion: String::new(),
            pos: String::new(),
            roll: 0,
        },
        Entry {
            s: 20.0,
            e: 30.0,
            at: 0.5,
            text: "third line".into(),
            emotion: String::new(),
            pos: String::new(),
            roll: 0,
        },
    ];

    release_last_window();
    let window = ui::build_window(app, &project, "Narrate");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Narrate)
        .expect("the shell has a Narrate tab")
        .emit_by_name::<()>("clicked", &[]);
    settle();

    ui::set_state(ui::NarrateState {
        entries: entries.clone(),
        segs: segs.clone(),
        takes: vec![],
        voice: String::new(),
        pitch: 0.0,
        // Inside a kept clip: a playhead past the last clip answers S1's uncovered refusal instead.
        session: 5.0,
        cut_at: 1.0,
        length: 30.0,
        clips: 2,
        unwritten: 0,
        off_cut: 0,
        has_cut: true,
        has_timeline: true,
        narrators: 1,
        voice_files: vec!["warm.wav".into()],
        recording_covers_clip: true,
        playing: false,
        started: false,
        busy: false,
        sample_busy: false,
        covered_spans: vec![],
        language: "en".to_string(),
    });
    ui::refresh(&window);
    settle();

    // S1: the page's own play seam (`narrate-picture` is a bare DrawingArea); its returned sentence is asserted, as
    // the status label has a second writer, the preview's tick.
    let play_said = ui::narrate_page::press_preview_picture(&window);
    settle();
    assert!(
        play_said.contains("playing")
            || play_said.contains("synthesizing")
            || play_said.contains("line"),
        "the play seam started something over the socket: {play_said}"
    );
    RAN_PLAY.store(true, Ordering::SeqCst);

    // S2: the take is asked on a worker when the preview's tick reaches the line: turn the loop until the fake speaks.
    let mut seen = Vec::new();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while std::time::Instant::now() < until
        && !seen
            .iter()
            .any(|asked: &harness::Seen| asked.path == "/v1/audio/speech")
    {
        for _ in 0..50 {
            glib::MainContext::default().iteration(false);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        seen.extend(fake.rest());
    }

    // S6: the page's own stop seam, the one ⏹ calls.
    let stopped_said = ui::narrate_page::press_preview_stop(&window);
    settle();
    assert_eq!(
        stopped_said,
        naivepost::narrate_preview::HANDED_BACK,
        "⏹ handed ▶ back to the step"
    );
    RAN_STOP.store(true, Ordering::SeqCst);

    seen.extend(fake.rest());
    let paths: Vec<&str> = seen.iter().map(|asked| asked.path.as_str()).collect();
    assert!(
        paths.iter().any(|path| path.ends_with("/health")),
        "the preview probed the server's health: {paths:?}"
    );
    assert!(
        paths.iter().any(|path| path.ends_with("/v1/audio/speech")),
        "and asked it to speak the missing line: {paths:?}"
    );
    RAN_SAW_REQUESTS.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

#[test]
fn f4_5_s1_s6_wire_picture_play_and_stop() {
    common::pin_private_cwd();
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(run_round);
        // Our own argv: handing cargo-test's flags to libgio aborts before activate runs.
        app.run_with_args(&["naivepost"]);
    });
    assert!(
        RAN_PLAY.load(Ordering::SeqCst)
            && RAN_STOP.load(Ordering::SeqCst)
            && RAN_SAW_REQUESTS.load(Ordering::SeqCst),
        "the F4.5 wire round-trip never completed"
    );
}
