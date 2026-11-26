//! F1.1 §S7 and §S8 through the real ▶ button: the ending a press leaves on screen, on both branches.
//! Its own binary: the conf points at the healthy audio fake so §S5's preflight says yes.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::footage;
use naivepost::layout::Tree;
use naivepost::project::Project;
use naivepost::ui;

/// A root with `<root>/session.naivepost/` made and cwd pinned to it: the ▶ handler resolves the project through
/// `startup::session_dir(current_dir())`, and `say_ending` counts files in that folder.
fn pin_session(tag: &str) -> (PathBuf, Tree) {
    let root = std::env::temp_dir().join(format!("naivepost-f11s7w-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = naivepost::startup::session_dir(&root);
    std::fs::create_dir_all(&dir).expect("session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the session root");
    let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
    (root, tree)
}

#[test]
fn f1_1_s7_a_finished_press_ends_with_the_prepared_status() {
    static RAN: AtomicBool = AtomicBool::new(false);
    static RAN_FAILED: AtomicBool = AtomicBool::new(false);

    // The preflight is the real door (§S5), so the fake is up before the press and stays up.
    crate::common::serve_fake_audio();

    let app = adw::Application::builder()
        .application_id(ui::APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(|app| {
        check_a_press_ends_on_screen(app);
        RAN.store(true, Ordering::SeqCst);
        check_a_failing_press_ends_with_its_reason(app);
        RAN_FAILED.store(true, Ordering::SeqCst);
        app.quit();
    });
    app.run_with_args::<String>(&[]);

    assert!(
        RAN.load(Ordering::SeqCst),
        "the finished-press check never ran"
    );
    assert!(
        RAN_FAILED.load(Ordering::SeqCst),
        "the failing-press check never ran"
    );
}

/// No frames folder and no transcript: `run_stages::plan` drops every stage, so a walk finishes with no server.
fn prepare_folders(lane: &str) -> Vec<String> {
    vec![
        "prepare/inputs".to_string(),
        format!("prepare/inputs/{lane}"),
        format!("prepare/inputs/frames/{lane}"),
        "prepare/describe".to_string(),
        format!("prepare/describe/{lane}"),
        "prepare/transcript".to_string(),
    ]
}

fn empty_session(tree: &Tree, lane: &str) {
    for dir in prepare_folders(lane) {
        std::fs::create_dir_all(tree.dir().join(dir)).expect("prepare folder");
    }
}

/// Plant §S8's readout material under the lane's own name (the press's S3 clear takes only scratch files);
/// `naivepost.json` at the root is not part of the count.
fn plant_outputs(tree: &Tree, lane: &str) -> usize {
    let files = [
        format!("prepare/inputs/{lane}/meta.env"),
        format!("prepare/describe/{lane}/notes.md"),
        format!("prepare/transcript/{lane}.srt"),
    ];
    for rel in &files {
        let path = tree.dir().join(rel);
        std::fs::create_dir_all(path.parent().expect("a file has a folder")).unwrap();
        std::fs::write(&path, "x").expect("plant the file the run wrote");
    }
    files.len()
}

/// A session whose stages have work (one frame, a transcript) and no server to answer: the walk must fail.
fn loaded_session(tree: &Tree, lane: &str) {
    empty_session(tree, lane);
    let frames = tree.frames_dir(lane);
    std::fs::create_dir_all(&frames).expect("frames dir");
    std::fs::write(
        frames.join(format!("{}.jpg", naivepost::clock::frame_name(0.0))),
        b"jpeg-not-a-picture",
    )
    .expect("a frame on the grid");
    std::fs::write(tree.frames_marker(lane), "0.25|1.0\n").expect("frames marker");
    let transcript = tree.transcript_tsv(lane);
    std::fs::create_dir_all(transcript.parent().expect("transcript dir")).unwrap();
    std::fs::write(&transcript, "0.00\t1.00\tAda\tthe first line\n").expect("transcript");
}

/// §S7's ending and §S8's refresh behind one click; the ending is whichever the run really came to.
fn check_a_press_ends_on_screen(app: &adw::Application) {
    let (_keep, tree) = pin_session("stop");
    let planted = plant_outputs(&tree, "take");
    empty_session(&tree, "take");
    // A real file at the session's path, so the frames task runs and gives ⏹ something to stop.
    std::fs::create_dir_all(tree.sources_dir()).expect("sources dir");
    std::fs::write(tree.sources_dir().join("take.mkv"), b"fake media")
        .expect("a source to point at");
    let model = Project {
        sources: vec![footage("project:sources/take.mkv")],
        // Stated rather than defaulted, so a retuned `Project::default()` does not change this session.
        ..Project::default()
    };
    let window = ui::build_window(app, &model, "Prepare");
    window.set_default_size(1400, 900);
    window.present();

    ui::play_button(&window)
        .expect("the run bar has a ▶")
        .emit_clicked();
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );

    // Read from the log: §S4's close empties the bar's status and the label carries the queue's line.
    let logs = ui::window_logs();
    let failed = logs
        .iter()
        .find(|line| line.starts_with("prepare FAILED:"))
        .cloned();
    // The frames pass runs the real ffmpeg: failure here, or success or stop if the machine answered.
    let ended = failed.is_some()
        || logs
            .iter()
            .any(|line| line.starts_with(">>> prepare wrote:"))
        || logs
            .iter()
            .any(|line| line.starts_with(">>> stopped after"));
    assert!(
        ended,
        "§S7: the press ended with one of §S7's three sentences in the log: {logs:?}"
    );
    if let Some(reason) = failed {
        assert!(
            !logs
                .iter()
                .any(|line| line.starts_with(">>> prepare wrote:")),
            "a failed run does not claim its three folders: {logs:?}"
        );
        assert!(
            !reason.contains("stopped"),
            "a failed stage is not reported as a stop: {reason:?}"
        );
        assert!(
            ui::progress_bar(&window)
                .expect("the shell carries a progress bar")
                .fraction()
                < 1.0,
            "§S7's 'fraction 1' belongs to a finished run only"
        );
    }
    // §S8 runs for every ending: the count is this folder's, not the launch's.
    let readout = ui::outputs_sentence(&window).expect("the shell carries the Outputs readout");
    let expected = naivepost::prepare::outputs_count(&tree).to_string();
    // §6 makes the row "Prepare: N files, size", so the count is the leading number.
    let body = readout
        .trim_start_matches("Outputs: ")
        .trim_start_matches(naivepost::prepare::OUTPUTS_LABEL)
        .trim_start()
        .to_string();
    let seen: usize = body
        .split_whitespace()
        .next()
        .and_then(|lead| lead.parse().ok())
        .unwrap_or_default();
    assert!(
        seen.to_string() == expected && readout.contains("Prepare"),
        "§S8: the Outputs row was refreshed from the folder the run worked in ({expected}, {planted} planted): {readout:?}"
    );
    // The unload §S8 hands over runs on its own thread, so it is waited for.
    naivepost::settings_probe::drain_unload(std::time::Duration::from_secs(5));
    assert!(
        crate::common::audio_asked("/v1/tasks/unload_all_models"),
        "§S8: the press handed the audio housekeeping over — the unload really went out"
    );
    window.close();
}

/// §S7's failure branch: the ending names the stage that broke (§Failure-is-specific).
fn check_a_failing_press_ends_with_its_reason(app: &adw::Application) {
    let (_keep, tree) = pin_session("failed");
    loaded_session(&tree, "lecture");
    let model = Project {
        sources: vec![footage("project:sources/lecture.mkv")],
        ..Project::default()
    };
    naivepost::project::save(&model, tree.dir()).expect("the session saves");
    let window = ui::build_window(app, &model, "Prepare");
    window.set_default_size(1400, 900);
    window.present();

    ui::play_button(&window)
        .expect("the run bar has a ▶")
        .emit_clicked();
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );

    let logs = ui::window_logs();
    let failed = logs
        .iter()
        .find(|line| line.starts_with("prepare FAILED:"))
        .cloned();
    let reason = failed.unwrap_or_else(|| {
        panic!("a stage whose ask cannot be answered must fail the run: {logs:?}")
    });
    assert!(
        ui::state(&window).status.contains("frames 1/2"),
        "the row carries the queue's track line once the run closed (§2), so the log above is the ending's record: {:?}",
        ui::state(&window).status
    );
    assert!(
        !logs
            .iter()
            .any(|line| line.starts_with(">>> prepare wrote:")),
        "a failed run does not claim its three folders: {logs:?}"
    );
    assert!(
        !reason.contains("stopped"),
        "a failed stage is not reported as a stop: {reason:?}"
    );
    // The walk logs the broken stage by name one line before §S7's sentence, which carries the reason.
    assert!(
        logs.iter()
            .any(|line| line.starts_with("!!! frames failed")),
        "the failure names the stage that broke (§Failure-is-specific): {logs:?}"
    );
    // ffprobe or ffmpeg may answer first; either way §S7's sentence quotes the tool's own answer.
    assert!(
        reason.contains("ffmpeg") || reason.contains("ffprobe"),
        "and §S7's sentence carries the reason the stage gave: {reason}"
    );
    assert!(
        ui::progress_bar(&window)
            .expect("the shell carries a progress bar")
            .fraction()
            < 1.0,
        "§S7's 'fraction 1' belongs to a finished run only"
    );
    window.close();
}
