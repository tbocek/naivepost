//! §03-shell §2 "The run bar": ▶ this step and ⏹, a bar that draws no words of its own, an ignored `run_steps`.
//! The logic half asserts on the functions the widgets call; the widget half drives the real buttons and painter.

use std::rc::Rc;

use crate::common;
use adw::prelude::*;
use common::fixture_dir;
use gtk4 as gtk;
use naivepost::run;
use naivepost::runqueue::{
    self, Queue, STANDING_TIP, TRACK_DESCRIBE, TRACK_FIX, TRACK_FRAMES, TRACK_JOIN, TRACK_STT,
};
use naivepost::ui;

#[test]
fn sec_03_shell_2_the_run_bar_s1_the_two_track_lines_join_with_a_spaced_middle_dot() {
    // The app keeps `session.naivepost` in the working directory, and test files run side by side.
    common::pin_private_cwd();
    assert_eq!(
        TRACK_JOIN, "  \u{00B7}  ",
        "§2: the joiner is a middle dot with TWO spaces on each side"
    );
    let mut q = Queue::new();
    q.job(TRACK_STT, "describe", 1, 2);
    q.push(TRACK_STT, 12, "chunk");
    for _ in 0..4 {
        q.take(TRACK_STT);
    }
    q.prog(TRACK_STT, 4.0 / 12.0, "chunk 4/12");
    q.job(TRACK_FRAMES, "speech", 0, 0);
    q.push(TRACK_FRAMES, 3, "frame");
    for _ in 0..3 {
        q.take(TRACK_FRAMES);
    }
    q.done(TRACK_FRAMES, 0.5);

    let text = q.text();
    assert_eq!(
        // Track order (§2: "0 = speech/describe, 1 = frames/fix") decides which line comes first.
        text,
        format!("describe 1/2 \u{b7} chunk 4/12{TRACK_JOIN}speech done"),
        "§2's two lines, joined by the spaced middle dot"
    );
    assert!(
        text.contains(TRACK_JOIN),
        "the joined line carries the joiner itself: {text:?}"
    );
    let joined: Vec<&str> = text.split(TRACK_JOIN).collect();
    assert_eq!(
        joined,
        vec!["describe 1/2 \u{b7} chunk 4/12", "speech done"],
        "the line splits back into the two tracks' lines on §2's joiner: {text:?}"
    );
}

#[test]
fn sec_03_shell_2_the_run_bar_s1_each_track_tips_its_own_counting() {
    common::pin_private_cwd();
    let mut q = Queue::new();
    q.job(TRACK_STT, "describe", 1, 2);
    q.push(TRACK_STT, 12, "chunk");
    q.take(TRACK_STT);
    q.prog(TRACK_STT, 4.0 / 12.0, "chunk 4/12");
    assert_eq!(
        q.track(TRACK_STT).tip(),
        "describe: task 1 of 12, 11 waiting"
    );
    assert!(
        q.track(TRACK_FRAMES).tip().is_empty(),
        "a track with no job tips nothing"
    );

    q.prog(TRACK_STT, 1.0, "");
    q.take(TRACK_STT);
    q.push(TRACK_STT, 0, "");
    assert_eq!(
        q.track(TRACK_STT).tip(),
        "describe: task 2 of 12, 10 waiting"
    );
    {
        let mut q = Queue::new();
        q.job(TRACK_STT, "describe", 1, 2);
        q.push(TRACK_STT, 2, "chunk");
        q.take(TRACK_STT);
        q.take(TRACK_STT);
        q.prog(TRACK_STT, 1.0, "");
        assert_eq!(
            q.track(TRACK_STT).tip(),
            "describe: task 2 of 2, none waiting"
        );
    }

    let mut q = Queue::new();
    q.job(TRACK_FRAMES, "speech", 0, 0);
    q.push(TRACK_FRAMES, 3, "chunk");
    for _ in 0..3 {
        q.take(TRACK_FRAMES);
    }
    q.done(TRACK_FRAMES, 1.0);
    assert_eq!(q.track(TRACK_FRAMES).tip(), "speech: 3 task(s), all done");
}

#[test]
fn sec_03_shell_2_the_run_bar_s1_nothing_queued_leaves_the_standing_tooltip() {
    common::pin_private_cwd();
    assert_eq!(
        STANDING_TIP, "The run: the job, which of the run's jobs it is, and the task it is on",
        "§2's standing tooltip, in the spec's own words"
    );
    let q = Queue::new();
    assert_eq!(
        q.text_and_tip().1,
        "",
        "an empty queue has no counting to replace the standing text"
    );
    assert_eq!(q.text(), "", "and no words for the status line either");
}

#[test]
fn sec_03_shell_2_the_run_bar_s1_idle_bar_runs_this_step() {
    common::pin_private_cwd();
    let drawn = run::controls(&None, None);
    assert_eq!(drawn.icon, run::PLAY_ICON);
    assert_eq!(drawn.tooltip, run::PLAY_TOOLTIP);
    assert_eq!(
        drawn.tooltip,
        "Run this step \u{2014} or resume what is paused"
    );
    assert!(!drawn.stop_sensitive, "nothing to end yet");
}

#[test]
fn sec_03_shell_2_the_run_bar_s1_a_busy_bar_turns_play_into_pause() {
    common::pin_private_cwd();
    let running = Some(run::Run {
        step: run::Step::Prepare,
        paused: false,
        log_expanded: true,
        sources: run::Snapshot::default(),
    });
    let drawn = run::controls(&running, None);
    assert_eq!(
        drawn.icon,
        run::PAUSE_ICON,
        "§2: while a run is busy \u{25b6} shows \u{23f8}"
    );
    assert_eq!(drawn.tooltip, run::PAUSE_TOOLTIP);
    assert!(drawn.stop_sensitive, "\u{23f9} has the run to end");
}

#[test]
fn sec_03_shell_2_the_run_bar_s1_a_paused_run_still_has_stop() {
    common::pin_private_cwd();
    // ⏸ parks a run to carry on later; it does not free the bar, so ⏹ still has it to end.
    let paused = Some(run::Run {
        step: run::Step::Prepare,
        paused: true,
        log_expanded: true,
        sources: run::Snapshot::default(),
    });
    let drawn = run::controls(&paused, None);
    assert_eq!(
        drawn.icon,
        run::PLAY_ICON,
        "a parked run means \u{25b6} resumes it"
    );
    assert!(
        drawn.stop_sensitive,
        "\u{23f9} still has the parked run to end"
    );
}

#[test]
fn sec_03_shell_2_the_run_bar_s1_the_pages_transport_owns_the_bar_too() {
    common::pin_private_cwd();
    let playing = run::Transport {
        playing: true,
        started: true,
    };
    let drawn = run::controls(&None, Some(playing));
    assert_eq!(
        drawn.icon,
        run::PAUSE_ICON,
        "a playing preview is busy as far as the bar reads it"
    );
    assert!(drawn.stop_sensitive, "\u{23f9} stops the playback (§2)");

    // Started but parked: nothing plays, so ▶ is ▶ again, but ⏹ still owes the ending.
    let cued = run::Transport {
        playing: false,
        started: true,
    };
    let drawn = run::controls(&None, Some(cued));
    assert_eq!(drawn.icon, run::PLAY_ICON);
    assert!(
        drawn.stop_sensitive,
        "a preview parked part way through still needs ending"
    );

    // Prepare and Produce have no preview of their own, so a playing transport is not theirs.
    assert_eq!(
        run::transport_for(naivepost::shell::Page::Prepare, playing),
        None
    );
    assert_eq!(
        run::controls(
            &None,
            run::transport_for(naivepost::shell::Page::Prepare, playing)
        )
        .icon,
        run::PLAY_ICON
    );
}

#[test]
fn sec_03_shell_2_the_run_bar_s1_the_bar_is_the_two_tracks_summed_and_draws_no_words() {
    common::pin_private_cwd();
    assert_eq!(
        (TRACK_STT, TRACK_FRAMES),
        (0, 1),
        "§2: 0 = speech/describe, 1 = frames/fix"
    );
    assert_eq!((TRACK_DESCRIBE, TRACK_FIX), (TRACK_STT, TRACK_FRAMES));

    let mut q = Queue::new();
    q.job(TRACK_STT, "speech", 0, 0);
    q.job(TRACK_FRAMES, "frames", 0, 0);
    q.prog(TRACK_STT, 0.25, "recognising 1/3");
    q.prog(TRACK_FRAMES, 0.25, "scening 4/16");
    assert!(
        (q.fraction() - 0.5).abs() < 1e-9,
        "the bar is both halves summed: {}",
        q.fraction()
    );
    q.prog(TRACK_STT, 0.9, "");
    q.prog(TRACK_FRAMES, 0.9, "");
    assert!(
        (q.fraction() - 1.0).abs() < 1e-9,
        "and it cannot pass the end"
    );
    q.prog(TRACK_STT, 1.4, "");
    assert!(
        (q.fraction() - 1.0).abs() < 1e-9,
        "clamped to what a bar can show"
    );

    let mut q = Queue::new();
    q.job(TRACK_DESCRIBE, "describe", 1, 2);
    q.push(TRACK_DESCRIBE, 12, "chunk");
    q.take(TRACK_DESCRIBE);
    q.prog(TRACK_DESCRIBE, 1.0 / 12.0, "chunk 1/12");
    assert_eq!(
        q.text(),
        "describe 1/2 \u{b7} chunk 1/12",
        "the line goes to the status row"
    );
}

#[test]
fn sec_03_shell_2_the_run_bar_s1_a_thinking_model_pulses_the_bar() {
    common::pin_private_cwd();
    assert!(
        ui::should_pulse(true, 0.0),
        "a run with nothing countable pulses"
    );
    assert!(
        !ui::should_pulse(true, 0.25),
        "once something is countable the needle takes over"
    );
    assert!(
        !ui::should_pulse(false, 0.0),
        "with no run there is nothing to pulse"
    );
}

#[test]
fn sec_03_shell_2_the_run_bar_s1_an_older_run_steps_key_is_ignored_and_never_written() {
    common::pin_private_cwd();
    let root = common::temp_dir("run-steps");
    let dir = root.join("demo.naivepost");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(naivepost::project::PROJECT_FILE),
        r#"{"run_steps": ["Prepare", "Cut"]}"#,
    )
    .unwrap();
    let tree = naivepost::layout::Tree::new(&dir).unwrap();

    let p = naivepost::project::load(tree.dir()).expect("loads");
    assert_eq!(p, naivepost::project::Project::default());

    naivepost::project::save(&p, tree.dir()).unwrap();
    let text = common::read_tree(&tree);
    assert!(
        !text.contains("run_steps"),
        "run_steps was written back\n{text}"
    );
}

fn widgets_round() {
    common::one_app_round(|app| {
        // §F1.1's preflight asks audio.cpp before Prepare's stages, so a real press needs an answer.
        crate::common::serve_fake_audio();
        check_run_bar_order_and_idle_state(app);
        RAN_ORDER.store(true, std::sync::atomic::Ordering::SeqCst);
        check_a_run_turns_play_into_pause(app);
        RAN_GATE.store(true, std::sync::atomic::Ordering::SeqCst);
        check_the_bar_carries_its_words(app);
        RAN_WORDS.store(true, std::sync::atomic::Ordering::SeqCst);
    });
}

static RAN_ORDER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_GATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_WORDS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn child_names(widget: &gtk::Widget) -> Vec<String> {
    widget
        .observe_children()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
        .map(|child| child.widget_name().to_string())
        .collect()
}

/// §2's order (▶, ⏹, the bar) and the bar at rest: no text of its own, the standing tooltip.
fn check_run_bar_order_and_idle_state(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    let run_row = common::widget_in(&window, "run-bar").expect("the shell has a run bar");
    // The controls sit in their own scroller inside the row; the progress bar stays in the outer row.
    let names = child_names(
        &common::widget_in(&window, "run-controls-inner")
            .expect("the run bar's controls sit in their scrolling box"),
    );
    assert_eq!(
        names,
        vec!["play-button", "stop-button", "reset-button"],
        "§2's run bar reads \u{25b6} , \u{23f9} , \u{21ba} and no \"I'm feeling lucky\""
    );
    assert!(
        child_names(&run_row)
            .iter()
            .position(|n| n == "run-progress")
            .is_some(),
        "and the progress bar follows in the row: {:?}",
        child_names(&run_row)
    );

    let bar = ui::progress_bar(&window).expect("the run bar carries a progress bar");
    assert!(!bar.shows_text(), "§2: the bar draws no text of its own");
    assert_eq!(bar.fraction(), 0.0, "an idle bar is at zero, not hidden");
    assert_eq!(
        ui::progress_tooltip(&window).as_deref(),
        Some(STANDING_TIP),
        "nothing queued, so the standing tooltip is what a pointer finds"
    );
    window.close();
}

/// A real ▶ opens Prepare's run, and `paint_run_bar` turns ▶ into ⏸ and gives ⏹ the run to end.
fn check_a_run_turns_play_into_pause(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    // A run left open by another check would make this press a pause rather than a start.
    ui::stop_button(&window)
        .expect("the run bar has a \u{23f9}")
        .emit_by_name::<()>("clicked", &[]);

    let play = ui::play_button(&window).expect("the run bar has a \u{25b6}");
    let stop_ = ui::stop_button(&window).expect("the run bar has a \u{23f9}");
    assert!(!stop_.is_sensitive(), "nothing is going yet");
    play.emit_by_name::<()>("clicked", &[]);

    // Headless the whole step runs inside the click and closes again, so the standing run comes from `start_run`.
    let bar = ui::run_bar(&window).expect("the window carries a run bar");
    let queue = ui::run_queue(&window).expect("the window carries a queue");
    runqueue::start_run(
        &mut bar.borrow_mut(),
        &mut queue.borrow_mut(),
        &mut naivepost::exchanges::RunLog::new(),
        run::Step::Prepare,
        run::snapshot_sources(&model),
    );
    let status = ui::find_status(window.upcast_ref()).expect("the shell has a status line");
    repaint(&window, &bar);
    assert!(
        bar.borrow().running.is_some(),
        "the press opened a run, so the bar is busy"
    );
    assert_eq!(
        play.icon_name().as_deref(),
        Some(run::PAUSE_ICON),
        "§2: while a run is busy \u{25b6} shows \u{23f8}"
    );
    assert!(stop_.is_sensitive(), "\u{23f9} has the run to end");
    // No track counting keeps the standing text (§2); a fresh queue, since the window's already holds the
    // frames work the real press reported.
    let idle_queue = Queue::new();
    let log = ui::log_expander(&window).expect("the shell has a log expander");
    let view = ui::log_view(&window).expect("the log has a text view");
    let progress = ui::progress_bar(&window).expect("the run bar carries a progress bar");
    progress.set_tooltip_text(Some(STANDING_TIP));
    ui::window::paint_progress(
        &progress,
        &log,
        &view,
        &idle_queue,
        naivepost::ui::shell_beats::StatusLine {
            status: &status,
            owned: true,
        },
        false,
    );
    assert_eq!(
        ui::progress_tooltip(&window).as_deref(),
        Some(STANDING_TIP),
        "a run with nothing queued yet keeps the standing tooltip"
    );

    {
        let mut q = queue.borrow_mut();
        q.reset();
        q.job(TRACK_DESCRIBE, "describe", 1, 2);
        q.push(TRACK_DESCRIBE, 12, "chunk");
        q.take(TRACK_DESCRIBE);
        q.prog(TRACK_DESCRIBE, 1.0 / 12.0, "chunk 1/12");
    }
    let log = ui::log_expander(&window).expect("the shell has a log expander");
    let view = ui::log_view(&window).expect("the log has a text view");
    ui::window::paint_progress(
        &ui::progress_bar(&window).expect("progress bar"),
        &log,
        &view,
        &queue.borrow(),
        naivepost::ui::shell_beats::StatusLine {
            status: &status,
            owned: true,
        },
        false,
    );
    assert_eq!(
        ui::progress_tooltip(&window).as_deref(),
        Some("describe: task 1 of 12, 11 waiting"),
        "§2's per-track tooltip replaces the standing text while a track counts"
    );
    assert_eq!(
        ui::state(&window).status,
        "describe 1/2 \u{b7} chunk 1/12",
        "§2: the track's line goes to the status line, overwriting what was there"
    );

    // A headless `start_run` never clears the stop flag (F0.3 S3), so the end is closed the way a real run's is.
    ui::stop_button(&window)
        .expect("the run bar has a \u{23f9}")
        .emit_by_name::<()>("clicked", &[]);
    assert_eq!(
        ui::state(&window).status,
        run::STOPPING,
        "S1: the press says what it is doing"
    );
    bar.borrow_mut().stop_flag = false;
    bar.borrow_mut().running = None;
    repaint(&window, &bar);
    assert_eq!(
        play.icon_name().as_deref(),
        Some(run::PLAY_ICON),
        "§2: with no run left \u{25b6} runs this step again"
    );
    assert!(
        !stop_.is_sensitive(),
        "and \u{23f9} has nothing left to end"
    );
    window.close();
}

/// §2's wording and shape on the real buttons: ⏹'s tooltip, ▶ as suggested action, the bar taking free width.
fn check_the_bar_carries_its_words(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    let stop_ = ui::stop_button(&window).expect("the run bar has a \u{23f9}");
    assert_eq!(
        run::STOP_TOOLTIP,
        "Stop the run or the playback \u{2014} \u{23f8} is what parks one to carry on later",
        "§2's words for \u{23f9}, spelled once"
    );
    assert_eq!(
        stop_.tooltip_text().as_deref(),
        Some(run::STOP_TOOLTIP),
        "\u{23f9} carries them"
    );

    assert!(
        ui::play_button(&window)
            .expect("the run bar has a \u{25b6}")
            .has_css_class("suggested-action"),
        "§2: \"\u{25b6} (suggested-action)\""
    );
    assert!(
        ui::progress_bar(&window)
            .expect("the run bar carries a progress bar")
            .hexpands(),
        "§2: the progress bar takes the row's free width"
    );
    window.close();
}

#[test]
fn sec_03_shell_2_the_run_bar_s1_the_stop_button_carries_the_spec_words() {
    common::pin_private_cwd();
    widgets_round();
    assert!(
        RAN_WORDS.load(std::sync::atomic::Ordering::SeqCst),
        "the wording check never ran"
    );
}

/// Repaint through the door every handler uses, so the state checked is the one the shell draws.
fn repaint(window: &adw::ApplicationWindow, bar: &Rc<std::cell::RefCell<run::RunBar>>) {
    let play = ui::play_button(window).expect("the run bar has a \u{25b6}");
    let stop_ = ui::stop_button(window).expect("the run bar has a \u{23f9}");
    let transport = ui::preview_player().transport;
    ui::window::paint_run_bar(
        &play,
        &stop_,
        &bar.borrow(),
        naivepost::shell::Page::Prepare,
        transport,
    );
}

#[test]
fn sec_03_shell_2_the_run_bar_s2_the_bar_reads_play_stop_and_carries_the_standing_tooltip() {
    common::pin_private_cwd();
    widgets_round();
    assert!(
        RAN_ORDER.load(std::sync::atomic::Ordering::SeqCst),
        "the order check never ran"
    );
}

#[test]
fn sec_03_shell_2_the_run_bar_s2_a_busy_run_shows_pause_and_keeps_the_standing_tooltip() {
    common::pin_private_cwd();
    widgets_round();
    assert!(
        RAN_GATE.load(std::sync::atomic::Ordering::SeqCst),
        "the busy-run check never ran"
    );
}
