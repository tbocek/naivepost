//! F0.5 a run's bookkeeping through the press: a single-step ▶ closes what it opened, the queue's joined line
//! reaches the status row, and the close hands the audio unload over and takes the idle pulse down (§2, S2, S4).

use std::cell::RefCell;
use std::rc::Rc;

use crate::common;
use adw::prelude::*;
use naivepost::project::{Project, Source};
use naivepost::run::{self, RunBar};
use naivepost::runqueue::{self, Queue, TRACK_FRAMES};
use naivepost::ui;

/// `gtk4::init` may only be called once, and the widget round's application may already have done it.
static GTK_UP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn ensure_gtk() {
    use std::sync::atomic::Ordering::SeqCst;
    if GTK_UP.load(SeqCst) {
        return;
    }
    if !gtk4::is_initialized() {
        let _ = gtk4::init();
    }
    GTK_UP.store(true, SeqCst);
}

/// Stands the §S5-answering server up for the round, without writing a conf or touching `XDG_CONFIG_HOME`.
fn pressable_audio_server() -> String {
    let fake = common::Fake::answering(|seen| {
        if seen.path.contains("/v1/models") {
            common::AUDIO_MODELS.into()
        } else {
            "{\"ok\":true}".into()
        }
    });
    let url = fake.url();
    PRESS_SERVER.with(|slot| *slot.borrow_mut() = Some(fake));
    url
}

thread_local! {
    static PRESS_SERVER: std::cell::RefCell<Option<common::Fake>> = const { std::cell::RefCell::new(None) };
}

/// Requests the answering server has taken: the close's unload is one more.
fn press_server_hits() -> usize {
    PRESS_SERVER.with(|slot| slot.borrow().as_ref().map_or(0, |fake| fake.seen().len()))
}

/// Writes the conf into whatever root `XDG_CONFIG_HOME` names now, so it never fights another scenario's pin.
fn point_presses_at_the_answering_server() {
    let Some(url) = PRESS_SERVER.with(|slot| slot.borrow().as_ref().map(common::Fake::url)) else {
        return;
    };
    let paths =
        naivepost::settings::from_environment().expect("settings folder from the pinned env");
    let mut conf = naivepost::settings::Conf::default();
    conf.audio_server = url;
    naivepost::settings::save(&paths, &conf).expect("the press dials a server that answers §S5");
}
/// One application for every scenario (`gio` refuses a second `run_with_args`); it also brings GTK up.
fn window_round() {
    common::one_app_round(|app| {
        // §S5 asks audio.cpp before any stage runs; each scenario points at this server after its own pinning.
        pressable_audio_server();
        point_presses_at_the_answering_server();
        single_step_closes(app);
        line_overwrites(app);
        unload_handed_over(app);
        the_pulse_belongs_to_the_run();
        RAN.store(true, std::sync::atomic::Ordering::SeqCst);
    });
}

static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// S4: the run a single-step ▶ opened is closed by the time the press is over.
fn single_step_closes(app: &adw::Application) {
    let project = footage_project();
    let dir = scratch("close");
    std::env::set_current_dir(&dir).expect("cwd pinned to the temp root");
    // Re-point after this scenario pinned its own cwd: the round wrote its conf into the root before that.
    point_presses_at_the_answering_server();
    let window = ui::build_window(app, &project, "Prepare");
    window.present();

    let play = ui::play_button(&window).expect("the run bar has a ▶");
    // A ▶ over a run still standing pauses (F1.12 S1), so wait for an earlier scenario's close to land first.
    assert!(
        wait_until(
            || ui::run_bar(&window).is_some_and(|b| b.borrow().running.is_none()),
            "no run was open on this window's bar before the press"
        ),
        "a run from an earlier scenario never closed, so ▶ here would be a pause, not a step"
    );
    play.emit_by_name::<()>("clicked", &[]);
    // Prepare's ▶ hands its walk to a worker (§03-shell §1); the close lands when the window takes its answer.
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );

    let bar = ui::run_bar(&window).expect("the window carries a run bar");
    // The unload is a thread and the repaint lands on the main context: wait for `running` to go off.
    assert!(
        wait_until(
            || bar.borrow().running.is_none(),
            "S4: the step's own run closing when the press ended"
        ),
        "S4: the step's own run closed when the press ended"
    );
    // The refusal and the queue's line land on the main context, not inside `emit_by_name`: wait for the row.
    play.emit_by_name::<()>("clicked", &[]);
    assert!(
        wait_until(
            || ui::state(&window).status != run::PAUSING,
            "the second ▶ answering as a step, not a pause"
        ),
        "nothing was under way, so the second press is not a pause"
    );
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// §2 / S2: the queue's joined track line overwrites the status row, checked against `Queue::text_and_tip().0`.
fn line_overwrites(app: &adw::Application) {
    let project = footage_project();
    let dir = scratch("line");
    std::env::set_current_dir(&dir).expect("cwd pinned to the temp root");
    let window = ui::build_window(app, &project, "Prepare");
    window.present();

    let status =
        ui::find_status(window.upcast_ref()).expect("the log header carries the status line");
    status.set_text("something said before the run");
    let queue = ui::run_queue(&window).expect("the window carries a run queue");
    let bar = ui::run_bar(&window).expect("the window carries a run bar");
    runqueue::start_run(
        &mut bar.borrow_mut(),
        &mut queue.borrow_mut(),
        &mut naivepost::exchanges::RunLog::new(),
        run::Step::Prepare,
        run::snapshot_sources(&project),
    );
    report_frames(&queue);
    let joined = queue.borrow().text_and_tip().0;
    assert!(
        !joined.is_empty(),
        "a reported track has a line to show: {joined:?}"
    );

    // The log body is read through `ui::log_view`: the expander keeps it behind the log's scroller.
    let progress = ui::progress_bar(&window).expect("the run bar has a progress widget");
    let log = ui::log_expander(&window).expect("the shell has a log expander");
    use gtk4::prelude::*;
    let view = ui::log_view(&window).expect("the expander holds the log body");
    naivepost::ui::run_close::close_step_run(&bar, &queue, &status, &progress, &log, &view);
    assert_eq!(
        ui::state(&window).status,
        joined,
        "§2: the joined track line IS the status line now, sentinel gone"
    );
    assert_ne!(
        ui::state(&window).status,
        "something said before the run",
        "the run overwrote it"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every scenario runs inside this one round.
#[test]
fn f0_5_s2_the_press_stands_a_pulse() {
    window_round();
}

/// Nothing pumps the loop between the two reads, so a standing timer can only be the arming's doing.
fn the_pulse_belongs_to_the_run() {
    let handles = handles();
    assert!(
        !ui::shell_beats::pulse_standing_for_test(),
        "an idle process holds no pulse timer"
    );
    ui::shell_beats::arm_pulse(&handles.progress, &handles.bar, &handles.queue);
    assert!(
        ui::shell_beats::pulse_standing_for_test(),
        "§2: a run with nothing countable pulses the bar"
    );
    assert!(
        ui::shell_beats::should_pulse(true, 0.0),
        "a thinking model pulses"
    );
    assert!(
        !ui::shell_beats::should_pulse(true, 0.25),
        "once something counts, the needle owns the bar"
    );
    ui::shell_beats::arm_pulse(&handles.progress, &handles.bar, &handles.queue);
    close(&handles);
    assert!(
        !ui::shell_beats::pulse_standing_for_test(),
        "S4: closing the run takes the pulse down with it"
    );
}

#[test]
fn f0_5_bookkeeping_reaches_the_shell() {
    window_round();
    assert!(
        RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the widget rounds never ran"
    );
}

#[test]
fn f0_5_s4_the_close_hands_over_the_unload() {
    window_round();
}

/// §S4 "audio models unloaded off-thread" over a real socket: `fire_unload` re-reads audio.cpp's address per run.
fn unload_handed_over(app: &adw::Application) {
    // First in the round: the one scenario that pins `XDG_CONFIG_HOME`, before any press dials the default.
    let fake = common::Fake::start(vec![r#"{"ok":true}"#]);
    // This fake lists no models, so ▶ presses go to the answering server; this conf is the unload's.
    point_settings_at(&fake.url());
    // The press below points at the answering server, and this conf is written back before the unload.
    naivepost::ui::window::clear_logs_for_test();
    let handles = handles();
    handles.bar.borrow_mut().running = Some(run::Run {
        step: run::Step::Prepare,
        paused: false,
        log_expanded: true,
        sources: run::Snapshot::default(),
    });

    handles.status.set_text("a sentence from before the run");
    report_frames(&handles.queue);
    let joined = handles.queue.borrow().text_and_tip().0;
    close(&handles);
    naivepost::settings_probe::drain_unload(std::time::Duration::from_secs(5));
    let dialed = wait_until(|| !fake.seen().is_empty(), "the unload reached audio.cpp");
    assert!(dialed, "S4: the unload really telephoned audio.cpp");
    assert_eq!(
        fake.seen().last().map(|seen| seen.path.as_str()),
        Some("/v1/tasks/unload_all_models"),
        "and asked the endpoint Kind::UnloadAll names, not some other route"
    );
    assert_eq!(
        handles.status.text().as_str(),
        joined.as_str(),
        "§2: the close puts the run's words on the row"
    );
    assert!(
        handles.bar.borrow().running.is_none(),
        "S4: the close ends the run"
    );
    single_step_close_dials(app);
}

#[test]
fn f0_5_s4_the_single_step_close_dials_the_unload() {
    window_round();
}

/// §S4's unload at the other door, a single-step ▶; runs inside [`unload_handed_over`], which alone pins the conf.
fn single_step_close_dials(app: &adw::Application) {
    let project = footage_project();
    let window = ui::build_window(app, &project, "Prepare");
    window.present();
    naivepost::ui::window::clear_logs_for_test();
    // This fake lists no models, so the press dials the answering server, whose `hits` count the unload too.
    point_presses_at_the_answering_server();
    let dialled = press_server_hits();

    ui::play_button(&window)
        .expect("the run bar has a ▶")
        .emit_by_name::<()>("clicked", &[]);
    // Prepare's ▶ hands its walk to a worker (§03-shell §1); the close lands when the window takes its answer.
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );

    // Waited for: an earlier scenario's close can still be in flight (one process-wide bar list).
    let bar = ui::run_bar(&window).expect("the window carries a run bar");
    assert!(
        wait_until(
            || bar.borrow().running.is_none(),
            "S4: the ▶ press closing the run it opened"
        ),
        "S4: the ▶ press closed the run it opened"
    );
    naivepost::settings_probe::drain_unload(std::time::Duration::from_secs(5));
    assert!(
        wait_until(
            || press_server_hits() > dialled,
            "the single-step close dialled audio.cpp"
        ),
        "S4: the ▶ press hands the audio unload over through the real button too"
    );
    window.close();
}

/// Polls `ask` for up to ~5 s, well under §1's 20 s: the unload runs on its own thread (§S4).
fn wait_until(ask: impl Fn() -> bool, what: &str) -> bool {
    for _ in 0..100 {
        if ask() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    eprintln!("timed out waiting for {what}");
    false
}

/// Writes audio.cpp's address into the conf as the Settings dialog does; process-wide, so one scenario only.
fn point_settings_at(url: &str) {
    let root = scratch("unload");
    std::fs::create_dir_all(root.join("config")).expect("config home");
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario root");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
    }
    let paths =
        naivepost::settings::from_environment().expect("settings folder from the pinned env");
    let mut conf = naivepost::settings::Conf::default();
    conf.audio_server = url.to_string();
    naivepost::settings::save(&paths, &conf).expect("audio address written");
}

/// One frame track, half done: enough for the queue to have a joined line of its own.
fn report_frames(queue: &Rc<RefCell<Queue>>) {
    let mut q = queue.borrow_mut();
    q.job(TRACK_FRAMES, "frames", 1, 2);
    q.push(TRACK_FRAMES, 4, "frame");
    q.prog(TRACK_FRAMES, 0.5, "frame 2/4");
}

/// A project whose Prepare step has work, so ▶ starts rather than refuses.
fn footage_project() -> Project {
    Project {
        sources: vec![Source {
            path: "project:sources/lecture.mkv".into(),
            footage: true,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("naivepost-f05-live-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch folder");
    dir
}

struct Handles {
    bar: Rc<RefCell<RunBar>>,
    status: gtk4::Label,
    progress: gtk4::ProgressBar,
    log: gtk4::Expander,
    log_view: gtk4::TextView,
    queue: Rc<RefCell<Queue>>,
}

fn close(handles: &Handles) {
    naivepost::ui::run_close::close_step_run(
        &handles.bar,
        &handles.queue,
        &handles.status,
        &handles.progress,
        &handles.log,
        &handles.log_view,
    );
}

/// GTK comes from the round's application: a second `gtk4::init()` after `adw::Application::run` crashes GDK.
fn handles() -> Handles {
    ensure_gtk();
    Handles {
        bar: Rc::new(RefCell::new(RunBar::default())),
        status: gtk4::Label::new(None),
        progress: gtk4::ProgressBar::new(),
        log: gtk4::Expander::new(None),
        log_view: gtk4::TextView::new(),
        queue: Rc::new(RefCell::new(Queue::new())),
    }
}
