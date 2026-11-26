//! §03-shell F0.2 Press ▶ through the widgets: the button only draws [`naivepost::run::controls`] and forwards
//! its click to [`naivepost::run::RunBar::press`], so these checks assert the forwarding.

use crate::common;
use adw::prelude::*;
use common::fixture_dir;
use naivepost::run;
use naivepost::ui;

fn window_round() {
    common::one_app_round(|app| {
        // §S5's preflight runs before any stage, so every press below needs an audio.cpp that answers.
        crate::common::serve_fake_audio();
        check_press_forwards(app);
        RAN_PRESS.store(true, std::sync::atomic::Ordering::SeqCst);
        check_the_run_button_toggles_a_started_preview(app);
        RAN_TRANSPORT.store(true, std::sync::atomic::Ordering::SeqCst);
        check_the_snapshot_names_the_live_sources(app);
        RAN_SNAPSHOT.store(true, std::sync::atomic::Ordering::SeqCst);
        check_a_failed_stage_names_itself(app);
        RAN_FAILURE.store(true, std::sync::atomic::Ordering::SeqCst);
        check_the_pause_toggle_says_both_readings(app);
        RAN_BOTH_READINGS.store(true, std::sync::atomic::Ordering::SeqCst);
    });
}

static RAN_PRESS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_TRANSPORT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_SNAPSHOT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_FAILURE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_BOTH_READINGS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// S2: once ▶✂ started the preview, the run bar's ▶ toggles it and `RunBar::running` stays empty.
fn check_the_run_button_toggles_a_started_preview(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    // The Cut page owns a transport; Prepare and Produce ignore one (`run::transport_for` is None).
    ui::tab_button(&window, naivepost::shell::Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    assert_eq!(
        ui::state(&window).page,
        naivepost::shell::Page::Cut,
        "the Cut tab bounced"
    );
    ui::seed_review_cut(&naivepost::cut::Cut {
        segs: vec![
            naivepost::cut::Seg {
                s: 0.0,
                e: 10.0,
                ..Default::default()
            },
            naivepost::cut::Seg {
                s: 20.0,
                e: 30.0,
                ..Default::default()
            },
        ],
        ..Default::default()
    });

    // `cut_play::pressed`'s S2 switches from the recording preview rather than starting one, so the page starts cued.
    ui::set_preview_state(
        false,
        false,
        naivepost::run::Transport {
            playing: true,
            started: true,
        },
    );
    ui::play_cut_button(&window)
        .expect("the Cut page carries play-cut-button")
        .emit_by_name::<()>("clicked", &[]);
    let started = ui::preview_player().transport;
    assert!(
        started.playing && started.started,
        "▶✂ carries a playing preview onto the cut: {started:?}"
    );
    assert!(
        ui::preview_player().cut_only,
        "and the preview is now the plain cut"
    );

    let play = ui::play_button(&window).expect("the run bar has a ▶");
    play.emit_by_name::<()>("clicked", &[]);
    let paused = ui::preview_player().transport;
    assert!(
        !paused.playing && paused.started,
        "S2 paused the preview instead of starting a run: {paused:?}"
    );
    assert!(
        ui::run_bar(&window)
            .expect("the window carries a run bar")
            .borrow()
            .running
            .is_none(),
        "S2 stops before the snapshot and the step, so no run opened"
    );

    play.emit_by_name::<()>("clicked", &[]);
    let resumed = ui::preview_player().transport;
    assert!(
        resumed.playing,
        "a second press resumes the parked preview: {resumed:?}"
    );
    assert!(ui::run_bar(&window)
        .expect("still no run")
        .borrow()
        .running
        .is_none());

    // ⏹ (F0.3) ends it, and with nothing playing ▶ is the step's button again.
    ui::stop_button(&window)
        .expect("the run bar has a ⏹")
        .emit_by_name::<()>("clicked", &[]);
    assert!(
        !ui::preview_player().transport.playing,
        "⏹ stopped the preview"
    );
    assert_eq!(
        ui::play_tooltip(&window).as_deref(),
        Some(run::PLAY_TOOLTIP),
        "with nothing playing the run bar's ▶ shows its step face again"
    );
    window.close();
}

#[test]
fn f0_2_pressing_the_button_starts_the_visible_pages_step() {
    // A working directory of its own: the app keeps `session.naivepost` there, and test files run side by side.
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_PRESS.load(std::sync::atomic::Ordering::SeqCst),
        "the ▶ check never ran"
    );
}

/// Press 1 starts Prepare (▶ turns ⏸ "Pause"); press 2 pauses it and the bar's sentence reaches the status line.
fn check_press_forwards(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    let play = ui::play_button(&window).expect("the run bar has a ▶");
    assert_eq!(
        ui::play_tooltip(&window).as_deref(),
        Some(run::PLAY_TOOLTIP),
        "an idle ▶ says what §2 makes it say"
    );

    // Press 1: S3 + S4. The walk runs on a worker, so the run stays open until this check turns the main loop.
    play.emit_clicked();
    assert_eq!(
        ui::running_step(),
        Some(run::Step::Prepare),
        "press 1 opened Prepare's run"
    );
    assert_eq!(
        ui::play_tooltip(&window).as_deref(),
        Some(run::PAUSE_TOOLTIP),
        "a run under way turns ▶ into ⏸"
    );

    // Press 2: S1 — the run is paused rather than restarted, and the bar has something to say.
    play.emit_clicked();
    assert_eq!(
        ui::state(&window).status,
        run::PAUSING,
        "the status line carries the bar's sentence"
    );
    // Paused means nothing to pause, so the button shows ▶ again — while ⏹ (F0.3) still has the run.
    assert_eq!(
        ui::play_tooltip(&window).as_deref(),
        Some(run::PLAY_TOOLTIP)
    );

    // Press 3 resumes it.
    play.emit_clicked();
    assert_eq!(ui::state(&window).status, run::RESUMED);

    // The run owned the status line, so its joined track line is what the close leaves (F0.5 S2/§2).
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );
    assert_eq!(ui::running_step(), None, "the run closed when it ended");
    assert_eq!(
        ui::state(&window).status,
        "frames 1/2 \u{b7} framing lecture",
        "F0.5 S2/§2: the queue's joined track line IS the status line the run leaves, naming the row that ran"
    );
}

/// A second `#[test]` on the shared app, so a check that never ran cannot pass.
#[test]
fn f0_2_s2_a_started_preview_owns_the_run_button() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_TRANSPORT.load(std::sync::atomic::Ordering::SeqCst),
        "the transport-toggle check never ran"
    );
}

/// S3: ▶ records the session as it stands at the press, including a file added afterwards (F0.12).
fn check_the_snapshot_names_the_live_sources(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let footage = model
        .sources
        .iter()
        .find(|source| source.footage)
        .expect("the fixture carries a footage row")
        .path
        .clone();
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    // `add_files` resolves the project from cwd, so cwd moves to a throwaway root to keep copies out of `rust/`.
    let root = std::env::temp_dir().join(format!("naivepost-f02s3-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let late = root.join("late.mkv");
    std::fs::write(&late, vec![b'x'; 5]).unwrap();
    std::env::set_current_dir(&root).unwrap();
    assert!(
        ui::add_files(&window, &[late]),
        "the late file becomes a row"
    );
    // The copy runs on a worker (§03-shell §1): its rows and sentence land on the window thread's poll.
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(60)),
        "the copy landed"
    );

    ui::play_button(&window)
        .expect("the run bar has a ▶")
        .emit_by_name::<()>("clicked", &[]);
    // The snapshot is written by ▶ itself at `start_run`, where the shell keeps the last run's.
    let running = naivepost::ui::run_close::last_snapshot_for_test().expect("a run opened");
    assert!(
        running.footage.contains(&footage),
        "the fixture's recording is in the snapshot: {:?}",
        running.footage
    );
    assert!(
        running
            .footage
            .iter()
            .any(|path| path.ends_with("late.mkv")),
        "a source added AFTER the window was built is in the snapshot: {:?}",
        running.footage
    );
    ui::stop_button(&window)
        .expect("the run bar has a ⏹")
        .emit_by_name::<()>("clicked", &[]);
    window.close();
}

#[test]
fn f0_2_s3_the_snapshot_names_the_live_sources() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_SNAPSHOT.load(std::sync::atomic::Ordering::SeqCst),
        "the live-snapshot check never ran"
    );
}

/// S4: the step's own failure reaches the log naming the stage, and one step says no "all done". The failure is
/// real: `lecture.mkv` is 18 bytes of placeholder text, so ffmpeg's `frames` stage exits non-zero.
fn check_a_failed_stage_names_itself(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    // A run left open by an earlier check would make this press S2's toggle instead of S4's start.
    ui::stop_button(&window)
        .expect("the run bar has a ⏹")
        .emit_by_name::<()>("clicked", &[]);

    ui::play_button(&window)
        .expect("the run bar has a ▶")
        .emit_by_name::<()>("clicked", &[]);
    let logs = ui::window_logs();
    println!("LOGS after one Prepare press:\n{}", logs.join("\n"));
    assert!(
        logs.iter()
            .any(|line| line.contains("frames") && line.contains("failed")),
        "the failing stage must name itself in the log, got: {logs:?}"
    );
    assert!(
        !logs
            .iter()
            .any(|line| line.to_lowercase().contains("all done")),
        "one step finishing says nothing about being done: {logs:?}"
    );
    ui::stop_button(&window)
        .expect("the run bar has a ⏹")
        .emit_by_name::<()>("clicked", &[]);
    window.close();
}

#[test]
fn f0_2_s4_a_failed_stage_names_itself_in_the_log() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_FAILURE.load(std::sync::atomic::Ordering::SeqCst),
        "the failure-reporting check never ran"
    );
}

/// S1 on Narrate, which refuses without a cut, so the bar is stood up first; read off `status-line` and `status`.
fn check_the_pause_toggle_says_both_readings(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Narrate");
    window.present();
    assert_eq!(
        ui::state(&window).page,
        naivepost::shell::Page::Narrate,
        "the Narrate tab bounced"
    );
    // A run under way makes ▶ the pause button; `start_run`'s preflight needs the audio.cpp this binary serves.
    let queue = ui::run_queue(&window).expect("the window carries a queue");
    naivepost::runqueue::start_run(
        &mut ui::run_bar(&window).expect("run bar").borrow_mut(),
        &mut queue.borrow_mut(),
        &mut naivepost::exchanges::RunLog::new(),
        naivepost::run::Step::Narrate,
        naivepost::run::snapshot_sources(&model),
    );
    let bar = ui::run_bar(&window).expect("the window carries a run bar");
    assert!(
        bar.borrow().running.is_some(),
        "a run stands on the bar before the presses"
    );

    let play = ui::play_button(&window).expect("the run bar has a ▶");
    // The shell asks the player before the run, so a playing or cued preview would take this press from S1.
    ui::set_preview_state(false, false, naivepost::run::Transport::default());
    play.emit_by_name::<()>("clicked", &[]);
    assert!(
        bar.borrow().running.as_ref().is_some_and(|run| run.paused),
        "the press paused the run rather than refusing it"
    );
    assert_eq!(
        bar.borrow().status,
        run::PAUSING,
        "the bar's sentence is the pause reading"
    );
    assert_eq!(
        ui::state(&window).status,
        run::PAUSING,
        "S1's first reading reaches the status line on the Narrate tab"
    );

    play.emit_by_name::<()>("clicked", &[]);
    assert!(
        bar.borrow().running.as_ref().is_some_and(|run| !run.paused),
        "the second press resumed the same run"
    );
    assert_eq!(
        bar.borrow().status,
        run::RESUMED,
        "the bar's sentence is the resume reading"
    );
    assert_eq!(
        ui::state(&window).status,
        run::RESUMED,
        "S1's second reading reaches the status line, which no press could say before"
    );
    ui::stop_button(&window)
        .expect("the run bar has a ⏹")
        .emit_by_name::<()>("clicked", &[]);
    // Closed through the shell's own door, as a step ending is, so the bar is empty for the next check.
    naivepost::ui::run_close::close_step_run(
        &bar,
        &queue,
        &ui::find_status(window.upcast_ref()).expect("the window carries a status line"),
        &ui::progress_bar(&window).expect("the run bar has a progress widget"),
        &ui::log_expander(&window).expect("the shell has a log expander"),
        &ui::log_view(&window).expect("the expander's child is the log body"),
    );
    assert!(
        bar.borrow().running.is_none(),
        "the run this check stood up is closed again"
    );
    window.close();
}

#[test]
fn f0_2_s1_the_button_press_lands_both_pause_readings() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_BOTH_READINGS.load(std::sync::atomic::Ordering::SeqCst),
        "the two-readings check never ran"
    );
}
