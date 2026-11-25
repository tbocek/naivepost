//! F0.7 S2's live half over a socket: the derivation dials the Settings address, the prompt and tools go out
//! over HTTP, and a `set_policy` read back off the socket lands. One scenario per process (env and cwd are global).

use std::path::{Path, PathBuf};

use crate::common;
use naivepost::layout::Tree;
use naivepost::policy::{self};
use naivepost::project::Policy;
use naivepost::settings::{self, Conf};
use serde_json::json;

pub use common::{point_llm_at as point_at, Fake as FakeLlm};

/// Each entry is `(name, args JSON)`; the arguments are serialised by serde, not hand-escaped.
pub fn tool_calls(calls: &[(&str, serde_json::Value)]) -> String {
    json!({
        "choices": [{
            "message": {
                "content": "",
                "tool_calls": calls
                    .iter()
                    .enumerate()
                    .map(|(index, (name, args))| json!({
                        "id": format!("call_{index}"),
                        "type": "function",
                        "function": { "name": name, "arguments": args.to_string() }
                    }))
                    .collect::<Vec<_>>()
            }
        }]
    })
    .to_string()
}

pub fn set_policy(field: &str, value: &str, because: &str) -> String {
    tool_calls(&[(
        "set_policy",
        json!({ "field": field, "value": value, "because": because }),
    )])
}

/// No tool calls at all: proves the leg reads silence as silence, not as a failure.
pub fn chat(content: &str) -> String {
    json!({ "choices": [{ "message": { "content": content } }] }).to_string()
}

/// One scenario's session: settings, data, working copy and cwd all pointed at it.
pub struct Fixture {
    pub tree: Tree,
    pub context: String,
    /// Where `policy_call` files its cache and its `requests.tsv` row.
    pub session: PathBuf,
}

/// The LLM address is set afterwards by `point_at`, because `settings::save` replaces the whole file.
pub fn fixture(tag: &str) -> Fixture {
    let depth = FIXTURES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    // The pid rides the name: binaries run in parallel and `depth` restarts at 0 in each process.
    let root = std::env::temp_dir().join(format!(
        "naivepost-f07live-{tag}-{}-{depth}",
        std::process::id()
    ));
    // Wipe any answer cached by an earlier run: it would answer without reaching the fake server.
    let _ = std::fs::remove_dir_all(&root);
    let config = root.join("config");
    let data = root.join("data");
    let session = root.join("session.naivepost");
    std::fs::create_dir_all(&session).expect("session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario root");
    std::env::set_var("XDG_CONFIG_HOME", &config);
    std::env::set_var("XDG_DATA_HOME", &data);
    let paths = settings::from_environment().expect("settings folder from the pinned env");
    let mut conf = Conf::default();
    conf.model = "policy-model".to_string();
    settings::save(&paths, &conf).expect("settings written");
    let tree = Tree::new(&session).expect("a .naivepost folder is a project");
    Fixture {
        tree,
        session,
        context: "A lecture read from a script; the speaker restarts after a stumble.".to_string(),
    }
}

static FIXTURES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[derive(Debug, Clone)]
pub struct Run {
    pub derived: policy::Derived,
    pub policy: Policy,
}

/// The live leg as the answer and `policy::derive` owning the rounds; nothing injects a reply.
pub fn derive_lively(fixture: &Fixture, context: &str) -> Run {
    // This session's policy off disk if the scenario saved one, else the defaults.
    let mut policy = naivepost::project::load(&fixture.session)
        .map(|project| project.policy.clone())
        .unwrap_or_default();
    naivepost::policy_call::set_live_policy(&policy);
    let derived = policy::derive(&mut policy, context, &mut |req, refusals| {
        naivepost::policy_call::answer(req, refusals)
    });
    Run { derived, policy }
}

/// One field's JSON as stored, so a reason dropped on the way to disk fails.
pub fn stored(policy: &Policy, field: &str) -> serde_json::Value {
    let all = serde_json::to_value(policy).expect("a Policy serialises");
    all.get("policy")
        .cloned()
        .unwrap_or(all)
        .get(field)
        .cloned()
        .unwrap_or(serde_json::Value::Null)
}

/// A body clipped so a failure message stays readable.
pub fn clip(body: &str) -> String {
    let keep: String = body.chars().take(900).collect();
    if body.chars().count() > 900 {
        format!("{keep}…")
    } else {
        keep
    }
}

pub fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// Shrinks `llm_retry_leg`'s waits to milliseconds, so a down-server scenario sits through §3's retry fast.
pub fn scale_the_patience() {
    std::env::set_var("NAIVEPOST_RETRY_SCALE", "1000");
}
