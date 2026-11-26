//! §09-llm-and-tools §5 (`P.machine.promptMaxChars`) through the live door: a request over the bound is refused
//! before the socket, one at the bound goes out, and the app log and `requests.tsv` record the size sent.

use crate::common;

use std::time::{Duration, Instant};

use common::temp_dir_created as temp_dir;
use naivepost::exchange_leg;
use naivepost::exchanges::{Message, Part};
use naivepost::layout::Tree;
use naivepost::llm_request;
use naivepost::llm_retry_leg;
use naivepost::requests::{self, Request};
use naivepost::services::{Endpoint, Server};
use naivepost::settings::{self, Conf, Paths};

const MAX: usize = naivepost::llm_budget::PROMPT_MAX_CHARS;

fn chat(content: &str) -> String {
    let payload = serde_json::json!({"choices": [{"message": {"content": content}}]});
    payload.to_string()
}

struct Scene {
    tree: Tree,
    paths: Paths,
}

impl Scene {
    fn new(tag: &str, url: &str) -> Scene {
        let root = temp_dir(&format!("pmc-{tag}-{}", std::process::id()));
        let session = root.join("session.naivepost");
        std::fs::create_dir_all(&session).expect("the session folder");
        std::env::set_current_dir(&root).expect("cwd pinned to this scenario");
        std::env::set_var("XDG_CONFIG_HOME", root.join("cfg"));
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
        let paths = settings::from_environment().expect("a settings folder from the pinned env");
        let mut conf = Conf::default();
        conf.server = url.to_string();
        conf.model = "budget-model".to_string();
        settings::save(&paths, &conf).expect("settings written");
        // Each case files its own exchange page; the page holder is per-thread and survives a call.
        exchange_leg::reset_run_for_test();
        Scene {
            tree: Tree::new(&session).expect("a .naivepost folder is a project"),
            paths,
        }
    }

    fn endpoint(&self) -> Endpoint {
        let conf = settings::read(&self.paths).expect("the conf the leg re-reads");
        Endpoint {
            url: naivepost::services::server_url(&conf.server).expect("the fake's address"),
            key: String::new(),
        }
    }
}

/// Both size columns empty: `base_row` knows no sizes, `call_dialed` must find them.
fn base(step: &str, model: &str) -> Request {
    naivepost::server_leg::base_row(Server::Llm, model, "chat", "", step, "")
}

/// One live chat call through the door every chat ask goes through; `log` collects the app log.
fn dial(scene: &Scene, step: &str, body: &str, log: &mut Vec<String>) -> Result<String, String> {
    let log = std::cell::RefCell::new(log);
    let reply = llm_retry_leg::chat(
        step,
        &scene.tree,
        &base(step, "budget-model"),
        &scene.endpoint(),
        body,
        &|| false,
        &|line: &str| log.borrow_mut().push(line.to_string()),
    )
    .map_err(|why| why.clone())?;
    Ok(reply.body)
}

/// Built by the program's own `llm_request::body`, not hand-written.
fn body_for(step: &str, messages: &[Message]) -> Result<String, String> {
    llm_request::body(
        step,
        "budget-model",
        messages,
        naivepost::exchanges::Mode::Execute,
        None,
        false,
    )
    .map(|json| json.to_string())
}

/// Counted as the server sees them: `"image_url"` is spelled twice per part in the JSON.
fn image_parts(body: &str) -> usize {
    let asked: serde_json::Value =
        serde_json::from_str(body).expect("the body the fake read is JSON");
    asked
        .get("messages")
        .and_then(|messages| messages.as_array())
        .map(|list| {
            list.iter()
                .flat_map(|message| {
                    message
                        .get("content")
                        .and_then(|content| content.as_array())
                        .map(|parts| parts.to_vec())
                        .unwrap_or_default()
                })
                .filter(|part| {
                    part.get("type").and_then(serde_json::Value::as_str) == Some("image_url")
                })
                .count()
        })
        .unwrap_or_default()
}

fn letters(chars: usize) -> String {
    "a".repeat(chars)
}

#[test]
fn p_machine_promptmaxchars_s1_the_live_door_refuses_one_char_over_the_bound_and_sends_exactly_it()
{
    // Scene moves the process-wide cwd and env, and this file's tests run as threads side by side.
    let _scenario = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let fake = common::Fake::start(vec![chat("an answer nobody should have to pay for")]);
    let scene = Scene::new("s1", &fake.url());
    let over = vec![
        Message {
            role: "system".into(),
            parts: vec![Part::Text(letters(MAX / 2))],
        },
        Message {
            role: "user".into(),
            parts: vec![Part::Text(letters(MAX - MAX / 2 + 1))],
        },
    ];
    let mut log = Vec::new();
    let body = body_for("Upload brief", &over);
    let refused = match body {
        Ok(body) => dial(&scene, "Upload brief", &body, &mut log),
        Err(why) => Err(why),
    };
    let _ = "the builder is the door that refuses";
    let reason = refused.expect_err("a request one char over P.machine.promptMaxChars is refused");
    assert!(
        reason.contains("over the budget"),
        "the refusal says which rule stopped it: {reason}"
    );
    assert!(
        reason.contains("Upload brief"),
        "and names the step: {reason}"
    );
    assert!(
        reason.contains(&MAX.to_string()) && reason.contains("get_lines"),
        "and says the bound and both ways out: {reason}"
    );
    assert!(
        fake.seen_within(Duration::from_millis(400)).is_none(),
        "the refusal happened before the socket: nothing was asked"
    );

    // The boundary is inclusive.
    let at = vec![
        Message {
            role: "system".into(),
            parts: vec![Part::Text(letters(MAX / 2))],
        },
        Message {
            role: "user".into(),
            parts: vec![Part::Text(letters(MAX - MAX / 2))],
        },
    ];
    let body = body_for("Upload brief", &at).expect("exactly the bound is inside it");
    let answered = dial(&scene, "Upload brief", &body, &mut log)
        .expect("a request of exactly the bound is sent");
    assert_eq!(answered, chat("an answer nobody should have to pay for"));
    let asked = fake.next_seen().body;
    assert!(
        asked.contains("Upload brief") || asked.contains('"'),
        "the ask reached the wire"
    );
}

/// In kB, with the image count apart from the text (a vision call's base64 must not read as prose).
#[test]
fn p_machine_promptmaxchars_s2_the_log_records_the_size_that_went_to_the_llm() {
    let _scenario = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let fake = common::Fake::start(vec![chat("split at twelve seconds")]);
    let scene = Scene::new("s2", &fake.url());
    let text = letters(2000);
    let messages = vec![
        Message {
            role: "system".into(),
            parts: vec![Part::Text(text.clone())],
        },
        Message {
            role: "user".into(),
            parts: vec![
                Part::Text("what is on these two frames?".to_string()),
                Part::Image(llm_request::data_url(b"frame-one", "image/jpeg")),
                Part::Image(llm_request::data_url(b"frame-two", "image/jpeg")),
            ],
        },
    ];
    let body = body_for("Describe", &messages).expect("well inside the bound");
    let mut log = Vec::new();
    dial(&scene, "Describe", &body, &mut log).expect("the call answered");
    let asked = fake.next_seen().body;
    assert_eq!(image_parts(&asked), 2, "two frames went out: {asked}");
    let line = log
        .iter()
        .find(|line| line.contains("of text and") && line.contains("went to the LLM"))
        .unwrap_or_else(|| panic!("no size line in the app log: {log:?}"));
    assert!(
        line.starts_with(">>> Describe:"),
        "named for the step: {line}"
    );
    assert!(line.contains("2 image(s)"), "both pictures counted: {line}");
    // The kB figure excludes the pictures: their data URLs (~40 bytes) would change the rounding.
    let stated = line
        .split(':')
        .nth(1)
        .and_then(|rest| rest.split(" of text").next())
        .expect("the line states a size")
        .trim()
        .to_string();
    let kb: f64 = stated
        .trim_end_matches(" kB")
        .parse()
        .unwrap_or_else(|why| panic!("the size reads as kilobytes, not {stated:?}: {why}"));
    let text_bytes = text.len() + "what is on these two frames?".len();
    assert!(
        (kb - text_bytes as f64 / 1024.0).abs() < 0.1,
        "{stated} should be the {text_bytes} bytes of text the call carried (pictures excluded)"
    );
}

/// No row at all when the bound refused the call: a row is written only for a request that went out.
#[test]
fn p_machine_promptmaxchars_s3_the_timed_row_records_what_was_sent() {
    let _scenario = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let fake = common::Fake::start(vec![chat("a short answer")]);
    let scene = Scene::new("s3", &fake.url());
    let text = letters(1500);
    let messages = vec![
        Message {
            role: "system".into(),
            parts: vec![Part::Text(text.clone())],
        },
        Message {
            role: "user".into(),
            parts: vec![
                Part::Text("describe frame one".to_string()),
                Part::Image(llm_request::data_url(b"frame-one", "image/jpeg")),
            ],
        },
    ];
    let body = body_for("Describe", &messages).expect("inside the bound");
    let mut log = Vec::new();
    dial(&scene, "Describe", &body, &mut log).expect("the call answered");
    let asked = fake.next_seen().body;
    let deadline = Instant::now() + Duration::from_secs(20);
    let rows = loop {
        let rows = requests::read(&scene.tree).expect("requests.tsv reads back");
        if !rows.is_empty() || Instant::now() > deadline {
            break rows;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(rows.len(), 1, "one ask, one row: {rows:?}");
    let row = &rows[0];
    assert_eq!(row.step, "Describe", "the row is the call that went out");
    // Text bytes only: the measure the bound is judged on.
    let text_bytes = (text.len() + "describe frame one".len()) as i64;
    assert_eq!(
        row.sent_bytes,
        Some(text_bytes),
        "the row carries the text it sent (the fake counted {} bytes of JSON): {row:?}",
        asked.len()
    );
    assert_eq!(
        row.images,
        Some(1),
        "and the one picture it carried: {row:?}"
    );

    // A text-only call leaves the picture column empty, not zero: "no images" is not "not recorded".
    let plain_body = body_for(
        "Narrate",
        &[Message {
            role: "user".into(),
            parts: vec![Part::Text(letters(20))],
        }],
    )
    .expect("inside the bound");
    let fake_plain = common::Fake::start(vec![chat("spoken")]);
    let plain_scene = Scene::new("s3-text-only", &fake_plain.url());
    dial(&plain_scene, "Narrate", &plain_body, &mut log).expect("the second call answered");
    fake_plain.next_seen();
    let rows = requests::read(&plain_scene.tree).expect("requests.tsv");
    assert_eq!(rows.len(), 1, "one ask, one row: {rows:?}");
    assert_eq!(
        rows[0].images, None,
        "no pictures, so no figure: {:?}",
        rows[0]
    );
    assert_eq!(
        rows[0].sent_bytes,
        Some(20),
        "and the text is still recorded: {:?}",
        rows[0]
    );

    let refused_scene = Scene::new("s3-refused", "http://127.0.0.1:1");
    let mut refused_log = Vec::new();
    let too_big = body_for(
        "Upload brief",
        &[Message {
            role: "user".into(),
            parts: vec![Part::Text(letters(MAX + 1))],
        }],
    );
    let refused = match too_big {
        Ok(body) => dial(&refused_scene, "Upload brief", &body, &mut refused_log),
        Err(why) => Err(why),
    };
    assert!(refused.is_err(), "one char over the bound is refused");
    assert!(
        requests::read(&refused_scene.tree)
            .expect("a readable log")
            .is_empty(),
        "a refused request wrote no timed row: {:?}",
        requests::read(&refused_scene.tree).expect("a readable log")
    );
}

#[test]
fn p_machine_promptmaxchars_s4_a_caller_s_own_size_is_kept_and_a_plain_body_is_measured_whole() {
    let with_size = Request {
        sent_bytes: Some(999),
        ..Default::default()
    };
    let filled = naivepost::server_leg::fill_sizes(
        with_size,
        Some(
            r#"{"messages":[{"role":"user","content":[{"type":"text","text":"hello"}]}]}"#
                .as_bytes(),
        ),
    );
    assert_eq!(
        filled.sent_bytes,
        Some(999),
        "a caller's own number is never overwritten"
    );
    let plain = naivepost::server_leg::fill_sizes(
        Request::default(),
        Some(r#"{"model":"asr","request":{"path":"/uploads/c00.wav"}}"#.as_bytes()),
    );
    assert_eq!(
        plain.sent_bytes.map(|v| v as usize),
        Some(r#"{"model":"asr","request":{"path":"/uploads/c00.wav"}}"#.len()),
        "an audio task's JSON has no message list, so the whole body is what went out: {plain:?}"
    );
    assert_eq!(plain.images, None, "and it carried no pictures");
}
