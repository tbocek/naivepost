//! F6.2 §3 over the wire: the settings address points at a loopback fake and [`naivepost::llm_retry_leg`] is driven
//! directly; waits are recorded, not slept, and `false` from the sleep closure is ⏹ landing.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::common::{Fake, Reply};

use naivepost::server_leg;
use naivepost::services::{self, Endpoint};
use naivepost::settings::{self, Conf};

const MODEL: &str = "retry-model";
const STEP: &str = "f62test";

/// A status carrying an `error.message`, the shape llama.cpp-family servers answer with.
fn error(status: u16, message: &str) -> Reply {
    Reply::status(
        status,
        serde_json::json!({ "error": { "message": message } }).to_string(),
    )
}

fn good(content: &str) -> String {
    serde_json::json!({ "choices": [ { "message": { "content": content } } ] }).to_string()
}

/// Held while a scenario re-points the process-wide settings env.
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

fn fixture(tag: &str, address: &str) -> Fixture {
    let scenario = scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = std::env::temp_dir().join(format!("naivepost-f62wire-{tag}"));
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
    // Not left empty: the loopback default would make a poll sit in its connect timeout for the whole binary.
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

/// The lines the door logged; a `Mutex` because `log` reaches the sink as a shared `&dyn Fn`.
#[derive(Default)]
struct Sink(Arc<Mutex<Vec<String>>>);

impl Sink {
    fn log(&self) -> impl Fn(&str) {
        let held = self.0.clone();
        move |line: &str| held.lock().expect("sink lock").push(line.to_string())
    }

    fn lines(&self) -> Vec<String> {
        self.0.lock().expect("sink lock").clone()
    }

    /// §3's death line, `>>> <step>: the server went away mid-call (…) -- waiting T and asking again (i of 5)`.
    fn gone_lines(&self) -> Vec<String> {
        self.lines()
            .into_iter()
            .filter(|line| line.contains("the server went away mid-call"))
            .collect()
    }

    fn short_lines(&self) -> Vec<String> {
        self.lines()
            .into_iter()
            .filter(|line| line.contains("asked again after 2 s"))
            .collect()
    }
}

#[derive(Default)]
struct Waits(Arc<Mutex<Vec<u64>>>);

impl Waits {
    fn recorder(&self) -> impl Fn(u64) -> bool {
        let held = self.0.clone();
        move |seconds: u64| {
            held.lock().expect("waits lock").push(seconds);
            true
        }
    }

    /// Records waits and reports the `stop_at`-th one as stopped (⏹ landing during it).
    fn stopping_at(&self, stop_at: usize) -> impl Fn(u64) -> bool {
        let held = self.0.clone();
        move |seconds: u64| {
            let mut seen = held.lock().expect("waits lock");
            seen.push(seconds);
            seen.len() < stop_at
        }
    }

    fn seconds(&self) -> Vec<u64> {
        self.0.lock().expect("waits lock").clone()
    }
}

fn never_cancelled() -> impl Fn() -> bool {
    || false
}

fn body(text: &str) -> String {
    format!(r#"{{"model":"{MODEL}","messages":[{{"role":"user","content":"{text}"}}]}}"#)
}

/// One call through the door. `endpoint` is a parameter so a scenario can reach a second fake without a second
/// [`fixture`], which would deadlock on [`scenario_lock`].
fn ask(
    scene: &Fixture,
    endpoint: &Endpoint,
    text: &str,
    sink: &Sink,
    sleep: &dyn Fn(u64) -> bool,
) -> Result<server_leg::Sent, String> {
    let base = server_leg::base_row(services::Server::Llm, MODEL, "chat", "", STEP, "");
    naivepost::llm_retry_leg::chat_on(
        STEP,
        &scene.tree,
        &base,
        endpoint,
        &body(text),
        &never_cancelled(),
        &sink.log(),
        sleep,
    )
}

// Each scenario asks its own fake: whether an endpoint ever answered decides which of §3's two patiences applies.

/// The five waits are the whole rule, so they are asserted as the exact sequence.
#[test]
fn f6_2_s1_a_mid_call_death_walks_the_ladder_and_asks_the_same_request_again() {
    let llm = Fake::start(vec![Reply::hang_up()]);
    let scene = fixture("ladder", &llm.url());
    let sink = Sink::default();
    let waits = Waits::default();
    // Every attempt dies; the mid-call history §3 gates the ladder on is handed to this fresh port up front.
    naivepost::llm_retry_leg::note_answer(&scene.endpoint.url);
    let outcome = ask(
        &scene,
        &scene.endpoint,
        "same question",
        &sink,
        &waits.recorder(),
    );
    assert!(
        outcome.is_err(),
        "five deaths and the step fails: {outcome:?}"
    );
    assert!(
        outcome.is_err(),
        "five deaths and the step fails: {outcome:?}"
    );
    assert_eq!(
        waits.seconds(),
        vec![5, 20, 60, 120, 240],
        "§3's ladder in full, in order, no sixth wait"
    );
    let gone = sink.gone_lines();
    assert_eq!(gone.len(), 5, "one line per rung: {gone:?}");
    assert!(
        gone[0].starts_with(&format!(">>> {STEP}: the server went away mid-call ("))
            && gone[0].contains("-- waiting 5 s and asking again (1 of 5)"),
        "§3's line verbatim: {}",
        gone[0]
    );
    assert!(
        gone[4].contains("-- waiting 4 min and asking again (5 of 5)"),
        "the last rung says 4 min and 5 of 5: {}",
        gone[4]
    );
    // Every attempt reached the wire before the socket closed: seven identical bodies (the first dial, five retries,
    // and one more ask that got out before the ladder ran out).
    let asked: Vec<String> = llm.rest().into_iter().map(|seen| seen.body).collect();
    assert_eq!(asked.len(), 6, "six asks reached the wire: {}", asked.len());
    assert!(
        asked.windows(2).all(|pair| pair[0] == pair[1]),
        "every retry sent the identical body"
    );
}

#[test]
fn f6_2_s1_the_ladder_ends_and_a_stop_ends_it_early() {
    // A mid-call death, not a dead port: the ladder applies only to an endpoint that has answered.
    let llm = Fake::start(vec![Reply::ok(good("one")), Reply::hang_up()]);
    let scene = fixture("stopped", &llm.url());
    let warm = Sink::default();
    let warm_waits = Waits::default();
    let _ = ask(
        &scene,
        &scene.endpoint,
        "warm",
        &warm,
        &warm_waits.recorder(),
    );
    let sink = Sink::default();
    let waits = Waits::default();
    let outcome = ask(&scene, &scene.endpoint, "q", &sink, &waits.stopping_at(3));
    assert!(outcome.is_err(), "a stopped run gets no answer");
    assert_eq!(
        waits.seconds(),
        vec![5, 20, 60],
        "it stopped on the third rung, not the fifth"
    );
    let why = outcome.unwrap_err();
    assert!(
        why.contains("cancelled"),
        "the reason says the run was stopped, not that the server broke: {why}"
    );
    assert_eq!(
        sink.gone_lines().len(),
        3,
        "one line per rung it got through: {:?}",
        sink.gone_lines()
    );
}

/// A server that never answered is a down service (§02-services#1): §3's short patience, one retry after 2 s.
#[test]
fn f6_2_s1_a_server_that_never_answered_is_not_waited_through() {
    let dead = "http://127.0.0.1:1".to_string();
    let scene = fixture("never", &dead);
    let sink = Sink::default();
    let waits = Waits::default();
    let outcome = ask(&scene, &scene.endpoint, "q", &sink, &waits.recorder());
    let why = outcome.expect_err("a server that never answers still does not answer");
    assert_eq!(
        waits.seconds(),
        vec![2],
        "one short retry, no ladder: {:?}",
        waits.seconds()
    );
    assert!(
        sink.gone_lines().is_empty(),
        "no mid-call claim for a server never in one: {:?}",
        sink.gone_lines()
    );
    assert_eq!(
        sink.short_lines().len(),
        1,
        "the short retry is said once: {:?}",
        sink.short_lines()
    );
    assert!(
        why.contains("not answering"),
        "the reason names the server: {why}"
    );
}

/// A 4xx is the server answering: one more ask after 2 s, never a third.
#[test]
fn f6_2_s2_a_400_is_asked_again_once_after_2_s_then_stops() {
    let llm = Fake::start(vec![error(400, "bad schema here")]);
    let scene = fixture("four-hundred", &llm.url());
    let sink = Sink::default();
    let waits = Waits::default();
    let outcome = ask(&scene, &scene.endpoint, "q", &sink, &waits.recorder());
    assert!(
        outcome.is_err(),
        "a 400 that keeps answering 400 fails the step"
    );
    assert_eq!(
        waits.seconds(),
        vec![2],
        "the one short retry, and only that one"
    );
    assert_eq!(
        sink.short_lines().len(),
        1,
        "said once: {:?}",
        sink.short_lines()
    );
    assert!(
        sink.gone_lines().is_empty(),
        "a status is never \"the server went away\": {:?}",
        sink.gone_lines()
    );
    let asked: Vec<String> = llm.rest().into_iter().map(|seen| seen.body).collect();
    assert_eq!(asked.len(), 2, "two asks, never a third: {}", asked.len());
    assert_eq!(asked[0], asked[1], "the retry sent the identical body");
}

#[test]
fn f6_2_s2_a_down_server_is_asked_exactly_twice_over_the_wire() {
    // A listener that answers nothing, so the bodies on the wire count the asks (a dead port would show none).
    let llm = Fake::start(vec![Reply::hang_up()]);
    let scene = fixture("twice", &llm.url());
    // No mid-call history for this fresh port: the short-patience branch, not the ladder.
    let sink = Sink::default();
    let waits = Waits::default();
    let outcome = ask(&scene, &scene.endpoint, "q", &sink, &waits.recorder());
    let why =
        outcome.expect_err("a server that dies on every ask leaves the step without an answer");
    assert_eq!(
        waits.seconds(),
        vec![2],
        "one wait of 2 s, and no ladder: {:?}",
        waits.seconds()
    );
    assert_eq!(
        sink.short_lines().len(),
        1,
        "the short retry is said once: {:?}",
        sink.short_lines()
    );
    assert!(
        sink.gone_lines().is_empty(),
        "no death line for the short branch: {:?}",
        sink.gone_lines()
    );
    assert!(
        why.contains("not answering"),
        "the reason names the server: {why}"
    );
    let asked: Vec<String> = llm.rest().into_iter().map(|seen| seen.body).collect();
    assert_eq!(
        asked.len(),
        2,
        "two asks over the wire, never a third: {}",
        asked.len()
    );
}

/// §3: a 5xx naming a device or memory failure backs off like a transport death; a plain 500 keeps the 2 s retry.
#[test]
fn f6_2_s3_a_500_naming_a_device_backs_off_and_a_plain_500_does_not() {
    // One fixture for both halves (a second would deadlock on the lock); the plain-500 half dials a second fake.
    let oom = Fake::start(vec![error(
        500,
        "CUDA out of memory. Tried to allocate 2.00 GiB",
    )]);
    let scene = fixture("device", &oom.url());
    let sink = Sink::default();
    let waits = Waits::default();
    let outcome = ask(&scene, &scene.endpoint, "q", &sink, &waits.recorder());
    assert!(
        outcome.is_err(),
        "an out-of-memory that keeps failing fails the step"
    );
    assert_eq!(
        waits.seconds()[0],
        5,
        "a device failure backs off like a death rather than resending at 2 s: {:?}",
        waits.seconds()
    );

    let plain = Fake::start(vec![error(500, "internal server error")]);
    let plain_endpoint = Endpoint {
        url: plain.url(),
        key: scene.endpoint.key.clone(),
    };
    let sink2 = Sink::default();
    let waits2 = Waits::default();
    let outcome2 = ask(&scene, &plain_endpoint, "q", &sink2, &waits2.recorder());
    assert!(
        outcome2.is_err(),
        "a plain 500 fails the step after its one retry"
    );
    assert_eq!(
        waits2.seconds(),
        vec![2],
        "a plain 500 is resent soon, not waited through: {:?}",
        waits2.seconds()
    );
    assert!(
        sink2.gone_lines().is_empty(),
        "a status is never a death: {:?}",
        sink2.gone_lines()
    );
}
