//! F6.1 S5 over the wire: a server that refuses the `tools` field, dialled for real through the settings address.
//! The checks share this binary on three ports, re-writing the settings between them.

use std::path::PathBuf;

use naivepost::produce_upload_call as call;
use naivepost::project::Publish;
use naivepost::settings::{self, Conf};

use crate::common;

const MODEL: &str = "refusing-model";

/// Must contain "tool" ([`naivepost::degraded::tools_refused`]'s test) and not "stop"/"end of turn".
const REFUSAL: &str = "the requested tools field is not supported by this server";

/// A §3.9 answer `produce_upload::peel` reads ("Title:" is no label: `labelled_value` wants ≥ 4 uppercase).
const TITLE_ANSWER: &str = "TITLE: a win nobody expected\nA loss everybody saw coming.";
const TITLE_FIRST: &str = "TITLE: first attempt\nThe first description.";

fn envelope(content: &str) -> String {
    serde_json::json!({ "choices": [ { "message": { "content": content } } ] }).to_string()
}

fn refusal_body() -> String {
    serde_json::json!({ "error": { "message": REFUSAL, "type": "invalid_request_error" } })
        .to_string()
}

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

fn fixture(tag: &str, address: &str) -> Fixture {
    let scenario = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = std::env::temp_dir().join(format!("naivepost-f61wire-{tag}"));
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
    // Left empty, a drawing poll would sit in the loopback default's connect timeout for the whole binary.
    conf.sd_server = "http://127.0.0.1:1".to_string();
    settings::save(&paths, &conf).expect("settings written");
    let tree = naivepost::layout::Tree::new(&session).expect("a .naivepost folder is a project");
    Fixture {
        root,
        tree,
        _scenario: scenario,
    }
}

fn cancelled() -> impl Fn() -> bool {
    || false
}

fn silent(_line: &str) {}

fn frames<'a>(moments: &'a [f64], starts: &'a [f64]) -> call::Frames<'a> {
    // 1.0 is a project with no opinion (`Project::default().interval`).
    call::Frames {
        moments,
        starts,
        interval: 1.0,
        clips: &[],
        narration: &[],
    }
}

fn offers_tools(body: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .is_some_and(|value| value.get("tools").is_some())
}

fn messages_of(body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| value.get("messages").cloned())
        .map(|messages| messages.to_string())
        .unwrap_or_default()
}

/// §2's memory is per server, so the count proves it held across two calls of the same flow.
fn window_refusals() -> Vec<String> {
    naivepost::ui::window::window_logs()
        .into_iter()
        .filter(|line| line.contains("the server refused the request with tools"))
        .collect()
}

#[test]
fn f6_1_s5_a_server_that_refuses_tools_is_asked_again_without_them() {
    // One refused round, its resend, then the loop's quiet-round nudge (§2 S3); the check is on the first two.
    let llm = common::Fake::start(vec![
        common::Reply::status(400, refusal_body()),
        common::Reply::status(200, envelope(TITLE_ANSWER)),
    ]);
    let scene = fixture("refused", &llm.url());
    let moments = [1.0f64];
    let starts = [0.0f64];
    let collected = call::call(
        &scene.tree,
        "",
        "BRIEF",
        &Publish::default(),
        &frames(&moments, &starts),
        false,
        &cancelled(),
        silent,
    );
    let got = collected.expect("the resend without tools answered");
    assert!(
        got.publish.thumb_title.contains("a win nobody expected"),
        "the resent answer is what the record got: {:?}",
        got.publish.thumb_title
    );

    let asked: Vec<String> = llm.rest().into_iter().map(|seen| seen.body).collect();
    assert!(
        asked.len() >= 2,
        "the refusal and its resend both reached the server: {}",
        asked.len()
    );
    assert!(
        offers_tools(&asked[0]),
        "the first request offered the job's tools"
    );
    // §09 §4: every chat call is streamed, the upload text's included.
    for body in &asked {
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(body).expect("a JSON body")["stream"],
            serde_json::json!(true),
            "the upload text asks streamed: {body}"
        );
    }
    assert!(
        !offers_tools(&asked[1]),
        "the resent request carries no `tools` field"
    );
    assert_eq!(
        messages_of(&asked[0]),
        messages_of(&asked[1]),
        "S5 resends the IDENTICAL request minus the field"
    );

    // Said exactly once, on the log sink every headless flow writes to.
    let lines = window_refusals();
    assert_eq!(
        lines.len(),
        1,
        "the refusal is logged exactly once: {lines:?}"
    );
    assert!(
        lines[0].contains(REFUSAL),
        "the line quotes the server's reason: {}",
        lines[0]
    );
    assert!(
        lines[0].starts_with(&format!(">>> {}:", call::STEP)),
        "named by step: {}",
        lines[0]
    );
}

/// This is what stops narrate's three attempts logging the same refusal three times.
#[test]
fn f6_1_s5_a_refusal_is_remembered_so_the_next_attempt_sends_no_tools_field() {
    // Every later round, the loop's quiet-round nudge (§2 S3) included, gets the prose answer.
    let llm = common::Fake::start(vec![
        common::Reply::status(400, refusal_body()),
        common::Reply::status(200, envelope(TITLE_FIRST)),
    ]);
    let scene = fixture("remembered", &llm.url());
    let moments = [1.0f64];
    let starts = [0.0f64];
    let run_once = || {
        call::call(
            &scene.tree,
            "",
            "BRIEF",
            &Publish::default(),
            &frames(&moments, &starts),
            false,
            &cancelled(),
            silent,
        )
    };
    let first = run_once().expect("the refused call still answered");
    assert!(first.publish.thumb_title.contains("first attempt"));
    assert_eq!(
        window_refusals().len(),
        1,
        "first call said it once: {:?}",
        window_refusals()
    );

    let second = run_once().expect("the second call answers without being refused");
    assert!(
        !second.publish.thumb_title.is_empty(),
        "the remembered-refusal call still got its title: {:?}",
        second.publish.thumb_title
    );
    let asked: Vec<String> = llm.rest().into_iter().map(|seen| seen.body).collect();
    assert!(
        asked.len() >= 3,
        "both calls reached the server: {}",
        asked.len()
    );
    assert!(
        !offers_tools(asked.last().expect("at least one request")),
        "a remembered refusal means no `tools` field on the next call"
    );
    assert_eq!(
        window_refusals().len(),
        1,
        "said once for the SERVER, not once per attempt: {:?}",
        window_refusals()
    );
}

#[test]
fn f6_1_s5_a_dead_server_is_not_read_as_a_refusal() {
    // A 500 whose message says nothing about tools: `degraded::tools_refused` must not read it as a refusal.
    let llm = common::Fake::start(vec![common::Reply::status(
        500,
        serde_json::json!({ "error": { "message": "internal server error" } }).to_string(),
    )]);
    let scene = fixture("dead", &llm.url());
    let moments = [1.0f64];
    let starts = [0.0f64];
    let outcome = call::call(
        &scene.tree,
        "",
        "BRIEF",
        &Publish::default(),
        &frames(&moments, &starts),
        false,
        &cancelled(),
        silent,
    );
    assert!(
        outcome.is_err(),
        "a dead server fails the call, it does not degrade it: {outcome:?}"
    );
    let asked = llm.next_seen().body;
    assert!(
        offers_tools(&asked),
        "the request went out with its tools: {asked}"
    );
    // §3 (F6.2) gives an unusable 500 one short retry; neither request is a resend without tools.
    let rest: Vec<String> = llm.rest().into_iter().map(|seen| seen.body).collect();
    assert!(
        rest.iter().all(|body| offers_tools(body)),
        "every request still offered the job's tools -- nothing was resent without the field: {} more",
        rest.len()
    );
    assert!(
        window_refusals().is_empty(),
        "no refusal is claimed for a server that merely died: {:?}",
        window_refusals()
    );
}
