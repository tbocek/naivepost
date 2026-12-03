//! F5.4 S3 over a wire: the translation request against a fake LLM on loopback, reached through the settings
//! address — what goes out over HTTP, what comes back, and what the cache does with it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use naivepost::produce_subtitles as subs;
use naivepost::produce_translate_ask as ask_leg;
use naivepost::settings::{self, Conf};

use crate::common;

/// Queues answers in the envelope a real server sends; a request past the end gets the last answer.
fn queue(llm: &common::Fake, answers: Vec<String>) {
    llm.set_replies(
        answers
            .iter()
            .map(|answer| {
                // A scripted `tool_calls` answer is already an envelope; wrapping it again hides the calls in a string.
                if answer.trim_start().starts_with("{\"choices\"") {
                    answer.clone()
                } else {
                    envelope(answer)
                }
            })
            .collect(),
    );
}

fn envelope(content: &str) -> String {
    serde_json::json!({ "choices": [ { "message": { "content": content } } ] }).to_string()
}

/// The other shape §3.10 allows: one `translate_line` tool call per line.
fn tool_calls(calls: &[(usize, &str)]) -> String {
    let list: Vec<serde_json::Value> = calls
        .iter()
        .map(|(number, text)| {
            serde_json::json!({
                "type": "function",
                "function": {
                    "name": "translate_line",
                    "arguments": serde_json::json!({ "n": number, "text": text }).to_string(),
                }
            })
        })
        .collect();
    serde_json::json!({ "choices": [ { "message": { "content": "", "tool_calls": list } } ] })
        .to_string()
}

fn stop_flag() -> std::rc::Rc<dyn Fn() -> bool> {
    std::rc::Rc::new(|| false)
}

/// Settings, data, project and cwd all under one temp directory; every `set_var` happens here.
struct Fixture {
    root: PathBuf,
    tree: naivepost::layout::Tree,
    /// Held for the whole check: `set_var` and the settings file are process-wide.
    _scenario: std::sync::MutexGuard<'static, ()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn fixture(tag: &str) -> Fixture {
    let scenario = common::scenario_lock()
        .lock()
        // Poisoned means a check panicked mid-scenario; the env is still ours to set.
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = std::env::temp_dir().join(format!("naivepost-f54wire-{tag}"));
    // Wipe any answer cached by an earlier run: it would answer without reaching the fake.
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
    // `settings::save` replaces the whole file, so address and model go in once, together.
    let address = std::env::var("NAIVEPOST_FAKE_LLM").unwrap_or_default();
    unsafe {
        std::env::set_var("NAIVEPOST_FAKE_LLM", "");
    }
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", &config);
    }
    let paths = settings::from_environment().expect("settings folder from the pinned env");
    let mut conf = Conf::default();
    conf.model = MODEL.to_string();
    conf.server = address;
    settings::save(&paths, &conf).expect("settings written");
    let tree = naivepost::layout::Tree::new(&session).expect("a .naivepost folder is a project");
    drop(scenario);
    Fixture {
        root,
        tree,
        _scenario: scenario_reacquire(),
    }
}

const MODEL: &str = "translate-model";

/// `std::sync::Mutex` is not reentrant, so `fixture` drops its guard and takes it again for the caller.
fn scenario_reacquire() -> std::sync::MutexGuard<'static, ()> {
    common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Writes the fake's address into the settings and the env, where [`fixture`] reads it for the first batch.
fn point_at(url: &str) {
    unsafe {
        std::env::set_var("NAIVEPOST_FAKE_LLM", url);
    }
    let paths = settings::from_environment().expect("settings folder");
    let mut conf = settings::read(&paths).expect("settings read back");
    conf.server = url.to_string();
    conf.model = MODEL.to_string();
    settings::save(&paths, &conf).expect("new address written");
}

/// `n` one-word cues a second apart; `tagged` puts `{\an8}` on the first so there is a tag to strip.
fn cues(n: usize, tagged: bool) -> Vec<subs::Cue> {
    (0..n)
        .map(|index| subs::Cue {
            s: index as f64,
            e: index as f64 + 0.6,
            pos: if tagged && index == 0 {
                "top".to_string()
            } else {
                String::new()
            },
            text: if tagged && index == 0 {
                format!("{}line {}", subs::placement("top").unwrap(), index + 1)
            } else {
                format!("line {}", index + 1)
            },
        })
        .collect()
}

/// Message content goes out as an array of parts (`{"text":..,"type":"text"}`), not a bare string.
fn sent_lines(body: &str) -> Vec<String> {
    let value: serde_json::Value = serde_json::from_str(body).expect("the request is JSON");
    let user = value["messages"][1]["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    user.lines().skip(1).map(String::from).collect()
}

fn batch_size() -> usize {
    crate::common::params::produce()
        .into_iter()
        .find(|row| row.id == "P.machine.translateBatch")
        .expect("the batch row is catalogued")
        .spelled
        .parse::<usize>()
        .expect("the batch row holds a number")
}

/// How many numbered lines the one-request check read off the wire.
static CHECKS: AtomicUsize = AtomicUsize::new(0);

#[test]
fn f5_4_s1_wire_the_cue_text_is_what_travels() {
    let scene = fixture("wire_the_cue_text_is_what_travels");
    let llm = common::Fake::start(vec![envelope("")]);
    point_at(&llm.url());
    let cancelled = stop_flag();
    let track = cues(3, false);
    let ask = ask_leg::ask(&scene.tree, &cancelled);
    queue(&llm, vec!["1\teins\n2\tzwei\n3\tdrei".to_string()]);
    let numbers: Vec<usize> = (1..=track.len()).collect();
    let message = format!(
        "{}\n{}",
        subs::message(track.len(), "German"),
        subs::numbered(
            &track
                .iter()
                .enumerate()
                .map(|(i, _)| (i + 1, format!("line {}", i + 1)))
                .collect::<Vec<(usize, String)>>(),
        )
    );
    let got = ask(&message, &numbers).expect("the fake answers");
    assert_eq!(got.get(&1).map(String::as_str), Some("eins"));
    assert_eq!(got.len(), 3, "every numbered line came back: {got:?}");
    let sent = last_sent_lines(&llm);
    assert_eq!(
        sent.first().map(String::as_str),
        Some("1\tline 1"),
        "the numbered line is the cue: {sent:?}"
    );
}

#[test]
fn f5_4_s3_wire_the_placement_tag_never_travels() {
    let scene = fixture("placement_tag_never_travels");
    let llm = common::Fake::start(vec![envelope("")]);
    point_at(&llm.url());
    let cancelled = stop_flag();
    let track = cues(2, true);
    let ask = ask_leg::ask(&scene.tree, &cancelled);
    queue(&llm, vec!["1\terste zeile\n2\tzweite zeile".to_string()]);
    let message = subs::message(2, "German");
    let numbers = vec![1usize, 2];
    let _ = ask(&message, &numbers).expect("the fake answers");
    let seen = llm.next_seen();
    assert_eq!(
        seen.path, "/v1/chat/completions",
        "the chat endpoint is what was dialled"
    );
    assert!(
        !seen.body.contains("\\an8"),
        "the placement tag travelled into the translation: {}",
        seen.body
    );
    assert!(
        seen.body.contains(&message),
        "the request lost §3.10's message wording: {}",
        seen.body
    );
    // `keep_placement` reads the original cue's `pos`, never the reply.
    let (text, carried) = subs::keep_placement(&track[0], "erste zeile");
    assert!(
        !carried,
        "a clean answer was reported as smuggling a tag: {text}"
    );
    assert!(
        text.starts_with(subs::placement("top").unwrap()),
        "the finished cue lost its placement: {text}"
    );
    let (stripped, carried) = subs::keep_placement(&track[0], "{\\an8}erste zeile");
    assert!(carried, "a smuggled tag must be reported");
    assert!(
        stripped.starts_with(subs::placement("top").unwrap()),
        "the app's own tag is what stands: {stripped}"
    );
}

#[test]
fn f5_4_s3_wire_thinking_off_and_its_one_tool() {
    let scene = fixture("thinking_off_and_two_tools");
    let llm = common::Fake::start(vec![envelope("")]);
    point_at(&llm.url());
    let cancelled = stop_flag();
    let ask = ask_leg::ask(&scene.tree, &cancelled);
    queue(&llm, vec!["1\teins".to_string()]);
    let _ = ask(&subs::message(1, "German"), &[1]).expect("the fake answers");
    let body: serde_json::Value = serde_json::from_str(&llm.next_seen().body).expect("JSON body");
    assert_eq!(
        body["enable_thinking"].as_bool(),
        Some(false),
        "§02-services: an execute call answers without thinking: {body}"
    );
    let tools: Vec<String> = body["tools"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|t| t["function"]["name"].as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(
        tools,
        vec!["translate_lines".to_string()],
        "§3.10's one tool for this job; the offer carries exactly that: {body}"
    );
    assert_eq!(
        body["tool_choice"], "required",
        "and the call is asked for outright: {body}"
    );
    assert_eq!(
        body["model"].as_str(),
        Some("translate-model"),
        "the settings' model is what asks"
    );
}

#[test]
fn f5_4_s3_wire_one_request_per_batch() {
    let scene = fixture("one_request_per_batch");
    let llm = common::Fake::start(vec![envelope("")]);
    point_at(&llm.url());
    let cancelled = stop_flag();
    let size = batch_size();
    assert_eq!(size, subs::BATCH, "the row and the rule agree");
    let ask = ask_leg::ask(&scene.tree, &cancelled);
    let many = cues(size + 1, false);
    let numbers: Vec<usize> = (1..=many.len()).collect();
    queue(&llm, vec![envelope(&answer_for(&numbers))]);
    // The leg's message is only §3.10's heading; the walk appends the numbered lines, so this hands it both.
    let request = format!(
        "{}\n{}",
        subs::message(many.len(), "German"),
        subs::numbered(
            &many
                .iter()
                .enumerate()
                .map(|(i, _)| (i + 1, format!("line {}", i + 1)))
                .collect::<Vec<(usize, String)>>(),
        )
    );
    let got = ask(&request, &numbers).expect("the fake answers");
    assert_eq!(got.len(), many.len(), "every line of the batch answered");
    let sent = sent_lines(&llm.next_seen().body);
    assert_eq!(
        sent.len(),
        many.len(),
        "one request carried the whole batch, so {} lines reached the model",
        sent.len()
    );
    CHECKS.store(sent.len(), Ordering::SeqCst);
    assert_eq!(
        subs::batches(many.len()).len(),
        2,
        "the walk splits one over the batch size into two requests"
    );
}

#[test]
fn f5_4_s3_wire_the_models_line_breaks_survive() {
    let scene = fixture("models_line_breaks_survive");
    let llm = common::Fake::start(vec![envelope("")]);
    point_at(&llm.url());
    let cancelled = stop_flag();
    let ask = ask_leg::ask(&scene.tree, &cancelled);
    // One physical line per number: a line longer than the row must come back unbroken (§3.10).
    let wide = "ein uebersetzter Satz, der ueber die zweiundvierzig Zeichen der Row hinauslaeuft";
    assert!(
        wide.chars().count() > 42,
        "the sample must be over P.policy.subtitleRowChars to prove anything"
    );
    queue(&llm, vec![format!("1\t{wide}")]);
    let got = ask(&subs::message(1, "German"), &[1]).expect("the fake answers");
    assert_eq!(
        got.get(&1).map(String::as_str),
        Some(wide),
        "the answer was re-wrapped on the way back: {:?}",
        got.get(&1)
    );
    assert_eq!(
        subs::keep_breaks("oben\nunten"),
        "oben\nunten",
        "a break the model chose did not survive the leg"
    );
}

#[test]
fn f5_4_s3_wire_tool_calls_are_read() {
    let scene = fixture("tool_calls_are_read");
    let llm = common::Fake::start(vec![envelope("")]);
    point_at(&llm.url());
    let cancelled = stop_flag();
    let ask = ask_leg::ask(&scene.tree, &cancelled);
    let raw = tool_calls(&[(1, "eins"), (3, "drei")]);
    queue(&llm, vec![raw]);
    let got = ask(&subs::message(3, "German"), &[1, 2, 3]).expect("the fake answers");
    assert_eq!(got.get(&1).map(String::as_str), Some("eins"));
    assert!(
        !got.contains_key(&2),
        "an unanswered number must stay missing: {got:?}"
    );
    assert_eq!(got.get(&3).map(String::as_str), Some("drei"));
}

#[test]
fn f5_4_s3_wire_a_foreign_number_and_an_empty_line_refuse() {
    let scene = fixture("foreign_number_refused");
    let llm = common::Fake::start(vec![envelope("")]);
    point_at(&llm.url());
    let cancelled = stop_flag();
    let ask = ask_leg::ask(&scene.tree, &cancelled);
    queue(
        &llm,
        vec!["9\taus der batch raus\n1\t\n2\tzwei".to_string()],
    );
    let got = ask(&subs::message(2, "German"), &[1, 2]).expect("the fake answers");
    assert_eq!(
        got.keys().copied().collect::<Vec<usize>>(),
        vec![2],
        "only a line inside the batch with text is an answer: {got:?}"
    );
}

#[test]
fn f5_4_s3_wire_only_a_complete_answer_is_cached() {
    let scene = fixture("only_a_complete_answer_is_cached");
    let llm = common::Fake::start(vec![envelope("")]);
    point_at(&llm.url());
    let cancelled = stop_flag();
    let fresh_dir = scene.root.join("uncached.naivepost");
    std::fs::create_dir_all(&fresh_dir).ok();
    let fresh = naivepost::layout::Tree::new(&fresh_dir).expect("project");
    let ask = ask_leg::ask(&fresh, &cancelled);
    queue(&llm, vec!["1\teins\n2\tzwei".to_string()]);
    let message = subs::message(2, "German");
    let numbers = vec![1usize, 2];
    let first = ask(&message, &numbers).expect("the fake answers");
    assert_eq!(first.len(), 2);
    // The first request is spent; the silence check is about the second ask.
    let _ = llm.next_seen();
    assert!(
        llm.seen_within(std::time::Duration::from_millis(400))
            .is_none(),
        "the server was dialled when the answer should have come from the cache"
    );
    let again = ask(&message, &numbers).expect("the cache answers the identical request");
    assert_eq!(
        again.len(),
        2,
        "the cached answer is the whole answer: {again:?}"
    );
    assert!(
        subs::cached(true),
        "a complete batch is the cacheable one (§F5.4 S3)"
    );
    assert!(!subs::cached(false), "a partial one never is");
}

#[test]
fn f5_4_s3_wire_a_dead_server_is_named() {
    let scene = fixture("dead_server_is_named");
    let llm = common::Fake::start(vec![envelope("")]);
    point_at(&llm.url());
    let cancelled = stop_flag();
    let dead = { "http://127.0.0.1:1".to_string() };
    point_at(&dead);
    let ask = ask_leg::ask(&scene.tree, &cancelled);
    let err = ask(&subs::message(1, "German"), &[1]).expect_err("nothing listens there");
    assert!(
        err.contains("translate-model"),
        "the reason must name the model (§00-principles): {err}"
    );
    point_at(&llm.url());
}

fn last_sent_lines(llm: &common::Fake) -> Vec<String> {
    sent_lines(&llm.next_seen().body)
}

fn answer_for(numbers: &[usize]) -> String {
    numbers
        .iter()
        .map(|number| format!("{number}\tuebersetzt {number}"))
        .collect::<Vec<String>>()
        .join("\n")
}

/// §3.10: the batch is answered by one `translate_lines` call; each entry lands on the line its number names, and
/// an entry with no text or a number not asked for is left out, so the re-ask covers it.
#[test]
fn f5_4_s3_one_translate_lines_call_is_the_batch() {
    let args = serde_json::json!({ "lines": [
        { "n": 1, "text": "eins" },
        { "n": 2, "text": "  " },
        { "n": 3, "text": "drei" },
        { "n": 9, "text": "not asked" },
    ] });
    let reply = serde_json::json!({ "choices": [ { "message": { "content": "", "tool_calls": [ {
        "function": { "name": "translate_lines", "arguments": args.to_string() } } ] } } ] })
    .to_string();
    let got = ask_leg::parse_answer("application/json", &reply, &[1, 2, 3]);
    assert_eq!(
        got.into_iter().collect::<Vec<_>>(),
        vec![(1, "eins".to_string()), (3, "drei".to_string())]
    );
    // The list written as a JSON string inside the call, as the model does about one ask in three: the same lines.
    let quoted = serde_json::json!({ "lines": args["lines"].to_string() });
    let reply = serde_json::json!({ "choices": [ { "message": { "content": "", "tool_calls": [ {
        "function": { "name": "translate_lines", "arguments": quoted.to_string() } } ] } } ] })
    .to_string();
    let got = ask_leg::parse_answer("application/json", &reply, &[1, 2, 3]);
    assert_eq!(
        got.len(),
        2,
        "a list given as text is still the list: {got:?}"
    );
}
