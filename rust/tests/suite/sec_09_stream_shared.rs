//! §09-llm-and-tools#1-request-contract S4, shared: a loopback chat server answering in `text/event-stream`
//! framing, and the scenario root (process-wide XDG dirs and cwd, so one scenario per binary).

use std::path::PathBuf;

use crate::common::{Fake, Reply};
use naivepost::settings::{self, Conf};

/// The model name the fake's settings carry, so a check can see the settings' model came back on the wire.
pub const MODEL: &str = "stream-model";

/// The decoration answer as `add_effect` calls whose arguments arrive in `delta.tool_calls` fragments split
/// mid-JSON; every content chunk comes before `finish_reason`, which ends the reply (§1).
pub fn effects_chunks() -> Vec<String> {
    let calls = serde_json::json!([
        {"index": 0, "id": "call_0", "function": {"name": "add_effect",
            "arguments": "{\"clip\":1,\"kind\":\"zoom\",\"start\":1.0,\"end\":3.0}"}},
        {"index": 1, "id": "call_1", "function": {"name": "add_effect",
            "arguments": "{\"clip\":2,\"kind\":\"volume\",\"start\":4.0,\"end\":6.0,\"gain\":0.5}"}},
        {"index": 2, "id": "call_2", "function": {"name": "finish", "arguments": "{}"}},
    ])
    .to_string();
    let bytes = calls.as_bytes();
    let third = bytes.len() / 3 + 1;
    let piece = |from: usize, to: usize| {
        String::from_utf8_lossy(&bytes[from.min(bytes.len())..to.min(bytes.len())]).to_string()
    };
    // The reader joins arguments by index and only a call's last fragment carries the name, so the pieces go
    // one call at a time rather than cutting the array at a byte offset.
    let arg0 = "{\"clip\":1,\"kind\":\"zoom\",\"start\":1.0,\"end\":3.0}".to_string();
    let arg1 =
        "{\"clip\":2,\"kind\":\"volume\",\"start\":4.0,\"end\":6.0,\"gain\":0.5}".to_string();
    let n0 = arg0.len() / 2;
    let n1 = arg1.len() / 2;
    let frag = |index: u32, id: &str, name: Option<&str>, arguments: &str| {
        let call = match name {
            Some(name) => serde_json::json!({"index": index, "id": id, "function":
                {"name": name, "arguments": arguments}}),
            None => serde_json::json!({"index": index, "function": {"arguments": arguments}}),
        };
        serde_json::json!({"choices": [{"delta": {"tool_calls": [call]}}]})
    };
    let prose = |words: &str| serde_json::json!({"choices": [{"delta": {"content": words}}]});
    vec![
        // A keep-alive the reader must skip, and a thinking chunk it must keep APART from the answer.
        ": keep-alive".to_string(),
        format!(
            "data: {}",
            serde_json::json!({"choices": [{"delta": {"reasoning_content": "two decorations"}}]})
        ),
        // Two prose chunks the reader must NOT read as the answer this time: prose beside calls is talk.
        format!("data: {}", prose(&piece(0, third))),
        format!("data: {}", prose(&piece(third, 2 * third))),
        format!(
            "data: {}",
            frag(0, "call_0", Some("add_effect"), &arg0[..n0])
        ),
        format!("data: {}", frag(0, "", None, &arg0[n0..])),
        format!(
            "data: {}",
            frag(1, "call_1", Some("add_effect"), &arg1[..n1])
        ),
        format!("data: {}", frag(1, "", None, &arg1[n1..])),
        format!("data: {}", frag(2, "call_2", Some("finish"), "{}")),
        format!(
            "data: {}",
            serde_json::json!({"choices": [{"finish_reason": "tool_calls", "delta": {}}]})
        ),
        "data: [DONE]".to_string(),
    ]
}

/// A stream that closes before `[DONE]`: only the first piece of the document arrived, then EOF.
pub fn truncated_chunks() -> Vec<String> {
    let fx = serde_json::json!({"fx": [
        {"clip": 1, "kind": "zoom", "start": 1.0, "end": 3.0},
        {"clip": 2, "kind": "volume", "start": 4.0, "end": 6.0, "gain": 0.5},
    ]})
    .to_string();
    let head = &fx[..fx.len() / 2];
    vec![format!(
        "data: {}",
        serde_json::json!({"choices": [{"delta": {"content": head}}]})
    )]
}

/// A fake LLM streaming `chunks` with no `Content-Length`: the body ends when the connection does.
pub fn stream_llm(chunks: Vec<String>) -> Fake {
    Fake::start(vec![Reply::events(&chunks)])
}

/// Settings, data folder, project and cwd under one temp dir; built once per binary.
pub fn fixture(tag: &str) -> (PathBuf, naivepost::layout::Tree) {
    let root = std::env::temp_dir().join(format!("naivepost-p9s1-{tag}"));
    let _ = std::fs::remove_dir_all(&root);
    let config = root.join("config");
    let data = root.join("data");
    let session = root.join("session.naivepost");
    std::fs::create_dir_all(&session).expect("session folder");
    std::env::set_current_dir(&root).expect("cwd pinned");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", &config);
        std::env::set_var("XDG_DATA_HOME", &data);
    }
    let paths = settings::from_environment().expect("settings folder");
    let mut conf = Conf::default();
    conf.model = MODEL.to_string();
    settings::save(&paths, &conf).expect("settings written");
    let tree = naivepost::layout::Tree::new(&session).expect("a .naivepost folder is a project");
    (root, tree)
}

/// The leg re-reads settings per ask, so writing the address here makes the next call dial the fake.
pub fn point_at(url: &str) {
    let paths = settings::from_environment().expect("settings folder");
    let mut conf = settings::read(&paths).expect("settings read back");
    conf.server = url.to_string();
    conf.model = MODEL.to_string();
    settings::save(&paths, &conf).expect("address written");
}

pub fn conf() -> Conf {
    settings::read(&settings::from_environment().expect("settings")).expect("conf")
}

pub fn never_stops() -> impl Fn() -> bool {
    || false
}

/// Two clips, long enough for §10's floor.
pub fn clips() -> Vec<(u32, f64, f64)> {
    vec![(1, 0.0, 20.0), (2, 20.0, 40.0)]
}

/// The decorated clip list needs a frame interval set before a span survives the parser.
pub fn decorated_clips() -> naivepost::tools::clips::Clips {
    naivepost::tools::clips::Clips::new(&clips())
}
