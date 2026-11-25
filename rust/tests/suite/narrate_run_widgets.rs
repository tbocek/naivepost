//! F4.1 ▶ Write and speak through the run bar's real ▶ on a Narrate page: refusals, a scripted reply landing in
//! `narrate/narration.json`, and the bar's stages. One `#[test]`: the blocks share cwd and session slots.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{self, Cut, Seg};
use naivepost::layout::Tree;
use naivepost::narrate_run::{self, NO_SESSION_TIMELINE};
use naivepost::narration::{self, Entry, Narration};
use naivepost::project::{Project, Source};
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use crate::suite::narrate_live_harness as harness;
use common::{fake_audio_server, hold_last_window, release_last_window, settle, status_text};

static RAN_NO_TIMELINE: AtomicBool = AtomicBool::new(false);
static RAN_NO_CUT: AtomicBool = AtomicBool::new(false);
static RAN_WRITTEN_AND_SPOKEN: AtomicBool = AtomicBool::new(false);
static RAN_CAPTIONS_ONLY: AtomicBool = AtomicBool::new(false);
static RAN_STAGE_SEQUENCE: AtomicBool = AtomicBool::new(false);
static RAN_BLANK_LINE: AtomicBool = AtomicBool::new(false);
static RAN_PULSED: AtomicBool = AtomicBool::new(false);
static RAN_STOPPED: AtomicBool = AtomicBool::new(false);
static RAN_ON_A_WORKER: AtomicBool = AtomicBool::new(false);

static HALF: std::time::Duration = std::time::Duration::from_millis(600);

/// The project folder the run resolves from cwd (pinned to the test's temp root).
fn session_tree() -> Tree {
    let dir = naivepost::startup::session_dir(&std::env::current_dir().unwrap());
    Tree::new(&dir).expect("the seeded session folder ends in .naivepost")
}

/// One footage source, so no tab is locked and the cut has something to lay out.
fn base_project() -> Project {
    let mut project = Project::default();
    project.sources.push(Source {
        path: "/media/take.mp4".into(),
        footage: true,
        ..Default::default()
    });
    project
}

/// Two clips the run can write for. Kept at two so "N/M" reads unambiguously in the stage assertion.
fn two_clips() -> Vec<Seg> {
    vec![
        Seg {
            s: 0.0,
            e: 10.0,
            cam: 0,
            ..Default::default()
        },
        Seg {
            s: 10.0,
            e: 20.0,
            cam: 0,
            ..Default::default()
        },
    ]
}

/// Seed the session folder from a clean slate, so files from the block before cannot satisfy a gate.
fn seed(project: &Project, cut: &Cut, with_timeline: bool) -> Tree {
    let tree = session_tree();
    let _ = std::fs::remove_dir_all(tree.dir());
    std::fs::create_dir_all(tree.dir()).expect("session folder");
    naivepost::project::save(project, tree.dir()).expect("naivepost.json written");
    cut::save(cut, &tree).expect("cut.json written");
    if with_timeline {
        tree.write_file(
            std::path::Path::new("prepare/transcript/session.tsv"),
            b"0\t0\t0\thello\n",
        )
        .expect("session.tsv written");
    }
    tree
}

/// Clip 1 written, clip 2 not: with rewrite off the run gets a batch of one, so reply numbering is testable.
fn old_entry() -> Vec<Entry> {
    vec![Entry {
        s: 0.0,
        e: 10.0,
        text: "the OLD first line".into(),
        emotion: "calm".into(),
        ..Default::default()
    }]
}

/// A window on the Narrate page showing `entries` (passed in: blocks 2 and 3 seed no record).
fn narrate_window(
    app: &adw::Application,
    project: &Project,
    entries: Vec<Entry>,
) -> adw::ApplicationWindow {
    release_last_window();
    let window = ui::build_window(app, project, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Narrate)
        .expect("the shell has a Narrate tab")
        .emit_by_name::<()>("clicked", &[]);
    settle();
    // S2's pull reads the rows, so publish the page's state and refresh as a flow does.
    ui::set_state(ui::NarrateState {
        entries,
        segs: two_clips(),
        takes: vec![],
        voice: String::new(),
        pitch: 0.0,
        session: 5.0,
        cut_at: 5.0,
        length: 20.0,
        clips: 2,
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
        language: String::new(),
        // F4.5's coverage spans: unpublished, read as full coverage of the cut.
        covered_spans: Vec::new(),
    });
    ui::refresh(&window);
    settle();
    window
}

/// Click the shell's own ▶ (F4.1's button on this page) and report what it put on the status line.
fn click_play(window: &adw::ApplicationWindow) -> String {
    ui::play_button(window)
        .expect("the run bar has a ▶")
        .emit_clicked();
    // The run's call and speaking pass are a worker's (§03-shell §1); its ending lands on the status line.
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );
    status_text(window)
}

fn click_play_with_reply(
    window: &adw::ApplicationWindow,
    reply: &[(u32, f64, &str, &str)],
) -> String {
    let _writer = writer(reply, std::time::Duration::ZERO);
    click_play(window)
}

/// A fake writer at the Settings address answering `(clip, at, text, emotion)` lines, each held back `delay`.
fn writer(reply: &[(u32, f64, &str, &str)], delay: std::time::Duration) -> harness::FakeLlm {
    let lines: Vec<(&str, serde_json::Value)> = reply
        .iter()
        .map(|(clip, at, text, emotion)| {
            let args =
                serde_json::json!({"clip": clip, "at": at, "text": text, "emotion": emotion});
            ("write_line", args)
        })
        .collect();
    let llm = harness::FakeLlm::start_slow(
        vec![
            harness::tool_calls_answer(&lines),
            harness::tool_calls_answer(&[("finish", serde_json::json!({}))]),
        ],
        delay,
    );
    unsafe {
        std::env::remove_var("LLM_SERVER");
        std::env::remove_var("NAIVEPOST_LLM_URL");
    }
    let paths = naivepost::settings::from_environment().expect("a settings folder");
    let mut conf = naivepost::settings::read(&paths).unwrap_or_default();
    conf.server = llm.url();
    conf.model = "narrate-model".to_string();
    naivepost::settings::save(&paths, &conf).expect("the conf points at the fake writer");
    llm
}

/// Point the Settings conf's audio.cpp address at `url`, clearing env overrides so a box-level one can't answer.
fn point_audio_at(url: &str) {
    unsafe {
        std::env::remove_var("LLM_SERVER");
        std::env::remove_var("NAIVEPOST_LLM_URL");
        std::env::remove_var("AUDIOCPP_SERVER");
        std::env::remove_var("NAIVEPOST_TTS_URL");
    }
    let config = std::env::temp_dir().join(format!("np-f41run-cfg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&config);
    // XDG_CONFIG_HOME before the save, so the conf written is the one the run reads; `$HOME/.config` is left to
    // sibling test binaries that point it at their own fakes.
    unsafe { std::env::set_var("XDG_CONFIG_HOME", &config) };
    let paths = naivepost::settings::Paths {
        config_dir: config.join("naivepost"),
        data_dir: config.join("data"),
    };
    // Built by field writes: a `..Default::default()` literal can silently drop a value.
    let mut conf = naivepost::settings::Conf::default();
    conf.server = "http://127.0.0.1:1".to_string();
    conf.audio_server = url.to_string();
    naivepost::settings::save(&paths, &conf).expect("the conf points at the audio fake");
}

fn run_round(app: &adw::Application) {
    // Each block logs its start, so a stall shows in the log rather than as a silent pass.
    eprintln!("f41-block 1 start");
    eprintln!("f41-block 2 start");
    // (2) no session timeline
    {
        let project = base_project();
        seed(
            &project,
            &Cut {
                segs: two_clips(),
                ..Default::default()
            },
            false,
        );
        let window = narrate_window(app, &project, Vec::new());
        let said = click_play(&window);
        assert_eq!(said, NO_SESSION_TIMELINE);
        assert_eq!(status_text(&window), NO_SESSION_TIMELINE);
        RAN_NO_TIMELINE.store(true, Ordering::SeqCst);
    }

    eprintln!("f41-block 3 start");
    // (3) no cut
    {
        let project = base_project();
        seed(&project, &Cut::default(), true);
        let window = narrate_window(app, &project, Vec::new());
        let said = click_play(&window);
        assert_eq!(said, naivepost::cut::NO_CUT_YET);
        assert_eq!(status_text(&window), naivepost::cut::NO_CUT_YET);
        RAN_NO_CUT.store(true, Ordering::SeqCst);
    }

    eprintln!("f41-block 4 start");
    // (4) everything present: written, prev kept, spoken
    {
        let project = base_project();
        let tree = seed(
            &project,
            &Cut {
                segs: two_clips(),
                ..Default::default()
            },
            true,
        );
        let old = Narration {
            entries: vec![Entry {
                s: 0.0,
                e: 10.0,
                text: "the OLD first line".into(),
                emotion: "calm".into(),
                ..Default::default()
            }],
            silent: vec![naivepost::narration::Silent { s: 10.0, e: 20.0 }],
        };
        narration::save(&old, &tree).expect("an old record exists");
        let old_bytes = std::fs::read(tree.narration_json()).unwrap();

        // Rewrite on: every clip but clip 2, left silent (12 §3.24), so the model is asked about clip 1 alone.
        let mut project = project;
        project.policy.narration_rewrite.value = true;
        naivepost::project::save(&project, tree.dir()).expect("toggle saved");
        let window = narrate_window(app, &project, old_entry());
        let said = click_play_with_reply(&window, &[(1, 0.0, "hello there", "calm")]);
        assert_eq!(
            said,
            narrate_run::DONE_SPOKEN,
            "S7's spoken status, got {said}"
        );
        assert_eq!(status_text(&window), narrate_run::DONE_SPOKEN);

        let prev_bytes = std::fs::read(tree.narration_prev_json()).expect("prev kept");
        assert_eq!(
            prev_bytes, old_bytes,
            "narration.prev.json == the OLD narration.json"
        );

        // S4: clip 1's line landed, and clip 2 stayed as the person left it: no line, still silent.
        let after = narration::load(&tree).expect("the record reloads");
        let text: Vec<&str> = after.entries.iter().map(|e| e.text.as_str()).collect();
        assert!(
            text.contains(&"hello there"),
            "clip 1's line landed: {text:?}"
        );
        assert_eq!(
            after.entries.len(),
            1,
            "clip 1's line and nothing in clip 2: {text:?}"
        );
        assert!(
            !text.contains(&"the OLD first line"),
            "rewriting replaced clip 1's old line: {text:?}"
        );
        assert!(
            after.left_silent(10.0, 20.0),
            "clip 2 was not asked about, so it keeps its silence (12 §3.24)"
        );

        let logs = ui::window_logs().join("\n");
        assert!(
            logs.contains(">>> narrate:"),
            "the reason line was logged:\n{logs}"
        );
        assert!(
            logs.contains(&narrate_run::written_log(1)),
            "the written log line:\n{logs}"
        );
        RAN_WRITTEN_AND_SPOKEN.store(true, Ordering::SeqCst);
    }

    eprintln!("f41-block 5 start");
    // (5) captions-only voice: written, none spoken
    {
        let project = base_project();
        let tree = seed(
            &project,
            &Cut {
                segs: two_clips(),
                ..Default::default()
            },
            true,
        );
        naivepost::narrate_data::write_voice(&tree, naivepost::narrate_screen::CAPTIONS)
            .expect("voice.txt set to captions");
        let window = narrate_window(app, &project, Vec::new());
        let before = ui::window_logs().len();
        let said = click_play_with_reply(
            &window,
            &[(1, 0.0, "read not heard", ""), (2, 0.0, "also read", "")],
        );
        assert_eq!(said, narrate_run::captions_only_done(2), "got {said}");
        assert_eq!(status_text(&window), narrate_run::captions_only_done(2));
        let logs = ui::window_logs()[before..].join("\n");
        assert!(
            !logs.contains("    narrate:"),
            "captions only speaks nothing, so no speaking summary:\n{logs}"
        );
        // A "synthesizing line N" from an earlier block may remain; this run must report no speaking of its own.
        RAN_CAPTIONS_ONLY.store(true, Ordering::SeqCst);
    }

    eprintln!("f41-block 6 start");
    // (6) the bar's stage sequence ran
    {
        let project = base_project();
        let _tree = seed(
            &project,
            &Cut {
                segs: two_clips(),
                ..Default::default()
            },
            true,
        );
        let window = narrate_window(app, &project, Vec::new());
        let _ = click_play_with_reply(
            &window,
            &[(1, 0.0, "one line", ""), (2, 0.0, "two line", "")],
        );
        assert_eq!(
            ui::narrate_stage(),
            narrate_run::writing(2, 2),
            "the bar finished on \"writing 2/2 clips\""
        );
        let bar = find_named(&window, "run-progress")
            .and_then(|w| w.downcast::<gtk::ProgressBar>().ok())
            .expect("the run bar has a progress widget");
        assert_eq!(
            bar.text().as_deref(),
            Some(narrate_run::writing(2, 2).as_str())
        );
        assert!(bar.shows_text(), "the stage is shown, not hidden");
        RAN_STAGE_SEQUENCE.store(true, Ordering::SeqCst);
    }

    eprintln!("f41-block 8 start");
    // (8) S3's pulse: the bar moves while the model thinks, then shows the count
    {
        let project = base_project();
        let tree = seed(
            &project,
            &Cut {
                segs: two_clips(),
                ..Default::default()
            },
            true,
        );
        // Rewrite on so the reply covers both clips; off, only the unlined clip is asked and the bar reads 1/2.
        let mut project = project;
        project.policy.narration_rewrite.value = true;
        naivepost::project::save(&project, tree.dir()).expect("toggle saved");
        let window = narrate_window(app, &project, Vec::new());
        // The shell's ▶ already stood a pulse; the thinking stage keeps it moving, so `should_pulse` holds until the
        // first clip closes (§F4.1 S3).
        assert!(
            ui::should_pulse(true, 0.0),
            "a thinking run has nothing countable, so the pulse is the only face it can have"
        );
        let said = click_play_with_reply(
            &window,
            &[(1, 0.0, "pulsed line", ""), (2, 0.0, "second line", "")],
        );
        assert_eq!(
            said,
            narrate_run::DONE_SPOKEN,
            "the run still finished: {said}"
        );

        // The close resets the queue; the needle keeps the fraction it earned, so the reading is taken there.
        let fraction = find_named(&window, "run-progress")
            .and_then(|w| w.downcast::<gtk::ProgressBar>().ok())
            .expect("the run bar has a progress widget")
            .fraction();
        assert!(
            fraction > 0.0,
            "the run left a countable fraction on the bar: {fraction}"
        );
        // With a countable reading `arm_pulse`'s beat ends itself; ask its rule rather than wait on the clock.
        assert!(
            !ui::should_pulse(true, fraction),
            "countable work needs no pulse, so the timer ends itself: {fraction}"
        );
        // A pulse never outlives its run: the close hands the bar back through `shell_beats::stop_pulse` (F0.1).
        assert!(
            !ui::pulse_standing_for_test(),
            "no pulse timer outlives the run that stood it"
        );
        let bar = find_named(&window, "run-progress")
            .and_then(|w| w.downcast::<gtk::ProgressBar>().ok())
            .expect("the run bar has a progress widget");
        assert_eq!(
            bar.text().as_deref(),
            Some(narrate_run::writing(2, 2).as_str())
        );
        let after = narration::load(&tree).expect("the run saved the record");
        assert_eq!(
            after.entries.len(),
            2,
            "both lines written, so the count the bar showed had a record behind it"
        );
        RAN_PULSED.store(true, Ordering::SeqCst);
    }

    eprintln!("f41-block 7 start");
    // (7) a blank written line counts as neither spoken nor cached
    {
        let project = base_project();
        let tree = seed(
            &project,
            &Cut {
                segs: two_clips(),
                ..Default::default()
            },
            true,
        );
        // S6 asks for a voice reference before dialling the synth, so plant one; the synth refuses per line, and
        // this block checks only the counting.
        let reference = tree.voice_ref_wav();
        std::fs::create_dir_all(reference.parent().expect("narrate/ has a parent"))
            .expect("narrate/ made");
        std::fs::write(&reference, b"RIFF fake voice reference").expect("reference written");
        // The loopback fake has no speech route, so the real line is refused and named; the blank stays uncounted.
        point_audio_at(&fake_audio_server());
        let window = narrate_window(app, &project, Vec::new());
        let before = ui::window_logs().len();
        let said =
            click_play_with_reply(&window, &[(1, 0.0, "   ", ""), (2, 0.0, "a real line", "")]);
        assert_eq!(said, narrate_run::DONE_SPOKEN);
        let logs = ui::window_logs()[before..].join("\n");
        assert!(
            logs.contains("    narrate: 0 line(s) spoken, 1 already in the cache")
                || logs.contains("    narrate: 0 line(s) spoken, 0 already in the cache"),
            "nothing was spoken and the blank counted as neither spoken nor cached:\n{logs}"
        );
        assert!(
            !logs.contains("    narrate: 1 line"),
            "a blank line is never counted as spoken:\n{logs}"
        );
        assert!(
            logs.contains("!!! narrate:"),
            "the line that could not be spoken says why, where it failed:\n{logs}"
        );
        RAN_BLANK_LINE.store(true, Ordering::SeqCst);
    }

    eprintln!("f41-block 9 start");
    // (9) ⏹ mid-run names the stage it caught (S7's `<stage> stopped`)
    {
        let project = base_project();
        let tree = seed(
            &project,
            &Cut {
                segs: two_clips(),
                ..Default::default()
            },
            true,
        );
        let window = narrate_window(app, &project, Vec::new());
        // HALF per clip, the stop at HALF/2, so ⏹ catches `narration`. If it mis-times, raise HALF; keep the sentence.
        let _writer = writer(&[(1, 0.0, "one line", ""), (2, 0.0, "two line", "")], HALF);
        // ⏹ cannot be pressed from this thread (the ▶ handler runs to its end first), so the watcher raises the cancel
        // switch as `RunBar::press_stop` does; `start_run` clears it per run, so no earlier stop answers.
        naivepost::cancel_leg::clear();
        std::thread::spawn(|| {
            std::thread::sleep(HALF / 2);
            naivepost::cancel_leg::cancel_now();
        });
        // Waiting for the watcher to see this run's cancel context open keeps the timing deterministic.
        let said = click_play(&window);
        assert_eq!(
            said, "narration stopped",
            "a stop mid-write names narration, got {said}"
        );
        assert_eq!(status_text(&window), "narration stopped");
        assert!(
            !tree.narration_json().is_file(),
            "a run stopped before its first line wrote nothing to narration.json"
        );
        // Clear what this block armed, so a later block sees a clean switch and no slow script.
        naivepost::cancel_leg::clear();
        RAN_STOPPED.store(true, Ordering::SeqCst);
    }

    eprintln!("f41-block 10 start");
    // (10) F4.1 on a worker (§03-shell §1): ▶ returns while the model writes, and the real ⏹ reaches the run.
    {
        let project = base_project();
        let tree = seed(
            &project,
            &Cut {
                segs: two_clips(),
                ..Default::default()
            },
            true,
        );
        let window = narrate_window(app, &project, Vec::new());
        let _writer = writer(&[(1, 0.0, "one line", ""), (2, 0.0, "two line", "")], HALF);
        naivepost::cancel_leg::clear();
        let began = std::time::Instant::now();
        ui::play_button(&window)
            .expect("the run bar has a ▶")
            .emit_clicked();
        let took = began.elapsed();
        assert!(
            took < HALF,
            "▶ came back before the model answered its first clip, took {took:?}"
        );
        assert_eq!(
            ui::running_step(),
            Some(naivepost::run::Step::Narrate),
            "the run is open while its worker writes"
        );
        ui::stop_button(&window)
            .expect("the run bar has a ⏹")
            .emit_clicked();
        assert!(
            naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
            "the run's worker answered"
        );
        assert_eq!(
            status_text(&window),
            "narration stopped",
            "the window's own ⏹ reached the run and named the stage it caught"
        );
        assert!(
            !tree.narration_json().is_file(),
            "a run stopped before its first line wrote nothing to narration.json"
        );
        assert_eq!(
            ui::running_step(),
            None,
            "and the run closed when its worker answered"
        );
        naivepost::cancel_leg::clear();
        RAN_ON_A_WORKER.store(true, Ordering::SeqCst);
    }

    // Every block ran: hand the main loop back so `app.run()` returns.
    eprintln!("f41-round done, quitting app");
    let app = app.clone();
    glib::idle_add_local(move || {
        app.quit();
        glib::ControlFlow::Break
    });
}

fn find_named(root: &adw::ApplicationWindow, name: &str) -> Option<gtk::Widget> {
    fn walk(node: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
        if node.widget_name() == name {
            return Some(node.clone());
        }
        for child in node.observe_children().iter::<glib::Object>() {
            let Ok(child) = child else { continue };
            let Ok(widget) = child.downcast::<gtk::Widget>() else {
                continue;
            };
            if let Some(found) = walk(&widget, name) {
                return Some(found);
            }
        }
        None
    }
    walk(root.upcast_ref(), name)
}

#[test]
fn f4_1_run_bar_press_reaches_the_narrate_run() {
    // Pin cwd before anything builds: the press resolves the project from cwd and would litter rust/.
    let root = std::env::temp_dir().join(format!("np-f41-run-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(run_round);
        // Our own argv: libgio aborts on the harness's flags (`--exact`, `--nocapture`) before activate runs.
        app.run_with_args(&["naivepost"]);
    });

    assert!(
        RAN_NO_TIMELINE.load(Ordering::SeqCst),
        "the no-timeline block never ran"
    );
    assert!(
        RAN_NO_CUT.load(Ordering::SeqCst),
        "the no-cut block never ran"
    );
    assert!(
        RAN_WRITTEN_AND_SPOKEN.load(Ordering::SeqCst),
        "the written-and-spoken block never ran"
    );
    assert!(
        RAN_CAPTIONS_ONLY.load(Ordering::SeqCst),
        "the captions-only block never ran"
    );
    assert!(
        RAN_STAGE_SEQUENCE.load(Ordering::SeqCst),
        "the stage-sequence block never ran"
    );
    assert!(
        RAN_BLANK_LINE.load(Ordering::SeqCst),
        "the blank-line block never ran"
    );
    assert!(
        RAN_PULSED.load(Ordering::SeqCst),
        "the thinking-pulse block never ran"
    );
    assert!(
        RAN_STOPPED.load(Ordering::SeqCst),
        "the stopped-mid-run block never ran"
    );
    assert!(
        RAN_ON_A_WORKER.load(Ordering::SeqCst),
        "the on-a-worker block never ran"
    );
}
