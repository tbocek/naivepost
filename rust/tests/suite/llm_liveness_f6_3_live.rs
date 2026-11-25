//! F6.3 §4 live: a chat call under the stall watch while a real socket answers nothing (silence 3 s, heartbeat 1 s).
//! Its own binary: `llm_liveness` reads each §4 seam once per process, so nothing here may want the real bounds.

use std::path::PathBuf;
use std::sync::Mutex;

use naivepost::server_leg;
use naivepost::services::{self, Endpoint};
use naivepost::settings::{self, Conf};

const MODEL: &str = "f63model";
const STEP: &str = "f63live";

/// §4's bounds in real seconds (silence 3, heartbeat 1): the program's own seams, each read once per process.
fn bounds() {
    std::env::set_var("NAIVEPOST_LLM_STALL_SECONDS", "3");
    std::env::set_var("NAIVEPOST_LLM_HEARTBEAT_SECONDS", "1");
    // §3's ladder under §4's watch, scaled down so patience does not dominate a check about silence.
    std::env::set_var("NAIVEPOST_RETRY_SCALE", "1000");
}

/// Set the seams, then prove the program read them: an earlier read names itself instead of a mystery wait.
fn bounds_agreed() {
    bounds();
    assert_eq!(
        naivepost::llm_liveness::stall_seconds(),
        3,
        "the silence seam was already read at §4's default by something earlier in this process"
    );
    assert_eq!(
        naivepost::llm_liveness::heartbeat_seconds(),
        1,
        "the heartbeat must be 1 s here"
    );
}

/// A listener that reads each request and writes nothing back, holding the socket open (§4's worst case).
fn silent_llm() -> String {
    crate::common::Fake::silent().url()
}

fn scenario_lock() -> &'static Mutex<()> {
    static SCENARIO: std::sync::OnceLock<Mutex<()>> = std::sync::OnceLock::new();
    SCENARIO.get_or_init(|| Mutex::new(()))
}

struct Fixture {
    root: PathBuf,
    tree: naivepost::layout::Tree,
    endpoint: Endpoint,
    _scenario: std::sync::MutexGuard<'static, ()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Settings + data + project under one temp root, with the LLM address pointed at `address`.
fn fixture(tag: &str, address: &str) -> Fixture {
    bounds_agreed();
    let scenario = scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    // A ⏹ left pressed by an earlier test stops a leg before it dials (§3), which looks like a silent server.
    naivepost::cancel_leg::clear();
    let root = std::env::temp_dir().join(format!("naivepost-f63live-{tag}"));
    let _ = std::fs::remove_dir_all(&root);
    let config = root.join("config");
    let data = root.join("data");
    let session = root.join("session.naivepost");
    std::fs::create_dir_all(&session).expect("session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario root");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", &config);
        std::env::set_var("XDG_DATA_HOME", &data);
    }
    let paths = settings::from_environment().expect("settings folder from the pinned env");
    let mut conf = Conf::default();
    conf.model = MODEL.to_string();
    conf.server = address.to_string();
    // No drawing server: left empty it falls back to loopback and a poll waits out that connect timeout.
    conf.sd_server = "http://127.0.0.1:1".to_string();
    settings::save(&paths, &conf).expect("settings written");
    let tree = naivepost::layout::Tree::new(&session).expect("a .naivepost folder is a project");
    let endpoint = services::llm_endpoint(&conf);
    Fixture {
        root,
        tree,
        endpoint,
        _scenario: scenario,
    }
}

fn chat_body(text: &str) -> String {
    format!(r#"{{"model":"{MODEL}","messages":[{{"role":"user","content":"{text}"}}]}}"#)
}

/// One call through the door; §3's waits are recorded rather than slept.
fn ask(scene: &Fixture, text: &str) -> Result<server_leg::Sent, String> {
    let base = server_leg::base_row(services::Server::Llm, MODEL, "chat", "", STEP, "");
    naivepost::llm_retry_leg::chat_on(
        STEP,
        &scene.tree,
        &base,
        &scene.endpoint,
        &chat_body(text),
        &|| false,
        &|_| {},
        &|_| true,
    )
}

#[test]
fn f6_3_s1_live_a_silent_server_is_given_up_over_the_wire() {
    let address = silent_llm();
    let scene = fixture("stall", &address);
    // Only what this call logs: other checks in this binary write to the same log.
    let logs_from = naivepost::ui::window_logs().len();
    let started = std::time::Instant::now();
    let outcome = ask(&scene, "say something");
    let took = started.elapsed();
    assert!(
        took < std::time::Duration::from_secs(25),
        "the call was waited on for {took:?}, not given up"
    );
    let why = outcome.expect_err("a server that answers nothing must not come back as an answer");
    // The watch owns silence (§4): the socket has no bound of its own, so only the watch says this.
    assert!(why.contains("nothing arrived in 3s"), "{why}");
    let said = {
        let lines = naivepost::ui::window_logs();
        lines[logs_from..]
            .iter()
            .find(|line| line.starts_with(">>> f63live:") && line.contains("giving up"))
            .cloned()
            .unwrap_or_else(|| {
                panic!(
                    "the give-up belongs in the log the user reads: {:?}",
                    &lines[logs_from..]
                )
            })
    };
    assert_eq!(said, ">>> f63live: nothing for 3s \u{2014} giving up");
}

#[test]
fn f6_3_s1_live_the_heartbeat_ticks_while_the_server_is_silent() {
    // A one-second minute against a three-second bound: the guard says "nothing yet" twice before it gives up.
    let address = silent_llm();
    let scene = fixture("heartbeat", &address);
    let logs_from = naivepost::ui::window_logs().len();
    let outcome = ask(&scene, "say something");
    let why = outcome.expect_err("a silent server is still given up");
    assert!(why.contains("nothing arrived in 3s"), "{why}");
    let lines = naivepost::ui::window_logs();
    let heartbeats = lines[logs_from..]
        .iter()
        .filter(|line| line.starts_with(">>> f63live:") && line.contains("nothing yet,"))
        .map(|line| (*line).clone())
        .collect::<Vec<String>>();
    assert!(
        heartbeats.len() >= 2,
        "the guard must tick every minute, not once: {heartbeats:?}"
    );
    assert_eq!(heartbeats[0], ">>> f63live: nothing yet, 1s in");
    assert_eq!(heartbeats[1], ">>> f63live: nothing yet, 2s in");
}

/// §10: whatever §4's watch ends, the request still leaves its row in the project's `requests.tsv`.
#[test]
fn f6_3_s1_live_a_stalled_call_is_recorded_in_requests_tsv() {
    let address = silent_llm();
    let scene = fixture("stall-row", &address);
    let outcome = ask(&scene, "say nothing");
    let why = outcome.expect_err("a server that answers nothing must not come back as an answer");
    assert!(why.contains("nothing arrived in 3s"), "{why}");

    let mine: Vec<naivepost::requests::Request> = naivepost::requests::read(&scene.tree)
        .expect("requests.tsv reads back")
        .into_iter()
        .filter(|row| row.step == STEP)
        .collect();
    assert!(
        !mine.is_empty(),
        "a call the watch gave up on still left its line: {mine:?}"
    );
    for row in &mine {
        // §4's give-up is its own outcome, not a generic error, so a silent server reads apart from a broken one (§10).
        assert!(
            matches!(row.outcome, naivepost::requests::Outcome::Stalled),
            "§4's ending is its own outcome in the row, got {:?}",
            row.outcome
        );
    }
    assert_eq!(mine[0].attempt, 1, "the first line is the first try");
    assert!(
        mine[0].on_wire_s.unwrap_or(-1.0) >= 2.5,
        "and it costs the silence bound that ended it (§4's 3 s here), got {:?}",
        mine[0].on_wire_s
    );
    if mine.len() > 1 {
        // §10: a retry is a line of its own.
        let numbers: Vec<u32> = mine.iter().map(|row| row.attempt).collect();
        let expected: Vec<u32> = (1..=numbers.len() as u32).collect();
        assert_eq!(
            numbers, expected,
            "each attempt is numbered once, in order: {mine:?}"
        );
    }
}
