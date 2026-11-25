//! §02-services §1 S6: each server takes one request at a time, different servers run side by side (09 §4) —
//! proven around the real HTTP dial. Each test has its own fake server, since the gate registry is process-wide.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use naivepost::audio_task::{self, Ask};
use naivepost::bodies::{self, ServerPath};
use naivepost::settings::{self, Conf, Paths};
use naivepost::slot_gate;

use crate::common;

struct Dirs {
    paths: Paths,
}

impl Dirs {
    fn new(label: &str, url: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "np-svcs6-{label}-{pid}-{n}",
            pid = std::process::id(),
            n = COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&root);
        let paths = Paths {
            config_dir: root.join("cfg/naivepost"),
            data_dir: root.join("data/naivepost"),
        };
        let mut conf = Conf::default();
        conf.audio_server = url.to_string();
        settings::save(&paths, &conf).expect("the conf");
        Dirs { paths }
    }
}

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A fake audio.cpp whose connections live until released, so a dial in flight holds a slot.
fn held_server() -> (String, Releaser) {
    let gate = Arc::new(Mutex::new(false));
    let shared = gate.clone();
    let fake = common::Fake::raw(move |_, stream| {
        // Read and left unanswered until the test says so, as a busy model's request is.
        let deadline = Instant::now() + Duration::from_secs(20);
        while !*shared.lock().expect("the release flag") && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        common::fake::write_reply(
            stream,
            &common::Reply::ok(r#"{"text":"hello there","words":[]}"#),
        );
    });
    (fake.url(), Releaser { gate, fake })
}

struct Releaser {
    gate: Arc<Mutex<bool>>,
    fake: common::Fake,
}

impl Releaser {
    fn release(&self) {
        *self.gate.lock().expect("the release flag") = true;
    }

    /// True once a request has arrived and been read: the dial is on the wire.
    fn arrived(&self) -> bool {
        !self.fake.seen().is_empty()
    }
}

impl Drop for Releaser {
    fn drop(&mut self) {
        self.release();
    }
}

fn dial(dirs: &Dirs, step: &str, model: &str) -> Result<String, String> {
    dial_at(&dirs.paths, None, step, model)
}

/// [`dial`] with a session tree, so the timed row lands in `requests.tsv`. The env is pinned once in `main`, not
/// per dial: these dials block on purpose, and a lock held across one would starve the other tests.
fn dial_at(
    paths: &Paths,
    tree: Option<naivepost::layout::Tree>,
    step: &str,
    model: &str,
) -> Result<String, String> {
    let audio = ServerPath::from_upload("/uploads/c00.wav").expect("absolute");
    audio_task::dial(
        &tree,
        paths,
        Ask {
            step,
            job: "c00.wav",
            task: "asr",
        },
        model,
        &bodies::asr_body(model, &audio, "en"),
    )
}

fn pin_env() {
    std::env::remove_var("NAIVEPOST_TTS_URL");
    std::env::remove_var("AUDIOCPP_SERVER");
}

fn dial_async(
    dirs: &'static Dirs,
    step: &'static str,
    model: &'static str,
) -> std::thread::JoinHandle<bool> {
    std::thread::spawn(move || dial(dirs, step, model).is_ok())
}

#[test]
fn sec_02_services_1_the_four_servers_s6_one_slot_admits_one_request_at_a_time() {
    let (url, releaser) = held_server();
    pin_env();
    let dirs = Box::leak(Box::new(Dirs::new("s6a", &url)));
    let model = "gate-one-slot";

    let first = dial_async(dirs, "Prepare", model);
    // The first dial holds its slot once the server has read its request.
    wait_until(|| releaser.arrived(), "the first dial reached the server");
    // The gate is keyed by the URL the door resolved (`server_url` trims a trailing slash).
    let seen = slot_gate::holders(&url);
    assert_eq!(seen.len(), 1);

    let second = dial_async(dirs, "Marking", model);
    std::thread::sleep(Duration::from_millis(120));
    assert!(
        !second.is_finished(),
        "with one slot taken the second request has to wait, not go out"
    );

    releaser.release();
    assert!(
        first.join().expect("the first dial ends"),
        "the first succeeded"
    );
    wait_until(
        || second.is_finished(),
        "the released slot went to whoever waited",
    );
    assert!(
        second.join().expect("the second dial ends"),
        "the second succeeded after the wait"
    );
    assert!(
        slot_gate::holders(&url).is_empty(),
        "both slots came back: {:?}",
        slot_gate::holders(&url)
    );
}

#[test]
fn sec_02_services_1_the_four_servers_s6_two_models_on_one_server_take_turns() {
    let (url, releaser) = held_server();
    pin_env();
    let dirs = Box::leak(Box::new(Dirs::new("s6b", &url)));

    let first = dial_async(dirs, "Prepare", "gate-asr-model");
    wait_until(|| releaser.arrived(), "the first dial reached the server");
    let second = dial_async(dirs, "Marking", "gate-other-model");
    std::thread::sleep(Duration::from_millis(120));
    assert!(
        !second.is_finished(),
        "a request for another model on the same server waits behind the first"
    );
    assert_eq!(
        slot_gate::holders(&url).len(),
        1,
        "one request on the server"
    );

    releaser.release();
    assert!(first.join().expect("first done"));
    wait_until(|| second.is_finished(), "the server went to the waiter");
    assert!(second.join().expect("second done"));
}

/// §09 §10's `requests.tsv` "how long it waited for its server" column.
#[test]
fn sec_02_services_1_the_four_servers_s6_a_row_written_after_a_wait_carries_the_wait() {
    let (url, releaser) = held_server();
    pin_env();
    let dirs = Dirs::new("s6c", &url);
    let project =
        std::env::temp_dir().join(format!("np-svcs6-proj-{}.naivepost", std::process::id()));
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).expect("the project folder");
    let tree = naivepost::layout::Tree::new(&project).expect("a session tree");
    let model = "gate-wait-column";

    let held = std::thread::spawn({
        let paths = dirs.paths.clone();
        move || dial_at(&paths, None, "Prepare", model)
    });
    wait_until(
        || !slot_gate::holders(&url).is_empty(),
        "the first dial holds the slot",
    );
    let waited = std::thread::spawn({
        let paths = dirs.paths.clone();
        let timed = tree.clone();
        move || dial_at(&paths, Some(timed), "Marking", model)
    });
    std::thread::sleep(Duration::from_millis(150));
    releaser.release();
    assert!(held.join().expect("first dial").is_ok());
    assert!(waited.join().expect("second dial").is_ok());

    let rows = std::fs::read_to_string(tree.requests_tsv()).expect("requests.tsv");
    let row = rows.lines().last().expect("a row");
    let fields: Vec<&str> = row.split('\t').collect();
    // Column 12 is `wait_s`; empty means "never queued".
    let wait_field = fields.get(12).copied().unwrap_or_default();
    assert!(
        !wait_field.is_empty(),
        "the waiting row records its wait: {row}"
    );
    let secs: f64 = wait_field
        .parse()
        .expect("the wait column parses as seconds");
    assert!(
        secs > 0.0,
        "the wait is a positive number of seconds: {row}"
    );
}

fn wait_until(check: impl Fn() -> bool, why: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !check() {
        assert!(Instant::now() < deadline, "timed out: {why}");
        std::thread::sleep(Duration::from_millis(10));
    }
}
