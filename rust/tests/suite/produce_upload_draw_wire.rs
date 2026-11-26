//! F5.6 S6 over the wire: `produce_upload_draw` dialling a fake sd.cpp named by `sd_server` in the settings
//! (§02-services#1); submit goes to `/sdcpp/v1/img_gen`, each poll to `/sdcpp/v1/jobs/<id>`.

use std::path::PathBuf;

use naivepost::produce_upload as up;
use naivepost::produce_upload_draw as draw;
use naivepost::settings::{self, Conf};

use crate::common;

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
    let root = std::env::temp_dir().join(format!("naivepost-f56draw-{tag}"));
    let _ = std::fs::remove_dir_all(&root);
    let config = root.join("config");
    let data = root.join("data");
    let session = root.join("session.naivepost");
    std::fs::create_dir_all(&session).expect("session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario root");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", &config);
        std::env::set_var("XDG_DATA_HOME", &data);
        // Clear a stray exported SD_SERVER so only the fake answers.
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

/// The job id in the reply is the only handle the two job kinds have.
#[test]
fn f5_6_s6_the_submit_leg_dials_img_gen_and_reads_the_job_id() {
    let sd = common::Fake::start(vec![serde_json::json!({ "id": "job-77" }).to_string()]);
    let scene = fixture("submit", &sd.url());
    let body = up::request_body(
        &up::draw_prompt("brighten it", up::Band::Upper),
        Some("no blur"),
        1280,
        720,
        &[],
    );
    let job = draw::submit(&scene.tree, &body).expect("the fake queued the job");
    assert_eq!(job.id, "job-77", "the id came off the reply");
    let seen = sd.next_seen();
    assert_eq!(seen.path, "/sdcpp/v1/img_gen", "§3.5's submit path");
    let sent: serde_json::Value = serde_json::from_str(&seen.body).expect("the body is JSON");
    assert_eq!(
        sent["width"], 1280,
        "the frame is the video's shape at long side 1280"
    );
    assert_eq!(sent["height"], 720);
    assert_eq!(sent["seed"], -1, "a fresh draw every time");
    assert_eq!(sent["output_format"], "png");
    assert!(
        sent["prompt"]
            .as_str()
            .unwrap_or_default()
            .contains("Do not write any words"),
        "the no-words tail belongs in the prompt: {sent}"
    );
}

/// The lines are §F5.6's `drawing (<status>)` / `drawing (<status>, N ahead in the queue)`.
#[test]
fn f5_6_s6_the_poll_leg_reports_status_and_queue() {
    let sd = common::Fake::start(vec![
        serde_json::json!({ "status": "queued", "queue_position": 3 }).to_string(),
        serde_json::json!({ "status": "drawing" }).to_string(),
        serde_json::json!({ "status": "done" }).to_string(),
    ]);
    let scene = fixture("poll", &sd.url());
    let job = up::DrawnJob {
        id: "job-77".to_string(),
    };
    let mut lines: Vec<String> = Vec::new();
    let started = std::time::Instant::now();
    let last = draw::wait_until_done(&scene.tree, &job, &|| false, |line| {
        lines.push(line.to_string())
    })
    .expect("the job finished");
    assert!(last.done, "the loop stops on the answer that says done");
    assert_eq!(
        lines.len(),
        3,
        "one line per answer that changed: {lines:?}"
    );
    assert_eq!(
        lines[0], "drawing (queued, 3 ahead in the queue)",
        "{}",
        lines[0]
    );
    assert_eq!(lines[1], "drawing (drawing)", "{}", lines[1]);
    assert_eq!(lines[2], "drawing (done)", "{}", lines[2]);
    for _ in 0..3 {
        let seen = sd.next_seen();
        assert_eq!(
            seen.path, "/sdcpp/v1/jobs/job-77",
            "the job kind carries its id"
        );
    }
    let elapsed = started.elapsed();
    // Three asks cannot finish inside two seconds at one per second (§F5.6).
    assert!(
        elapsed >= std::time::Duration::from_millis(1900),
        "three asks at one per second take about two seconds: {elapsed:?}"
    );
    assert_eq!(
        draw::poll_interval(),
        std::time::Duration::from_secs(1),
        "the spec's cadence"
    );
}

/// A minute of "running" is one line, not sixty.
#[test]
fn f5_6_s6_the_poll_leg_says_a_status_once_while_it_stands() {
    let sd = common::Fake::start(vec![
        serde_json::json!({ "status": "running" }).to_string(),
        serde_json::json!({ "status": "running" }).to_string(),
        serde_json::json!({ "status": "running" }).to_string(),
        serde_json::json!({ "status": "done" }).to_string(),
    ]);
    let scene = fixture("poll-once", &sd.url());
    let job = up::DrawnJob {
        id: "job-78".to_string(),
    };
    let mut lines: Vec<String> = Vec::new();
    draw::wait_until_done(&scene.tree, &job, &|| false, |line| {
        lines.push(line.to_string())
    })
    .expect("the job finished");
    assert_eq!(
        lines,
        vec![
            "drawing (running)".to_string(),
            "drawing (done)".to_string()
        ],
        "three asks that said running are one line"
    );
}

/// S5: a failed draw keeps the published text rather than losing an LLM call.
#[test]
fn f5_6_s6_a_down_image_server_keeps_the_published_text() {
    let live = common::Fake::start(Vec::<String>::new());
    let scene = fixture("down", &live.url());
    let dead = { "http://127.0.0.1:1".to_string() };
    let paths = settings::from_environment().expect("settings folder");
    let mut conf = settings::read(&paths).expect("settings read back");
    conf.sd_server = dead.clone();
    settings::save(&paths, &conf).expect("address moved");
    // Publish first, as the walk does (S5), then fail the draw.
    let record = naivepost::project::Publish {
        prompt: "brighten it".to_string(),
        thumb_title: "A win nobody expected".to_string(),
        ..Default::default()
    };
    naivepost::publish::save(&record, &scene.tree).expect("publish.json written");
    let body = up::request_body("brighten it", None, 1280, 720, &[]);
    let err = draw::submit(&scene.tree, &body).expect_err("nothing listens there");
    assert!(
        err.contains(&dead),
        "the reason names the address tried: {err}"
    );
    assert!(
        naivepost::publish::is_written(&scene.tree),
        "the publish files survive a failed draw (S5)"
    );
    assert_eq!(live.seen().len(), 0, "the live fake was never dialled");
}
