//! §09-llm-and-tools#10-every-request-timed-new: the run's own close (`run_close::close_step_run`) logs the closing
//! per-service line in the shell log. One scenario at a time: the rows are filed beside the process cwd.

use adw::prelude::*;
use naivepost::layout::Tree;
use naivepost::requests::{self, Request, Service};
use naivepost::ui;

use crate::common;

/// A temp root whose session folder is the open project, with `cwd` pinned to it while it lives.
struct Scenario {
    tree: Tree,
    _scenario: std::sync::MutexGuard<'static, ()>,
    _root: std::path::PathBuf,
}

fn scenario(tag: &str) -> Scenario {
    let guard = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = std::env::temp_dir().join(format!("naivepost-s0910close-{tag}"));
    let _ = std::fs::remove_dir_all(&root);
    let session = naivepost::startup::session_dir(&root);
    std::fs::create_dir_all(&session).expect("session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario root");
    Scenario {
        tree: Tree::new(&session).expect("a .naivepost folder is a project"),
        _scenario: guard,
        _root: root,
    }
}

/// A row that spent a known time on the wire.
fn worked(service: Service, step: &str, kind: &str, on_wire_s: f64) -> Request {
    Request {
        started: "2026-10-18 10:00:00.000".to_string(),
        step: step.to_string(),
        job: kind.to_string(),
        service,
        model: "qwen-vl".to_string(),
        kind: kind.to_string(),
        on_wire_s: Some(on_wire_s),
        ..Default::default()
    }
}

/// One GTK application for the binary: `gio` refuses a second `run_with_args`.
static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn window_round() {
    common::one_app_round(|app| {
        closing_line_lands_in_the_window_log(app);
        RAN.store(true, std::sync::atomic::Ordering::SeqCst);
    });
}

/// One footage source, so a ▶ press finds a step to run.
fn footage_project() -> naivepost::project::Project {
    naivepost::project::Project {
        sources: vec![naivepost::project::Source {
            path: "project:sources/lecture.mkv".into(),
            footage: true,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn closing_line_lands_in_the_window_log(app: &adw::Application) {
    let scene = scenario("window");
    let model = footage_project();
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    naivepost::ui::window::clear_logs_for_test();

    // The program's own start door, which also marks the run's rows.
    let bar = ui::run_bar(&window).expect("the shell carries a run bar");
    let queue = ui::run_queue(&window).expect("the shell carries a queue");
    naivepost::runqueue::start_run(
        &mut bar.borrow_mut(),
        &mut queue.borrow_mut(),
        &mut naivepost::exchanges::RunLog::new(),
        naivepost::run::Step::Prepare,
        naivepost::run::Snapshot::default(),
    );
    requests::record(&scene.tree, &worked(Service::Llm, "Prepare", "chat", 20.0)).unwrap();
    requests::record(&scene.tree, &worked(Service::Audio, "Prepare", "asr", 6.0)).unwrap();

    // The call a finished single-step ▶ makes, with the same handles.
    let status = ui::find_status(window.upcast_ref()).expect("the shell has a status line");
    let progress = ui::progress_bar(&window).expect("the run bar has a progress widget");
    let log = ui::log_expander(&window).expect("the shell has a log expander");
    let view = ui::log_view(&window).expect("the expander holds the log body");
    ui::run_close::close_step_run(&bar, &queue, &status, &progress, &log, &view);

    let lines = ui::window_logs();
    let said = lines
        .iter()
        .find(|line| line.starts_with(">>> requests:"))
        .unwrap_or_else(|| panic!("the close wrote no closing line, log was {lines:?}"));
    assert!(said.contains("llm 1 in 20s on the wire"), "{said}");
    assert!(said.contains("; audio 1 in 6s"), "{said}");
    assert!(
        !said.contains("image"),
        "an untouched service says nothing: {said}"
    );
    window.close();
}

#[test]
fn sec_09_llm_and_tools_10_every_request_timed_new_s12_the_run_close_logs_one_line_per_service() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the closing-line round never ran"
    );
}
