//! F0.7 S2's live half over a socket: the harness the one-scenario-per-binary tests share.
//!
//! `tests/suite/policy_derive.rs` proves the rules with proposals handed in as text, and
//! `tests/suite/f0_7_derive_doors.rs` proves the ▶ door with an injected sender. This proves the
//! middle that neither covers: the derivation dials the address the settings hold, the policy prompt
//! and both tools ride out over HTTP, and a `set_policy` call read back off the socket is what lands on
//! the policy. The seam is `LLM_SERVER`, the same one a person types into the Settings box, so no canned
//! reply stands where the program would telephone.
//!
//! One scenario per test binary, because `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and the working directory
//! are process-wide: a second fixture in the same process would read the first one's settings file.
//! The shape is `tests/suite/join_live_harness.rs`'s; the fixture is copied rather than imported
//! because that harness seeds join words and runs the joins pass, neither of which belongs here.
//!
//! Declared once in `suite/mod.rs` and `use`d by each test file; `just test` runs every file in a process of its own,
//! so the one-fixture guard holds one scenario per process.

use std::path::{Path, PathBuf};

use crate::common;
use naivepost::layout::Tree;
use naivepost::policy::{self};
use naivepost::project::Policy;
use naivepost::settings::{self, Conf};
use serde_json::json;

pub use common::{point_llm_at as point_at, Fake as FakeLlm};

// ---- the replies a policy call can be answered with --------------------------------------

/// A chat envelope whose message carries tool calls — the shape §F0.7 S2's answer takes. Each entry
/// is `(name, args JSON)`, and the arguments are serialised by serde rather than hand-escaped.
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

/// One `set_policy(field, value, because)` call, as the model spells its arguments.
pub fn set_policy(field: &str, value: &str, because: &str) -> String {
    tool_calls(&[(
        "set_policy",
        json!({ "field": field, "value": value, "because": because }),
    )])
}

/// A plain content answer with no tool calls at all: the whole answer S2's prompt allows ("a default is
/// a whole answer"), used to prove the leg reads silence as silence rather than as a failure.
pub fn chat(content: &str) -> String {
    json!({ "choices": [{ "message": { "content": content } }] }).to_string()
}

// ---- the session folder ---------------------------------------------------------------

/// The session folder one scenario runs in: settings, data, working copy, cwd all pointed at it.
pub struct Fixture {
    pub tree: Tree,
    pub context: String,
    /// Where the working copy lives -- the folder `policy_call` files its cache and its `requests.tsv`
    /// row under, and the one a check reads back.
    pub session: PathBuf,
}

/// Build the session under one temp root and point every path the leg could read at it. The LLM address
/// is deliberately NOT written here — `point_at` sets it afterwards, because `settings::save` replaces
/// the whole file and would wipe an address set before it.
pub fn fixture(tag: &str) -> Fixture {
    let depth = FIXTURES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    // The pid rides the name: `cargo test` runs binaries in parallel, two of them may ask for the same tag, and
    // `depth` restarts at 0 in every process -- without it they share one folder and one `requests.tsv`. Same rule
    // as `join_live_harness::fixture`.
    let root = std::env::temp_dir().join(format!(
        "naivepost-f07live-{tag}-{}-{depth}",
        std::process::id()
    ));
    // Wipe everything, INCLUDING any answer cached under an earlier run of this tag: a cached reply
    // would answer the ask without ever reaching the fake server, and the test would then assert about
    // a request that never went out.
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

/// One derivation's outcome: what the rounds did, and the policy they wrote.
#[derive(Debug, Clone)]
pub struct Run {
    pub derived: policy::Derived,
    pub policy: Policy,
}

/// Run one derivation the way the window does: the live leg as the answer, `policy::derive` owning the
/// rounds and the refusal loop. Nothing here injects a reply -- the leg dials the address the settings
/// hold, which is the whole point of these files.
pub fn derive_lively(fixture: &Fixture, context: &str) -> Run {
    // Hand the leg the same starting policy the window would: this session's, read off disk if the
    // scenario saved one, else the defaults the form would show.
    let mut policy = naivepost::project::load(&fixture.session)
        .map(|project| project.policy.clone())
        .unwrap_or_default();
    naivepost::policy_call::set_live_policy(&policy);
    let derived = policy::derive(&mut policy, context, &mut |req, refusals| {
        naivepost::policy_call::answer(req, refusals)
    });
    Run { derived, policy }
}

/// Serialise a policy and hand back the JSON for one field, so assertions read the STORED shape (the
/// same trick `tests/suite/policy_derive.rs` uses: a reason dropped on the way to disk fails there too).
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

/// Pin the derivation's patience so a down-server scenario sits through §3's short retry in
/// milliseconds instead of seconds. `llm_retry_leg`'s own seam, read from the environment per wait.
pub fn scale_the_patience() {
    std::env::set_var("NAIVEPOST_RETRY_SCALE", "1000");
}
