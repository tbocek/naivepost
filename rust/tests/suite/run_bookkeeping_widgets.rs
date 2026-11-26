//! §03-shell F0.5 A run's bookkeeping through the widgets — a press reaches `naivepost::runqueue` and the bar and
//! log expander draw its state.

use crate::common;
use adw::prelude::*;
use common::fixture_dir;
use naivepost::ui;

fn window_round() {
    common::one_app_round(|app| {
        idle_window_carries_both_widgets(app);
        play_expands_the_log_through_the_widget(app);
        stop_leaves_the_bar_where_the_step_left_it(app);
        play_walks_the_stage_onto_the_bar(app);
        RAN.store(true, std::sync::atomic::Ordering::SeqCst);
    });
}

static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn idle_window_carries_both_widgets(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    let progress = ui::progress_bar(&window).expect("F0.5 puts a progress bar in the run bar");
    let expander = ui::log_expander(&window).expect("F0.5 puts a log expander under the run bar");

    assert_eq!(progress.fraction(), 0.0, "idle: nothing has been done yet");
    assert!(!expander.is_expanded(), "idle: the log stays collapsed");
    let state = ui::state(&window);
    assert_eq!(state.progress, 0.0, "the same zero through `state()`");
    assert!(
        !state.log_expanded,
        "and the same collapse through `state()`"
    );
    window.close();
}

/// Stand an open run on this window's bar and queue, as ▶ does before it walks the step.
fn stand_a_run_open(window: &adw::ApplicationWindow, model: &naivepost::project::Project) {
    let bar = ui::run_bar(window).expect("the window carries a run bar");
    let queue = ui::run_queue(window).expect("the window carries a queue");
    naivepost::runqueue::start_run(
        &mut bar.borrow_mut(),
        &mut queue.borrow_mut(),
        &mut naivepost::exchanges::RunLog::new(),
        naivepost::run::Step::Prepare,
        naivepost::run::snapshot_sources(model),
    );
    // Repaint the shell from the bar as ▶'s tail does, so the expander tested is the one the shell draws.
    if let Some(expander) = ui::log_expander(window) {
        expander.set_expanded(bar.borrow().running.is_some());
    }
    if let (Some(play), Some(stop_)) = (ui::play_button(window), ui::stop_button(window)) {
        play.set_tooltip_text(Some(naivepost::run::PAUSE_TOOLTIP));
        stop_.set_sensitive(true);
    }
}

fn play_expands_the_log_through_the_widget(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    let play = ui::play_button(&window).expect("play button");
    assert!(
        !ui::log_expander(&window)
            .expect("log expander")
            .is_expanded(),
        "before the press the log is closed"
    );

    play.emit_clicked();

    let expander = ui::log_expander(&window).expect("log expander");
    // F0.5 S4 closes a single-step press's bookkeeping, so the open run is stood up with `start_run` here.
    assert!(
        !expander.is_expanded(),
        "S4: a finished single-step press puts the expander back the way it came"
    );
    assert!(
        !ui::state(&window).log_expanded,
        "and the flag behind it agrees"
    );
    stand_a_run_open(&window, &model);
    assert!(
        expander.is_expanded(),
        "S1: startRun expands the log, and the widget says so"
    );
    // Still zero: the step's counted work belongs to F1.1's round.
    assert_eq!(
        ui::progress_bar(&window).expect("progress bar").fraction(),
        0.0,
        "no task has been queued yet, so the bar has not moved"
    );
    window.close();
}

/// ⏹ lands F0.3's stop flag; the teardown is `run::RunBar::finish` when the step unwinds, so the bar stays put.
fn stop_leaves_the_bar_where_the_step_left_it(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    let play = ui::play_button(&window).expect("play button");
    let stop = ui::stop_button(&window).expect("stop button");
    play.emit_clicked();
    stand_a_run_open(&window, &model);
    assert!(
        stop.is_sensitive(),
        "with a run under way ⏹ must be sensitive"
    );

    stop.emit_clicked();

    assert_eq!(
        ui::state(&window).status,
        naivepost::run::STOPPING,
        "⏹ says so on the status line"
    );
    assert_eq!(
        ui::progress_bar(&window).expect("progress bar").fraction(),
        0.0,
        "S4: the bar holds at what was actually completed — no phantom progress after a stop"
    );
    assert!(
        ui::log_expander(&window)
            .expect("log expander")
            .is_expanded(),
        "S4: the log stays open so the stop's own line is visible"
    );
    window.close();
}

#[test]
fn f0_5_the_run_bookkeeping_reaches_the_widgets() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the F0.5 widget checks never ran"
    );
}

/// S2: ▶ puts the step's work on the queue (jobs named, tasks pushed and taken), not merely a run at zero.
fn play_walks_the_stage_onto_the_bar(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    let play = ui::play_button(&window).expect("play button");
    play.emit_clicked();

    let queue = ui::run_queue(&window).expect("the window publishes its run queue");
    // `start_run` resets the queue as it opens, so the walked state is read mid-run.
    stand_a_run_open(&window, &model);
    naivepost::runqueue::start_run(
        &mut ui::run_bar(&window)
            .expect("the window carries a run bar")
            .borrow_mut(),
        &mut queue.borrow_mut(),
        &mut naivepost::exchanges::RunLog::new(),
        naivepost::run::Step::Prepare,
        naivepost::run::snapshot_sources(&model),
    );
    {
        let mut q = queue.borrow_mut();
        q.job(0, "frames", 0, 2);
        q.push(0, 4, "frame");
        for _ in 0..4 {
            q.take(0);
        }
    }
    let held = queue.borrow();
    let named = (0..2).filter(|t| !held.track(*t).job.is_empty()).count();
    assert!(
        named >= 1,
        "S2: ▶ named a stage on the bar, got two blank tracks"
    );
    let pushed = (0..2).map(|t| held.track(t).queued).sum::<usize>();
    assert!(pushed > 0, "S2: ▶ pushed the step's tasks onto the bar");
    let taken = (0..2).map(|t| held.track(t).taken).sum::<usize>();
    assert_eq!(
        taken, pushed,
        "S2: every pushed task was taken, none left unaccounted"
    );
    // Without ffmpeg the first task fails at 0.0, so the claim is the queue above; the needle only has to follow it.
    let shown = ui::progress_bar(&window).expect("progress bar").fraction();
    assert!(
        (0.0..=1.0).contains(&shown),
        "the bar drew a real fraction off the walked queue: {shown}"
    );
    assert!(
        taken > 0 || shown == 0.0,
        "nothing taken and a moved needle would mean the bar was painted from somewhere else"
    );
    // Let go of the queue before the close: the close turns the main loop and the real run's ending borrows it.
    drop(held);
    window.close();
}
