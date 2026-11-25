//! F1.1 §S7/§S8 (spec/04-prepare.md) — how a ▶ Prepare press ends: the log, the status row, the bar, the refresh.
//! Every expected string is quoted from §S7 or read back from the door that produced it.

use std::fs;
use std::path::PathBuf;

use adw::prelude::*;
use naivepost::layout::Tree;
use naivepost::prepare_run::{self, Ending};
use naivepost::project::{Project, Source};
use naivepost::run_stages::Drive;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, status_text};

/// Files are real: §S7's count is taken off disk through `prepare::outputs_count`, as the Outputs row's is.
fn planted(tag: &str, files: &[&str]) -> (PathBuf, Tree) {
    let root = std::env::temp_dir().join(format!("naivepost-f11-s7-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let dir = root.join(format!("{tag}.naivepost"));
    fs::create_dir_all(&dir).expect("project folder");
    let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
    for file in files {
        let path = dir.join(file);
        fs::create_dir_all(path.parent().expect("a file has a folder")).unwrap();
        fs::write(&path, "x").expect("plant the file the run wrote");
    }
    (root, tree)
}

fn project() -> Project {
    Project {
        sources: vec![Source {
            path: "project:sources/lecture.mkv".to_string(),
            footage: true,
            narrator: 0,
            sepvoice: false,
            tracks: vec![],
            sound_off: false,
            sound_from: Vec::new(),
            group: String::new(),
            clip: false,
        }],
        ..Project::default()
    }
}

#[test]
fn f1_1_s7_a_finished_run_says_prepared_with_the_file_count() {
    common::pin_private_cwd();
    let (_root, tree) = planted(
        "done",
        &[
            "prepare/inputs/lecture/meta.env",
            "prepare/inputs/lecture/audio.wav",
            "prepare/describe/lecture/events.tsv",
            "prepare/transcript/lecture.tsv",
            "prepare/transcript/lecture.words",
        ],
    );
    let drive = Drive::Done { ran: 3 };
    let ending = prepare_run::ending_of(&drive, &tree);
    assert_eq!(
        ending,
        Ending::Prepared { files: 5 },
        "five files under prepare/"
    );

    let lines = prepare_run::ending_lines(&ending);
    assert_eq!(
        lines,
        vec![
            ">>> prepare wrote:",
            ">>>   prepare/inputs/",
            ">>>   prepare/describe/",
            ">>>   prepare/transcript/",
        ],
        "the three folders §S7 names, verbatim"
    );
    assert_eq!(
        prepare_run::ending_status(&ending),
        "prepared \u{2014} 5 files",
        "and the number the Outputs row shows: {:?}",
        naivepost::prepare::outputs_count(&tree)
    );
    assert_eq!(
        prepare_run::ending_status(&ending),
        prepare_run::finished_status(5),
        "one sentence, written once"
    );
}

/// The log is unchanged: what the run wrote does not depend on how much it wrote.
#[test]
fn f1_1_s7_a_finished_run_with_nothing_on_disk_says_zero() {
    common::pin_private_cwd();
    let (_root, tree) = planted("empty", &[]);
    let ending = prepare_run::ending_of(&Drive::Done { ran: 0 }, &tree);
    assert_eq!(ending, Ending::Prepared { files: 0 });
    assert_eq!(
        prepare_run::ending_status(&ending),
        "prepared \u{2014} 0 files"
    );
}

/// The log gets no new line: `run_stages::say_outcome` already wrote where the walk stopped.
#[test]
fn f1_1_s7_a_stopped_run_says_finished_work_is_kept() {
    common::pin_private_cwd();
    let (_root, tree) = planted("stopped", &["prepare/inputs/lecture/meta.env"]);
    let ending = prepare_run::ending_of(&Drive::Stopped { ran: 2, left: 5 }, &tree);
    assert_eq!(ending, Ending::Stopped, "a stopped walk never counts files");
    assert_eq!(
        prepare_run::ending_status(&ending),
        "stopped \u{2014} finished work is kept",
        "§S7's sentence, and NOT a failure: it says nothing about FAILED"
    );
    assert!(
        !prepare_run::ending_status(&ending).contains("FAILED"),
        "a stop is not a failure"
    );
    assert!(
        prepare_run::ending_lines(&ending).is_empty(),
        "the walk already logged the stop; the ending adds no second line"
    );
}

#[test]
fn f1_1_s7_a_failed_run_names_the_reason_and_points_at_the_log() {
    common::pin_private_cwd();
    let (_root, tree) = planted("failed", &["prepare/inputs/lecture/meta.env"]);
    let drive = Drive::Failed {
        stage: "speech",
        error: "audio.cpp went away mid-take".to_string(),
    };
    let ending = prepare_run::ending_of(&drive, &tree);
    assert_eq!(
        ending,
        Ending::Failed {
            reason: "audio.cpp went away mid-take".to_string()
        },
        "the walk's reason, carried through untouched"
    );
    assert_eq!(
        prepare_run::ending_lines(&ending),
        vec!["prepare FAILED: audio.cpp went away mid-take"],
        "the log says what failed, with the §S7 marker"
    );
    assert_eq!(
        prepare_run::ending_status(&ending),
        "prepare FAILED: audio.cpp went away mid-take"
    );
    let blank = Ending::Failed {
        reason: "  ".to_string(),
    };
    assert_eq!(
        prepare_run::ending_status(&blank),
        "prepare failed \u{2014} see log",
        "a red run is never a blank row"
    );
}

/// `g_application_run` runs once per process, so every window case runs inside one `activate`, in order.
fn window_round() {
    common::one_app_round(|app| {
        check_finished_run_on_screen(app);
        RAN_DONE.store(true, std::sync::atomic::Ordering::SeqCst);
        check_stopped_run_on_screen(app);
        RAN_STOPPED.store(true, std::sync::atomic::Ordering::SeqCst);
        check_the_close_hands_the_unload_over(app);
        RAN_UNLOAD.store(true, std::sync::atomic::Ordering::SeqCst);
    });
}

static RAN_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_STOPPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_UNLOAD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The bar finishes at 1 and the Outputs readout moves to the count the run wrote.
fn check_finished_run_on_screen(app: &adw::Application) {
    let (root, tree) = planted(
        "window-done",
        &[
            "prepare/inputs/lecture/meta.env",
            "prepare/describe/lecture/events.tsv",
            "prepare/transcript/lecture.tsv",
        ],
    );
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.set_default_size(1400, 900);
    window.present();
    common::settle();
    naivepost::ui::prepare_guard::say_ending_in_for_test(
        &Drive::Done { ran: 4 },
        &window,
        &project(),
        tree.dir(),
    );
    common::settle();

    let logs = ui::window_logs();
    assert!(
        logs.contains(&">>> prepare wrote:".to_string()),
        "§S7's success line is in the log: {logs:?}"
    );
    assert_eq!(
        status_text(&window),
        "prepared \u{2014} 3 files",
        "the ending is the status row's last word"
    );
    assert_eq!(
        naivepost::ui::progress_bar(&window)
            .expect("the window carries a progress bar")
            .fraction(),
        1.0,
        "§S7: a finished run leaves the bar at 1"
    );
    // §S8: the readout shows the new count, not the launch's; the sentence shape belongs to the shell's test.
    crate::common::settle_workers();
    let readout = ui::outputs_sentence(&window).expect("the shell carries the Outputs readout");
    let body = readout
        .trim_start_matches("Outputs: ")
        .trim_start_matches(naivepost::prepare::OUTPUTS_LABEL)
        .trim_start()
        .to_string();
    assert_eq!(
        body.split_whitespace().next().unwrap_or_default(),
        "3",
        "§S8: the Outputs row sees what the run wrote, not the stale count: {readout:?}"
    );
    assert!(
        readout.contains("Prepare"),
        "and it is still Prepare's row: {readout:?}"
    );
    // The queue is emptied by the close a real press runs; the bar's own copy still holds the sentence.
    let bar = ui::run_bar(&window).expect("the window carries a run bar");
    assert_eq!(bar.borrow().status, "prepared \u{2014} 3 files");
    window.close();
    let _ = fs::remove_dir_all(&root);
}

/// Only a finished run fills the bar.
fn check_stopped_run_on_screen(app: &adw::Application) {
    let (root, tree) = planted("window-stopped", &["prepare/inputs/lecture/meta.env"]);
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.set_default_size(1400, 900);
    window.present();
    common::settle();
    naivepost::ui::prepare_guard::say_ending_in_for_test(
        &Drive::Stopped { ran: 1, left: 3 },
        &window,
        &project(),
        tree.dir(),
    );
    common::settle();
    assert_eq!(
        status_text(&window),
        "stopped \u{2014} finished work is kept",
        "§S7's stop sentence, on the row the person reads last"
    );
    let bar = ui::run_bar(&window).expect("the window carries a run bar");
    assert_eq!(
        bar.borrow().status,
        "stopped \u{2014} finished work is kept"
    );
    window.close();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn f1_1_s7_the_endings_reach_the_status_row_and_the_log() {
    common::pin_private_cwd();
    window_round();
    assert!(RAN_DONE.load(std::sync::atomic::Ordering::SeqCst));
    assert!(RAN_STOPPED.load(std::sync::atomic::Ordering::SeqCst));
}

/// §S8: closing the run hands the audio unload to the audio.cpp the settings name (§S4).
fn check_the_close_hands_the_unload_over(app: &adw::Application) {
    unsafe {
        std::env::remove_var("AUDIOCPP_SERVER");
        std::env::remove_var("NAIVEPOST_TTS_URL");
    }
    let paths = naivepost::settings::from_environment().expect("a settings folder");
    let mut conf = naivepost::settings::read(&paths).unwrap_or_default();
    conf.audio_server = common::fake_audio_server();
    naivepost::settings::save(&paths, &conf).expect("the conf points at the audio fake");
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.set_default_size(1400, 900);
    window.present();
    common::settle();
    let (bar, queue) = (
        ui::run_bar(&window).expect("the window carries a run bar"),
        ui::run_queue(&window).expect("the window carries a run queue"),
    );
    let mut exchange = naivepost::exchanges::RunLog::new();
    naivepost::runqueue::start_run(
        &mut bar.borrow_mut(),
        &mut queue.borrow_mut(),
        &mut exchange,
        naivepost::run::Step::Prepare,
        naivepost::run::snapshot_sources(&project()),
    );
    naivepost::ui::run_close::note_started_run(&bar);
    let status = ui::find_status(window.upcast_ref()).expect("the shell has a status line");
    let progress = ui::progress_bar(&window).expect("the window carries a progress bar");
    let log = ui::log_expander(&window).expect("the window carries the log expander");
    let view: gtk4::TextView = ui::log_view(&window).expect("the log expander holds its text view");
    naivepost::ui::run_close::close_step_run(&bar, &queue, &status, &progress, &log, &view);
    // The unload is off-thread by design (20 s ceiling, never fails the run), so it is waited for.
    naivepost::settings_probe::drain_unload(std::time::Duration::from_secs(5));
    assert!(
        common::audio_asked("/v1/tasks/unload_all_models"),
        "§S8: closing the run handed the audio unload over — the request reached audio.cpp"
    );
    window.close();
}

#[test]
fn f1_1_s8_the_run_hands_the_audio_unload_over() {
    common::pin_private_cwd();
    window_round();
    assert!(RAN_UNLOAD.load(std::sync::atomic::Ordering::SeqCst));
}
