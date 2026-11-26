//! F5.1 ▶ Produce, the wire: the shell's real ▶ on a real Produce page reaches `produce_flow`.
//! One `#[test]` (one default main context per process); cwd is pinned so the session never lands in `rust/`.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{self, Cut, Seg};
use naivepost::layout::Tree;
use naivepost::produce_flow as flow;
use naivepost::produce_render as render;
use naivepost::produce_stamp;
use naivepost::project::Project;
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{hold_last_window, release_last_window, settle, status_text};

/// A stand-in audio.cpp whose speech POST raises the shell's cancel switch, so the stop lands mid-request.
fn stopping_audio() -> common::Fake {
    common::Fake::answering(|seen| match seen.path.as_str() {
        "/health" => r#"{"status":"ok"}"#.into(),
        "/v1/models" => {
            r#"{"data":[{"id":"index-tts2","family":"index_tts2","task":"clon"}]}"#.into()
        }
        "/v1/ui/upload" => r#"{"path":"/tmp/uploaded/voice_ref.wav"}"#.into(),
        // The render logs the failed line and goes on to its next checkpoint, which the stop then refuses.
        _ => {
            naivepost::cancel_leg::cancel_now();
            common::Reply::status(500, "the server stopped answering")
        }
    })
}

fn spoken(text: &str) -> naivepost::narration::Entry {
    naivepost::narration::Entry {
        s: 0.0,
        e: 10.0,
        at: 1.0,
        text: text.into(),
        emotion: String::new(),
        pos: String::new(),
        roll: 0,
    }
}

const ITEM: &str = "F5.1";

static RAN_NO_CUT: AtomicBool = AtomicBool::new(false);
static RAN_RAN_THE_FLOW: AtomicBool = AtomicBool::new(false);
static RAN_SKIP: AtomicBool = AtomicBool::new(false);
static RAN_OVERWRITE: AtomicBool = AtomicBool::new(false);
static RAN_STOPPED: AtomicBool = AtomicBool::new(false);

fn session_tree() -> Tree {
    let dir = naivepost::startup::session_dir(&std::env::current_dir().unwrap());
    Tree::new(&dir).expect("the seeded session folder ends in .naivepost")
}

fn base_project() -> Project {
    let mut project = Project::default();
    project.sources.push(naivepost::project::Source {
        path: "/media/take.mp4".into(),
        footage: true,
        ..Default::default()
    });
    project
}

/// A publish record stands, so §F5.1 S4's "`publish.json` exists" branch is taken.
fn published_project() -> Project {
    Project {
        publish: Some(naivepost::project::Publish {
            title: "a title from an earlier run".into(),
            ..Default::default()
        }),
        ..base_project()
    }
}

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

/// A real window on the Produce tab, `cut` in the Cut page's slot (an empty cut leaves S1 reachable).
fn produce_window(app: &adw::Application, project: &Project, cut: &Cut) -> adw::ApplicationWindow {
    release_last_window();
    let window = ui::build_window(app, project, Page::Produce.label());
    hold_last_window(window.clone());
    window.present();
    settle();
    // F5.1 S3 asks the Cut page's cut first: an unsaved tweak must still render.
    ui::seed_review_cut(cut);
    let mut state = ui::produce_page::read_state();
    state.clips = cut.segs.len();
    ui::produce_page::set_state(state);
    ui::produce_page::refresh(&window);
    settle();
    window
}

/// Answer §S2's overwrite dialog through its real button and wait for its callback. The dialog must close,
/// or the next press is refused by `ask_overwrite`'s one-question guard.
fn answer_produce_dialog(response: &str) {
    let dialog =
        naivepost::ui::produce_confirm::open_dialog().expect("S2 opened the overwrite dialog");
    dialog.response(response);
    settle();
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the answer's worker answered"
    );
    assert!(
        naivepost::ui::produce_confirm::open_dialog().is_none(),
        "and answering closes the dialog"
    );
}

fn click_play(window: &adw::ApplicationWindow) -> String {
    ui::play_button(window)
        .expect("the run bar has a play-button")
        .emit_by_name::<()>("clicked", &[]);
    // The press walks on a worker (§03-shell §1).
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );
    settle();
    status_text(window)
}

fn bar_running() -> bool {
    naivepost::ui::run_close::last_run_step_for_test().is_some()
}

/// A stamp written over an empty cut, which a page holding two clips cannot match: the gate asks.
fn stale_stamp(tree: &Tree) {
    let project = base_project();
    let settings = naivepost::project::Produce::default();
    let input = produce_stamp::Input {
        settings: &settings,
        segs: &[],
        lines: &[],
        sources: &project.sources,
        aspect: "",
        voice: "",
        fx: &[],
        shape: (1920, 1080),
        rows: &crate::common::NO_ROWS,
        shift: &crate::common::NO_SHIFT,
        placed: &crate::common::NO_SHIFT,
    };
    produce_stamp::write_stamp(tree, &input.stamp_rolled(tree, None)).expect("stale stamp written");
}

/// The video the overwrite question is about, with known bytes so a later check sees if it was touched.
fn standing_video(tree: &Tree) -> std::path::PathBuf {
    let video = tree.final_video("mp4");
    if let Some(dir) = video.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(&video, b"a finished video worth asking about").unwrap();
    video
}

/// Whether an encode opened after log line `from`: the S4 opening line is what an encode writes first.
fn opened_encode_after(from: usize) -> bool {
    ui::window_logs()[from..]
        .iter()
        .any(|l| l.starts_with(">>> transcoding ") || l.starts_with(">>> producing "))
}

fn run_round(app: &adw::Application) {
    // (1) No cut: refused at the button, before the bar opens.
    {
        let window = produce_window(app, &base_project(), &Cut::default());
        let said = click_play(&window);
        assert_eq!(
            said,
            cut::NO_CUT_YET,
            "{ITEM} S1 through the widget: the refusal is the spec's sentence on the status line"
        );
        assert!(
            !bar_running(),
            "and no run started for work that was refused before it began"
        );
        RAN_NO_CUT.store(true, Ordering::SeqCst);
        window.close();
        settle();
    }

    // (2) A cut stands: the press reaches produce_flow.
    {
        let window = produce_window(
            app,
            &base_project(),
            &Cut {
                segs: two_clips(),
                aspect: "16:9".into(),
                ..Default::default()
            },
        );
        let logs_before = ui::window_logs().len();
        let said = click_play(&window);
        let logs = ui::window_logs();
        assert!(
            logs.len() > logs_before,
            "the press logged something (was {logs_before}, now {})",
            logs.len()
        );
        let opening = logs
            .iter()
            .rev()
            .find(|line| line.starts_with(">>> transcoding ") || line.starts_with(">>> producing "))
            .expect("F5.1 S4's opening line reached the log through the real ▶");
        assert!(
            opening.contains("2 clips at mp4/h264 crf 24"),
            "the opening line says N clips at container/codec crf N: {opening}"
        );
        assert!(
            opening.contains("produce/final.mp4"),
            "and names the file it writes: {opening}"
        );
        assert!(
            said == render::STAGE_DONE
                || said == render::stopped_log()
                || said == render::failure_log(),
            "S6's ending word is on the status line, got: {said}"
        );
        // ⏹ ends this run, so block (3) sees a bar with nothing under way.
        ui::stop_button(&window)
            .expect("the run bar has a stop-button")
            .emit_by_name::<()>("clicked", &[]);
        assert!(
            naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
            "the press's worker answered"
        );
        settle();
        RAN_RAN_THE_FLOW.store(true, Ordering::SeqCst);
        window.close();
        settle();
    }

    // (3) A matching stamp: skipped, and said.
    {
        let tree = session_tree();
        let cut = Cut {
            segs: two_clips(),
            aspect: "16:9".into(),
            ..Default::default()
        };
        let video = tree.final_video("mp4");
        if let Some(dir) = video.parent() {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(&video, b"a finished video").unwrap();
        // Seed the stamp with the hash this page will compute.
        let project = base_project();
        let settings = naivepost::project::Produce::default();
        let voice = naivepost::ui::narrate_seed::project_voice(&tree);
        let input = produce_stamp::Input {
            settings: &settings,
            segs: &cut.segs,
            lines: &[],
            sources: &project.sources,
            aspect: &cut.aspect,
            voice: &voice,
            // The page's gate hashes the cut's effects and beds too, or the seed would never match.
            fx: &cut.fx,
            shape: (1920, 1080),
            rows: &crate::common::NO_ROWS,
            shift: &crate::common::NO_SHIFT,
            placed: &crate::common::NO_SHIFT,
        };
        let hash = input.stamp_rolled(&tree, None);
        produce_stamp::write_stamp(&tree, &hash).expect("stamp written");
        let window = produce_window(app, &project, &cut);
        let said = click_play(&window);
        assert!(
            said.contains("already what this page describes"),
            "S2's skip is SAID rather than silent, through the real ▶: {said}"
        );
        assert!(
            said.contains("\u{21bb} beside Transcode encodes anyway"),
            "and points at ↻ Transcode for the encode anyway: {said}"
        );
        assert_eq!(said, flow::SKIP_LOG, "byte for byte the spec's line");
        // A skip opens no encode: the skip sentence is logged and no S4 opening line after it.
        let logs = ui::window_logs();
        let skip_at = logs
            .iter()
            .rposition(|l| l == flow::SKIP_LOG)
            .expect("the skip line is in the log");
        let opened_encode_after = logs[skip_at..]
            .iter()
            .any(|l| l.starts_with(">>> transcoding ") || l.starts_with(">>> producing "));
        assert!(
            !opened_encode_after,
            "S2: a matching stamp opens no encode — nothing logged past the skip: {:?}",
            &logs[skip_at..]
        );
        // S2's skip leaves out only the render: the words half still asks (refused out loud: no model here).
        crate::common::settle_workers();
        settle();
        let logs = ui::window_logs();
        let first = logs
            .iter()
            .position(|l| l == flow::SKIP_LOG)
            .expect("the skip line");
        // The refusal is said once, by the words half (§09 §2 S8).
        assert!(
            logs[first..]
                .iter()
                .any(|l| l
                    .starts_with("!!! the upload text and thumbnail failed: upload text call to")),
            "a skipped encode still runs the words half: {:?}",
            &logs[first..]
        );
        // F5.6: what the words half wrote to `publish.json` lands in the Title and description boxes.
        let written = naivepost::project::Publish {
            title: "Written by the run".to_string(),
            thumb_title: "Written by the run".to_string(),
            description: "The run's own description.".to_string(),
            ..Default::default()
        };
        naivepost::publish::save(&written, &tree).expect("publish.json written");
        click_play(&window);
        crate::common::settle_workers();
        settle();
        let shown = ui::produce_page::read_state();
        assert_eq!(shown.title, "Written by the run", "the title box");
        assert_eq!(
            shown.description, "The run's own description.",
            "and the description box"
        );
        // F5.6: once the upload text is written, ▶ keeps it and the chosen picture and does not ask again.
        let chosen = naivepost::project::Publish {
            title: "My own title".to_string(),
            thumb_title: "My own title".to_string(),
            title_seeded: true,
            description: "My own description.".to_string(),
            frames: vec!["frame:11.750".to_string()],
            own: true,
            ..Default::default()
        };
        naivepost::publish::save(&chosen, &tree).expect("publish.json written");
        let mut page = ui::produce_page::read_state();
        page.title = chosen.title.clone();
        page.frames = chosen.frames.clone();
        page.own = true;
        ui::produce_page::set_state(page);
        let mark = ui::window_logs().len();
        click_play(&window);
        crate::common::settle_workers();
        settle();
        let after = &ui::window_logs()[mark..];
        assert!(
            after
                .iter()
                .any(|l| l == naivepost::ui::produce_languages::UPLOAD_TEXT_KEPT_LOG),
            "the written text is kept, said once: {after:?}"
        );
        assert!(
            !after.iter().any(|l| l.starts_with(">>> youtube:")),
            "and the model is not asked: {after:?}"
        );
        let kept = naivepost::publish::load(&tree).expect("publish.json");
        assert_eq!(kept.title, "My own title", "the typed title stands");
        assert_eq!(
            kept.frames,
            vec!["frame:11.750".to_string()],
            "and so does the chosen frame"
        );
        // The landing brings the title-seeded flag with the words, so the plate letters the title too.
        let shown = ui::produce_page::read_state();
        assert!(
            shown.title_seeded && shown.thumb_title == "My own title",
            "the page holds the printed title, seeded: {:?} / {}",
            shown.thumb_title,
            shown.title_seeded
        );
        RAN_SKIP.store(true, Ordering::SeqCst);
        window.close();
        settle();
    }

    // (4) A stale video: the question is asked, and an answer runs the encode.
    {
        let tree = session_tree();
        stale_stamp(&tree);
        let video = standing_video(&tree);
        let before = std::fs::read(&video).expect("the standing video");
        let cut = Cut {
            segs: two_clips(),
            aspect: "16:9".into(),
            ..Default::default()
        };
        // A publish record stands, so the encode opens with the "thumbnail written beside them" line.
        let window = produce_window(app, &published_project(), &cut);

        // (a) Cancel leaves the video alone and opens no encode.
        let logs_before = ui::window_logs().len();
        let said = click_play(&window);
        assert_eq!(
            said, "Overwrite final.mp4?",
            "{ITEM} S2 on the status line: {said}"
        );
        let dialog = naivepost::ui::produce_confirm::open_dialog()
            .expect("S2 opens a real dialog: the press must not stop at the question");
        assert!(
            dialog
                .body()
                .to_string()
                .contains("The encode takes minutes and there is no undo for it."),
            "and its body says what the overwrite costs: {}",
            dialog.body()
        );
        answer_produce_dialog(naivepost::produce_flow::ANSWER_CANCEL);
        assert_eq!(
            status_text(&window),
            "Overwrite final.mp4?",
            "Cancel leaves the question standing \u{2014} nothing was destroyed"
        );
        assert!(
            !opened_encode_after(logs_before),
            "and no encode opened: {:?}",
            &ui::window_logs()[logs_before..]
        );
        assert_eq!(
            std::fs::read(&video).expect("still there"),
            before,
            "the video is untouched"
        );

        // (b) Overwrite runs the encode.
        let logs_before = ui::window_logs().len();
        let _ = click_play(&window);
        answer_produce_dialog(naivepost::produce_flow::ANSWER_OVERWRITE);
        assert!(
            opened_encode_after(logs_before),
            "{ITEM} S2: answering Overwrite runs the encode \u{2014} nothing logged after the answer: {:?}",
            &ui::window_logs()[logs_before..]
        );
        let logs = ui::window_logs();
        let opening = logs
            .iter()
            .rev()
            .find(|l| l.starts_with(">>> transcoding ") || l.starts_with(">>> producing "))
            .expect("the run's own opening line");
        assert!(
            opening.contains("2 clips at mp4/h264 crf 24"),
            "from this cut: {opening}"
        );
        let done = status_text(&window);
        assert!(
            done == render::STAGE_DONE
                || done == render::failure_log()
                || done == render::stopped_log(),
            "and the run ended with one of S6's three words, got {done}"
        );
        ui::stop_button(&window)
            .expect("the run bar has a stop-button")
            .emit_by_name::<()>("clicked", &[]);
        assert!(
            naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
            "the press's worker answered"
        );
        settle();
        RAN_OVERWRITE.store(true, Ordering::SeqCst);
        window.close();
        settle();
    }
    // (5) A run stopped at a checkpoint: §F5.1 S6's "production stopped".
    {
        // The stop lands mid-render; §F5.2 S10's checkpoints ask the same switch, so the walk halts at the next.
        let tree = session_tree();
        let stamp = tree.final_stamp();
        let _ = std::fs::remove_file(&stamp);
        // No video standing, so the gate goes straight to Encode instead of §S2's question.
        let _ = std::fs::remove_file(tree.final_video("mp4"));
        // A cut the render can plan, so S3's "no clip could be placed" never competes with the stop.
        let cut = Cut {
            segs: vec![Seg {
                s: 0.0,
                e: 10.0,
                cam: 0,
                ..Default::default()
            }],
            aspect: "16:9".into(),
            ..Default::default()
        };
        // Two lines: the first dials the server (which raises the stop), the second's checkpoint refuses.
        naivepost::narration::save(
            &naivepost::narration::Narration {
                entries: vec![
                    spoken("The chain moved to proof of stake."),
                    spoken("Now the layer two story, in one breath."),
                ],
                silent: vec![],
            },
            &tree,
        )
        .expect("two lines for the run to speak");
        // F4.6's reference on disk, else the speak door refuses before it dials.
        let reference = tree.voice_ref_wav();
        std::fs::create_dir_all(reference.parent().expect("narrate/ has a parent")).unwrap();
        std::fs::write(
            &reference,
            b"RIFF fake reference, forty-odd bytes long, not empty",
        )
        .unwrap();
        let audio = stopping_audio();
        let paths =
            naivepost::settings::from_environment().expect("settings folder from the pinned env");
        let mut conf = naivepost::settings::read(&paths).unwrap_or_default();
        conf.audio_server = audio.url();
        conf.tts_model = "index-tts2".to_string();
        naivepost::settings::save(&paths, &conf)
            .expect("the fake address is what the Settings now say");
        let window = produce_window(app, &base_project(), &cut);
        // Earlier blocks end on a ⏹: clear the switch so this press does not inherit it.
        naivepost::cancel_leg::clear();
        let said = click_play(&window);
        assert_eq!(
            said,
            render::stopped_log(),
            "{ITEM} S6: a run whose checkpoint was refused says \"{}\", got {said}",
            render::stopped_log()
        );
        assert!(
            produce_stamp::read_stamp(&tree).is_none_or(|hash| hash.is_empty()),
            "and a stopped run writes no stamp, whatever the previous press left: {}",
            stamp.display()
        );
        ui::stop_button(&window)
            .expect("the run bar has a stop-button")
            .emit_by_name::<()>("clicked", &[]);
        assert!(
            naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
            "the press's worker answered"
        );
        settle();
        RAN_STOPPED.store(true, Ordering::SeqCst);
        window.close();
        settle();
    }
}

/// The whole wire in one round: S1 refusal, S4 opening + S6 ending, S2 skip, S2 overwrite, §F5.2 S10 stop.
#[test]
fn f5_1_s6_a_stopped_run_ends_stopped_through_the_press() {
    // Pin cwd to our own temp root before anything builds.
    let root = std::env::temp_dir().join(format!("np-f51-wire-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(run_round);
        app.run_with_args::<&str>(&[]);
    });

    assert!(
        RAN_NO_CUT.load(Ordering::SeqCst),
        "the no-cut refusal check never ran"
    );
    assert!(
        RAN_RAN_THE_FLOW.load(Ordering::SeqCst),
        "the run-through-the-flow check never ran"
    );
    assert!(
        RAN_SKIP.load(Ordering::SeqCst),
        "the up-to-date skip check never ran"
    );
    assert!(
        RAN_OVERWRITE.load(Ordering::SeqCst),
        "the overwrite-question-and-answer check never ran"
    );
    assert!(
        RAN_STOPPED.load(Ordering::SeqCst),
        "the stopped-at-a-checkpoint check never ran"
    );
}
