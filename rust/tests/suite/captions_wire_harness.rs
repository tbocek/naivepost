//! F3.9's live half over a socket, shared by the one-scenario-per-binary tests: the clip message goes over HTTP to
//! the settings' address and the reply comes back through a chat envelope.

use std::path::PathBuf;

use crate::common;
pub use common::Seen;
use naivepost::layout::Tree;
use naivepost::settings::{self, Conf};
use serde_json::json;

pub use common::{point_llm_at as point_at, Fake as FakeLlm};

/// One clip the model answered about: its number and its `(start, end, text)` captions.
pub type ClipCaptions<'a> = (u32, &'a [(f64, f64, &'a str)]);

/// The CAPTIONS document §F3.9's prompt specifies, in the chat envelope a real server answers with.
pub fn caption_json(clips: &[ClipCaptions]) -> String {
    let entries: Vec<_> = clips
        .iter()
        .map(|(number, captions)| {
            json!({
                "i": number,
                "fx": captions.iter().map(|(start, end, text)| json!({
                    "start": start,
                    "end": end,
                    "text": text,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    envelope_of(&json!({ "clips": entries }).to_string())
}

/// Wraps any content in the chat envelope, for a scenario that wants the pass to refuse it.
pub fn envelope_of(content: &str) -> String {
    json!({ "choices": [ { "message": { "content": content } } ] }).to_string()
}

/// A tool-call answer: `(name, args)` pairs as `function` calls, the arguments as a JSON string.
pub fn calls_json(calls: &[(&str, serde_json::Value)]) -> String {
    call_round(calls)
}

pub fn call_round(calls: &[(&str, serde_json::Value)]) -> String {
    json!({ "choices": [{ "message": { "content": null, "tool_calls": calls
        .iter()
        .enumerate()
        .map(|(at, (name, args))| json!({
            "id": format!("call_{at}"),
            "type": "function",
            "function": { "name": name, "arguments": args.to_string() }
        }))
        .collect::<Vec<_>>() } }] })
    .to_string()
}

/// `add_caption` calls for `(clip, start, end, text)`, closed by `finish` in the same round (§F3.9's flowchart).
#[allow(clippy::type_complexity)] // `(clip, start, end, text)` is the call's own four args, spelled out to read
pub fn add_captions_json(captions: &[(u32, f64, f64, &str)]) -> String {
    let mut calls: Vec<(&str, serde_json::Value)> = captions
        .iter()
        .map(|(clip, start, end, text)| {
            (
                "add_caption",
                json!({ "clip": clip, "start": start, "end": end, "text": text }),
            )
        })
        .collect();
    calls.push(("finish", json!({})));
    calls_json(&calls)
}

/// `set_clip_speed` calls for `(clip, rate)`, closed by `finish` in the same round (§F3.10).
#[allow(clippy::type_complexity)] // `(clip, rate)` is the call's own two args, spelled out to read
pub fn set_speeds_json(speeds: &[(u32, f64)]) -> String {
    let mut calls: Vec<(&str, serde_json::Value)> = speeds
        .iter()
        .map(|(clip, rate)| ("set_clip_speed", json!({ "clip": clip, "rate": rate })))
        .collect();
    calls.push(("finish", json!({})));
    calls_json(&calls)
}

/// `add_effect` calls with an optional gain, closed by `finish` (§F3.11).
pub fn add_effects_json(effects: &[serde_json::Value]) -> String {
    let mut calls: Vec<(&str, serde_json::Value)> = effects
        .iter()
        .map(|entry| ("add_effect", entry.clone()))
        .collect();
    calls.push(("finish", json!({})));
    calls_json(&calls)
}

/// `finish` and no caption: §F3.9's `{clips:[]}` in tool shape, a whole answer, not a failure.
pub fn finish_json() -> String {
    calls_json(&[("finish", json!({}))])
}

/// The session folder this scenario runs in, with its settings folder and project beside it.
pub struct Fixture {
    pub root: PathBuf,
    pub tree: Tree,
}

/// Builds the scenario under one temp root and points settings, data, the working directory and the project at it.
/// One per test binary: `set_var` is process-wide.
pub fn fixture(tag: &str) -> Fixture {
    if FIXTURES.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0 {
        panic!("two fixtures in one test binary: the process-wide env races -- one scenario per binary");
    }
    // The pid rides the name: binaries run in parallel, and a per-process counter restarts at 0 in each.
    let root = std::env::temp_dir().join(format!("naivepost-f39live-{tag}-{}", std::process::id()));
    // Wipe the root, cached answers included: a cached reply would never reach the fake server.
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
    // No LLM address here: `settings::save` replaces the whole file, so `point_at` sets it afterwards.
    let mut conf = Conf::default();
    conf.model = "captions-model".to_string();
    settings::save(&paths, &conf).expect("settings written");
    let tree = Tree::new(&session).expect("a .naivepost folder is a project");
    Fixture { root, tree }
}

/// Fixtures built in this process, so each scenario's folder is separate.
static FIXTURES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Read a file the scenario wrote, empty when it never appeared (so the assertion names the path).
pub fn read(path: &PathBuf) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|_| panic!("expected a file at {path:?}"))
}

/// A word inside a clip: the clip's number, its offset and its text.
pub type CaptionWord = (u32, f64, String);

/// Two kept clips of 14.2 s and 9.0 s, three words in the first at +0.4, +2.0 and +5.0.
pub fn two_clips_with_words() -> (Vec<(u32, f64)>, Vec<CaptionWord>) {
    let clips = vec![(1u32, 14.2f64), (2u32, 9.0f64)];
    let words = vec![
        (1u32, 0.4f64, "the network".to_string()),
        (1u32, 2.0f64, "is live".to_string()),
        (2u32, 0.5f64, "today".to_string()),
    ];
    (clips, words)
}
