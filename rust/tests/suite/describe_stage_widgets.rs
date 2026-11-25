//! F1.7 Describe — reached through the real ▶ button on a Prepare page whose footage has F1.6's output on disk.
//! One application drives every check; each pins cwd first, as ▶ resolves the project at press time.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::footage;
use naivepost::clock::frame_name;
use naivepost::layout::Tree;
use naivepost::project::{Project, Source};
use naivepost::run;
use naivepost::ui;

/// A root with `<root>/session.naivepost/` made and cwd pinned to the root.
fn pin_session(tag: &str) -> (PathBuf, Tree) {
    let root = std::env::temp_dir().join(format!("naivepost-f17w-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = naivepost::startup::session_dir(&root);
    std::fs::create_dir_all(&dir).expect("session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the session root");
    let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
    (root, tree)
}

/// F1.6's output for one lane: frames named on the 250 ms grid by `clock::frame_name`, plus `scenes.tsv`.
fn seed_frames(tree: &Tree, lane: &str, seconds: &[f64], changes: &[f64]) {
    let dir = tree.frames_dir(lane);
    std::fs::create_dir_all(&dir).expect("frames dir");
    for at in seconds {
        std::fs::write(dir.join(format!("{}.jpg", frame_name(*at))), b"jpeg").expect("frame");
    }
    std::fs::write(tree.frames_marker(lane), "0.25|1.0\n").expect("marker");
    let rows: String = changes.iter().map(|at| format!("{at}\t5.0\n")).collect();
    std::fs::write(tree.scenes_tsv(lane), rows).expect("scenes.tsv");
}

#[test]
fn f1_7_wire_pressing_play_reaches_the_describe_stage() {
    let _turn = crate::common::describe_flags_turn();
    static RAN_PLAN: AtomicBool = AtomicBool::new(false);
    static RAN_REFUSAL: AtomicBool = AtomicBool::new(false);
    static RAN_NOTHING: AtomicBool = AtomicBool::new(false);

    let app = adw::Application::builder()
        .application_id(ui::APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(|app| {
        // §S5 runs before any stage: without an audio.cpp the press is refused and no stage speaks.
        crate::common::serve_fake_audio();
        check_plan_lands_through_the_button(app);
        RAN_PLAN.store(true, Ordering::SeqCst);
        check_every_frame_refusal_lands_through_the_button(app);
        RAN_REFUSAL.store(true, Ordering::SeqCst);
        check_a_source_without_frames_is_silent_at_the_press(app);
        RAN_NOTHING.store(true, Ordering::SeqCst);
        app.quit();
    });
    app.run_with_args::<String>(&[]);

    assert!(RAN_PLAN.load(Ordering::SeqCst), "the plan check never ran");
    assert!(
        RAN_REFUSAL.load(Ordering::SeqCst),
        "the every-frame refusal check never ran"
    );
    assert!(
        RAN_NOTHING.load(Ordering::SeqCst),
        "the missing-frames check never ran"
    );
}

/// P.machine.describeFramesPerReq
fn check_plan_lands_through_the_button(app: &adw::Application) {
    let (_keep, tree) = pin_session("plan");
    // One picture every 10 s over 160 s, a scene change at 80 s: eight frames go at a 20 s heartbeat. Not one
    // grid step apart, as an evenly-spaced set at the grid is what an every-frame extraction looks like.
    let seconds: Vec<f64> = (0..16).map(|i| i as f64 * 10.0).collect();
    seed_frames(&tree, "lecture", &seconds, &[80.0]);

    let model = Project {
        sources: vec![
            footage("project:sources/lecture.mkv"),
            Source {
                path: "project:sources/mic.wav".to_string(),
                footage: false,
                narrator: 1,
                sepvoice: false,
                tracks: vec![],
                sound_off: false,
                sound_from: Vec::new(),
                group: String::new(),
                clip: false,
            },
        ],
        ..Default::default()
    };
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    ui::play_button(&window)
        .expect("the run bar has a ▶")
        .emit_clicked();
    // Prepare's ▶ hands its walk to a worker (§03-shell §1); its lines and ending land on the poll.
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );

    let logs = ui::window_logs();
    // F0.5 S4 closes what a single-step press opens, so the run is read off the snapshot ▶ recorded.
    assert_eq!(
        naivepost::ui::run_close::last_run_step_for_test(),
        Some(run::Step::Prepare),
        "the run opened, so the stage ran inside it: {logs:?}"
    );
    assert!(
        logs.iter()
            .any(|line| line == ">>> [lecture] describe: 8 frames -> 2 requests"),
        "F1.7's pick summary landed in the log for the clicked source: {logs:?}"
    );
    let opening = logs
        .iter()
        .position(|line| line.starts_with(">>> prepare: 2 input file(s)"))
        .expect("Prepare's own opening line is logged first");
    let stage = logs
        .iter()
        .position(|line| line.starts_with(">>> [lecture] describe:"))
        .expect("the describe line is logged");
    assert!(
        opening < stage,
        "the stage speaks after the run opened: {logs:?}"
    );
}

fn check_every_frame_refusal_lands_through_the_button(app: &adw::Application) {
    let (_keep, tree) = pin_session("everyframe");
    // 360 pictures 1/30 s apart, finer than the grid.
    let seconds: Vec<f64> = (0..360).map(|i| i as f64 / 30.0).collect();
    seed_frames(&tree, "rawcam", &seconds, &[]);

    let model = Project {
        sources: vec![footage("project:sources/rawcam.mp4")],
        ..Default::default()
    };
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    ui::play_button(&window)
        .expect("the run bar has a ▶")
        .emit_clicked();
    // Prepare's ▶ hands its walk to a worker (§03-shell §1); its lines and ending land on the poll.
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );

    let logs = ui::window_logs();
    assert!(
        logs.iter().any(|line| line
            == "rawcam was extracted as every-frame; describe needs the 250 ms grid -- rerun Prepare"),
        "the every-frame refusal reached the log through the button: {logs:?}"
    );
    assert!(
        !logs.iter().any(|line| line.contains("[rawcam] describe:")),
        "a refused source reports no plan: {logs:?}"
    );
    assert_eq!(
        naivepost::ui::run_close::last_run_step_for_test(),
        Some(run::Step::Prepare),
        "one bad source does not stop the run — the refusal is local (§00-principles: failure is specific)"
    );
}

/// The frames stage is about to extract them, so an empty folder there is not an error.
fn check_a_source_without_frames_is_silent_at_the_press(app: &adw::Application) {
    let (_keep, _tree) = pin_session("noframes");
    let model = Project {
        sources: vec![footage("project:sources/gonedeck.mkv")],
        ..Default::default()
    };
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    ui::play_button(&window)
        .expect("the run bar has a ▶")
        .emit_clicked();
    // Prepare's ▶ hands its walk to a worker (§03-shell §1); its lines and ending land on the poll.
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );

    let logs = ui::window_logs();
    assert!(
        !logs
            .iter()
            .any(|line| line.contains("no frames to describe")),
        "a folder not extracted yet is not reported as empty: {logs:?}"
    );
    assert!(
        !logs
            .iter()
            .any(|line| line.contains("[gonedeck] describe:")),
        "and no plan is said for frames that do not exist: {logs:?}"
    );
    assert_eq!(
        naivepost::ui::run_close::last_run_step_for_test(),
        Some(run::Step::Prepare),
        "and the run is still open: {logs:?}"
    );
}
