//! §09 §4 (F6.3 S1): a streamed call's minute line counts what the stream carried, "N thinking, M reply", and
//! quotes its tail. First rewrite: the reader told the watch only that bytes arrived, never what they were, so
//! every heartbeat of every call read "nothing yet", minutes into a model's thinking.
//!
//! One scenario in its own binary: the heartbeat's length is read once per process from the environment.

use std::io::Write;
use std::time::Duration;

use naivepost::layout::Tree;
use naivepost::server_leg;
use naivepost::services::{self, Endpoint, Kind, Server};

/// A chat server that streams some thinking, goes quiet for longer than a heartbeat, then answers.
fn slow_thinker() -> String {
    crate::common::Fake::raw(|_, mut out| {
        let event = |delta: serde_json::Value, finish: Option<&str>| {
            format!(
                "data: {}\n\n",
                serde_json::json!({"choices": [{"delta": delta, "finish_reason": finish}]})
            )
        };
        let _ = out.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
        );
        let _ = out.write_all(
            event(
                serde_json::json!({"reasoning_content": "weighing the two takes of the intro"}),
                None,
            )
            .as_bytes(),
        );
        let _ = out.flush();
        std::thread::sleep(Duration::from_millis(2600));
        let _ =
            out.write_all(event(serde_json::json!({"content": "done"}), Some("stop")).as_bytes());
        let _ = out.write_all(b"data: [DONE]\n\n");
        let _ = out.flush();
    })
    .url()
}

#[test]
fn f6_3_s1_the_heartbeat_counts_what_the_stream_carried() {
    unsafe {
        std::env::set_var("NAIVEPOST_LLM_HEARTBEAT_SECONDS", "1");
    }
    let root = std::env::temp_dir().join(format!(
        "naivepost-heartbeat-{}.naivepost",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a project folder");
    let tree = Tree::new(&root).expect("a project folder");
    let endpoint = Endpoint {
        url: services::server_url(&slow_thinker()).expect("a loopback URL parses"),
        key: String::new(),
    };
    let base = server_leg::base_row(Server::Llm, "m", "chat", "", "settings", "");
    let body = br#"{"model":"m","stream":true,"messages":[{"role":"user","content":"cut"}]}"#;
    let (_, sent) = server_leg::call_dialed(
        &tree,
        &base,
        &server_leg::Dial {
            server: Server::Llm,
            endpoint: &endpoint,
            kind: Kind::Chat,
            job: None,
            body: Some(body),
            filename: None,
            cancelled: &|| false,
            liveness: Some(naivepost::llm_watch_leg::Liveness::streamed("cut")),
            waited_ms: 0,
            delta: None,
            budget: None,
            attempt: 1,
        },
    );
    sent.expect("the stream answered");
    let beats: Vec<String> = naivepost::ui::window_logs()
        .into_iter()
        .filter(|line| line.starts_with(">>> cut: "))
        .collect();
    assert!(
        !beats.is_empty(),
        "a heartbeat was said while the model thought"
    );
    assert!(
        beats.iter().all(|line| !line.contains("nothing yet")),
        "the thinking that arrived is counted: {beats:?}"
    );
    assert!(
        beats
            .iter()
            .any(|line| line.contains("thinking") && line.contains("two takes of the intro")),
        "and its tail quoted: {beats:?}"
    );
}
