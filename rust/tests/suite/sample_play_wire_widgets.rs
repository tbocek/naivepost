//! F4.6 S5 through the real widget — the sample's ▶ dials a fake audio.cpp, files the take under
//! `narrate/samples/`, and a second press of the same words is heard from that file with no call.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{Cut, Seg};
use naivepost::layout::Tree;
use naivepost::narration::Entry;
use naivepost::project::{Project, Source};
use naivepost::settings::{self, Conf};
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{
    hold_last_window, narrate_button as button, release_last_window, settle, status_text, widget_in,
};

use crate::suite::speak_tts_wire_harness as harness;
use harness::{fake_audio, wav_bytes, Script};

static RAN_SAMPLE_WIRE: AtomicBool = AtomicBool::new(false);

fn session_tree() -> Tree {
    let dir = naivepost::startup::session_dir(&std::env::current_dir().unwrap());
    Tree::new(&dir).expect("the seeded session folder ends in .naivepost")
}

fn speech_calls(seen: &[harness::Seen]) -> usize {
    seen.iter()
        .filter(|seen| seen.path == "/v1/audio/speech")
        .count()
}

fn run_round(app: &adw::Application) {
    let root = std::env::temp_dir().join(format!("np-f46-s5-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("config")).expect("config root");
    std::fs::create_dir_all(root.join("data")).expect("data root");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
        // `voice_program()` falls back to this when settings name no `preview.voicePlayer`; a real child is spawned.
        std::env::set_var("NAIVEPOST_VOICE_PLAYER", "/bin/true");
    }

    let audio = fake_audio(Script::healthy());
    let paths = settings::from_environment().expect("settings folder from the pinned env");
    let mut conf = Conf::default();
    conf.audio_server = audio.url();
    settings::save(&paths, &conf).expect("the fake address is what the Settings now say");

    let tree = session_tree();
    let mut project = Project::default();
    project.policy.language.value = "en".to_string();
    project.sources.push(Source {
        path: "/media/lecture.mkv".into(),
        footage: true,
        narrator: 1,
        ..Default::default()
    });
    naivepost::project::save(&project, tree.dir()).expect("naivepost.json written");
    let cut = Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 10.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    naivepost::cut::save(&cut, &tree).expect("cut.json written");
    // F4.4 S1 first asks whether a reference exists to clone; plant one so the leg reaches the wire.
    let reference = tree.voice_ref_wav();
    std::fs::create_dir_all(reference.parent().expect("narrate/ has a parent"))
        .expect("narrate/ made");
    std::fs::write(&reference, b"RIFF fake voice reference").expect("reference written");

    release_last_window();
    let window = ui::build_window(app, &project, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Narrate)
        .expect("the shell has a Narrate tab")
        .emit_by_name::<()>("clicked", &[]);
    settle();
    let state = ui::NarrateState {
        entries: vec![Entry {
            s: 0.0,
            e: 10.0,
            at: 1.0,
            text: "placeholder".into(),
            emotion: String::new(),
            pos: String::new(),
            roll: 0,
        }],
        segs: cut.segs.clone(),
        takes: vec![],
        voice: "narrator1".into(),
        pitch: 0.0,
        session: 1.0,
        cut_at: 1.0,
        length: 10.0,
        clips: 1,
        unwritten: 0,
        off_cut: 0,
        has_cut: true,
        has_timeline: true,
        narrators: 1,
        voice_files: vec![],
        recording_covers_clip: true,
        playing: false,
        started: false,
        busy: false,
        sample_busy: false,
        covered_spans: vec![],
        language: "en".to_string(),
    };
    ui::set_state(state.clone());
    ui::refresh(&window);
    settle();

    let text = "This is the voice the narration will be spoken in.";
    let entry = widget_in(&window, "sample-sentence")
        .and_then(|w| w.downcast::<gtk::Entry>().ok())
        .expect("the Narrate page carries sample-sentence");
    entry.set_text(text);
    settle();

    let sample = naivepost::voice_ref::sample_file(&tree, "narrator1", text);
    assert!(
        !sample.exists(),
        "the sample starts unspoken at {}",
        sample.display()
    );

    // Press 1: the leg runs, the take lands, and it is heard.
    button(&window, "sample-play").emit_by_name::<()>("clicked", &[]);
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );
    settle();
    assert!(
        sample.is_file(),
        "the take was filed under S5's own name at {}",
        sample.display()
    );
    let filed = std::fs::read(&sample).expect("the sample reads back");
    assert_eq!(
        &filed,
        &wav_bytes(2400),
        "the file holds the bytes that crossed the socket"
    );
    assert_eq!(
        status_text(&window),
        naivepost::narrate_details::sample_playing_status(),
        "the press reported the sample playing, not the ladder's asking sentence"
    );

    // §6: who spoke what is logged before any outcome, since a failed dial leaves no file to inspect.
    let logs = ui::window_logs();
    let ask_line = naivepost::narrate_details::sample_log("narrator1", 0.0, None, text);
    let asked = logs
        .iter()
        .position(|line| line.contains(ask_line.as_str()))
        .unwrap_or_else(|| panic!("the press logged the ask first; logs were {logs:?}"));
    // The fresh write says "spoken in just now", the cached door "spoken earlier": told apart by exact wording.
    let outcome = "spoken in just now";
    let taken = logs
        .iter()
        .rposition(|line| line.contains(outcome))
        .unwrap_or_else(|| panic!("the press logged the take after the ask; logs were {logs:?}"));
    assert!(
        asked < taken,
        "§6's order: the ask (line {asked}) must precede the outcome (line {taken})"
    );

    let first = audio.rest();
    assert_eq!(
        speech_calls(&first),
        1,
        "one speech call for the first press: {:?}",
        first.iter().map(|s| s.path.clone()).collect::<Vec<_>>()
    );

    // Press 2: the same words, the same voice: no second call.
    button(&window, "sample-play").emit_by_name::<()>("clicked", &[]);
    settle();
    let second = audio.rest();
    assert_eq!(
        speech_calls(&second),
        0,
        "S5 caches per voice and text, so the second press must not dial again; saw {:?}",
        second.iter().map(|s| s.path.clone()).collect::<Vec<_>>()
    );
    assert_eq!(
        status_text(&window),
        naivepost::narrate_details::sample_playing_status(),
        "the cached take is heard, not refused"
    );

    // ⟳: a new take of the same words; the cache is not asked, one call goes out.
    button(&window, "sample-reroll").emit_by_name::<()>("clicked", &[]);
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the reroll's worker answered"
    );
    settle();
    let rerolled = audio.rest();
    assert_eq!(
        speech_calls(&rerolled),
        1,
        "⟳ dials again for a fresh take, cached words or not; saw {:?}",
        rerolled.iter().map(|s| s.path.clone()).collect::<Vec<_>>()
    );
    assert!(
        ui::window_logs().iter().any(|line| line.contains("take 2")),
        "and the log says it is the second take"
    );

    // Press 3: busy is refused before anything is dialed.
    ui::set_state(ui::NarrateState {
        sample_busy: true,
        ..state
    });
    ui::refresh(&window);
    settle();
    button(&window, "sample-play").emit_by_name::<()>("clicked", &[]);
    settle();
    assert_eq!(
        status_text(&window),
        naivepost::narrate_details::busy_sample_status(),
        "§6 puts 'still synthesizing the last sample' ahead of even a cached take"
    );
    let third = audio.rest();
    assert_eq!(
        speech_calls(&third),
        0,
        "a busy press puts nothing on the wire"
    );

    // The sample's ⏹ is the sample's: a line's synthesis in flight keeps its own flag.
    ui::set_state(ui::NarrateState {
        busy: true,
        sample_busy: false,
        ..ui::read_state()
    });
    button(&window, "sample-stop").emit_by_name::<()>("clicked", &[]);
    settle();
    assert!(ui::read_state().busy, "the line's take is still out");

    RAN_SAMPLE_WIRE.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

#[test]
fn f4_6_s5_the_sample_play_leg_files_the_take_and_hears_it() {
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
        RAN_SAMPLE_WIRE.load(Ordering::SeqCst),
        "the F4.6 S5 sample-wire block never ran"
    );
}
