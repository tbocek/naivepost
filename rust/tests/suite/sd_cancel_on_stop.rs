//! §02-services.md **§1 The four servers**, last paragraph: "Uploads, task runs and the sd.cpp
//! submit/poll ride the run's cancel context, so ⏹ aborts them." An abort that leaves the draw job
//! running on sd.cpp is not an abort, so `POST /sdcpp/v1/jobs/{id}/cancel` has to be a request the
//! program actually makes — this file asserts it off the requests a fake sd.cpp took, exactly as
//! `tests/suite/produce_upload_draw_wire.rs` does for the submit and the poll.
//!
//! Item id: `sec_02_services_1_the_four_servers`. **s12** is this cancel sentence.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use naivepost::produce_upload::DrawnJob;
use naivepost::produce_upload_draw as draw;
use naivepost::settings::{self, Conf};

use crate::common;

/// One request the fake took: method, path, and the status it answered with.
/// A fake sd.cpp answering every request with `status` and `body`.
fn fake_sd(status: u16, body: &str) -> common::Fake {
    common::Fake::start(vec![common::Reply::status(status, body)])
}

/// A session folder whose settings name this fake as the drawing server. The env and the settings file
/// are process-wide, so one scenario runs at a time — the same lock shape `produce_upload_draw_wire` uses.
struct Fixture {
    root: PathBuf,
    tree: naivepost::layout::Tree,
    _scenario: std::sync::MutexGuard<'static, ()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn fixture(tag: &str, sd_url: &str) -> Fixture {
    let scenario = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = std::env::temp_dir().join(format!("naivepost-sdcancel-{tag}"));
    let _ = std::fs::remove_dir_all(&root);
    let config = root.join("config");
    let data = root.join("data");
    let session = root.join("session.naivepost");
    std::fs::create_dir_all(&session).expect("session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario root");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", &config);
        std::env::set_var("XDG_DATA_HOME", &data);
        // A stray SD_SERVER in the shell would outrank nothing here, but clearing it keeps the fake the
        // only thing that can answer.
        std::env::set_var("SD_SERVER", "");
    }
    let paths = settings::from_environment().expect("settings folder");
    let mut conf = Conf::default();
    conf.sd_server = sd_url.to_string();
    settings::save(&paths, &conf).expect("settings written");
    let tree = naivepost::layout::Tree::new(&session).expect("a .naivepost folder is a project");
    Fixture {
        root,
        tree,
        _scenario: scenario,
    }
}

/// s12: the cancel really goes out — `POST /sdcpp/v1/jobs/<id>/cancel` — and its row lands in
/// `requests.tsv` like every other draw row.
#[test]
fn sec_02_services_1_the_four_servers_s12_a_cancel_posts_the_job_cancel_path() {
    let sd = fake_sd(200, r#"{"status":"cancelled"}"#);
    let url = sd.url();
    let scene = fixture("cancel-ok", &url);
    let job = DrawnJob {
        id: "job-42".to_string(),
    };

    draw::cancel(&scene.tree, &job).expect("the fake accepted the cancel");
    let seen = sd.next_seen();
    assert_eq!(seen.method, "POST", "§1's table gives the cancel POST");
    assert_eq!(
        seen.path, "/sdcpp/v1/jobs/job-42/cancel",
        "the job's own cancel path"
    );

    let rows = std::fs::read_to_string(scene.tree.requests_tsv()).expect("requests.tsv");
    assert!(
        rows.contains("thumbnail") && rows.lines().count() >= 2,
        "the cancel left its row: {rows}"
    );
}

/// s12: a refusal is said, not swallowed — the sentence names the drawing server (§Failure-is-specific).
#[test]
fn sec_02_services_1_the_four_servers_s12_a_refused_cancel_names_the_drawing_server() {
    let sd = fake_sd(500, "{}");
    let url = sd.url();
    let scene = fixture("cancel-bad", &url);
    let job = DrawnJob {
        id: "job-9".to_string(),
    };

    let why = draw::cancel(&scene.tree, &job).expect_err("a 500 is not an acceptance");
    assert!(
        why.contains(&url) && why.contains("500"),
        "the reason names the server and its answer: {why}"
    );
    let seen = sd.next_seen();
    assert_eq!(seen.path, "/sdcpp/v1/jobs/job-9/cancel");
}

/// s12: ⏹ during the one-per-second poll cancels the job before the stop is reported, exactly once, and
/// the loop still returns the same stop sentence it always did.
#[test]
fn sec_02_services_1_the_four_servers_s12_a_stop_during_the_poll_cancels_the_job() {
    let sd = fake_sd(200, r#"{"status":"queued","queue_position":3}"#);
    let url = sd.url();
    let scene = fixture("stop", &url);
    let job = DrawnJob {
        id: "job-stop".to_string(),
    };

    // Stop after the first ask: the loop polls once, then finds the run stopped on its next turn.
    let asks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let cancelled = || asks.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 1;
    let lines: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let logged = lines.clone();

    let stop = draw::wait_until_done(&scene.tree, &job, &cancelled, |line| {
        logged.lock().expect("the log").push(line.to_string())
    })
    .expect_err("a stopped run does not report a finished picture");
    assert!(
        stop.contains("stopped"),
        "the loop's own stop sentence is unchanged: {stop}"
    );

    // Whatever order the fake reports them in, exactly one poll and exactly one cancel went out, and no
    // second ask followed the stop.
    let mut paths = vec![sd.next_seen()];
    paths.extend(sd.rest());
    let cancels: Vec<&common::Seen> = paths
        .iter()
        .filter(|seen| seen.path.ends_with("/cancel"))
        .collect();
    assert_eq!(cancels.len(), 1, "one stop, one cancel: {paths:?}");
    assert_eq!(
        cancels[0].method, "POST",
        "§1's table gives the cancel POST"
    );
    assert_eq!(cancels[0].path, "/sdcpp/v1/jobs/job-stop/cancel");
    assert!(
        paths
            .iter()
            .any(|seen| seen.path == "/sdcpp/v1/jobs/job-stop"),
        "the loop polled the job before stopping: {paths:?}"
    );
}
