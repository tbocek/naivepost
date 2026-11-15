#![allow(dead_code)]

//! F3.9's live half over a socket: the harness the one-scenario-per-binary tests share.
//!
//! `tests/suite/cut_captions_proposed.rs` proves the rules with answers handed in as text. This proves the
//! wire: the spec's own clip message goes out over HTTP to the address the settings hold, the CAPTIONS
//! reply comes back through a chat envelope, and the calls it made are what `cut_captions::place` then
//! judges. The seam is the settings address (`LLM_SERVER`), the same one a person types into the
//! Settings box — so no canned reply stands where the program would telephone.
//!
//! `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and the working directory are process-wide, so each scenario
//! gets its own test BINARY (the sibling files) sharing this one harness by `#[path]` include.
//!
//! Included by `#[path]` into each test file that uses it (hence `#[allow(clippy::duplicate_mod)]` there): every
//! copy keeps its own statics, so the one-fixture-per-scenario guard counts per file, also under one `cargo test`.

use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::common;
pub use common::{serve, Seen};
use naivepost::layout::Tree;
use naivepost::settings::{self, Conf};
use serde_json::json;

/// A fake LLM on a free loopback port, answering each ask with the next scripted reply.
pub struct FakeLlm {
    port: u16,
    received: mpsc::Receiver<Seen>,
}

impl FakeLlm {
    pub fn start(replies: Vec<String>) -> FakeLlm {
        FakeLlm::start_slow(replies, std::time::Duration::ZERO)
    }

    /// [`FakeLlm::start`], each answer held back `delay` first: a model that takes its time, for the tests that
    /// prove a press returns before the answer does (§03-shell §1).
    pub fn start_slow(replies: Vec<String>, delay: std::time::Duration) -> FakeLlm {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind a loopback port");
        let port = listener.local_addr().expect("a local address").port();
        let (sender, received) = mpsc::channel();
        let script = Arc::new(Mutex::new(replies));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let sender = sender.clone();
                let script = script.clone();
                std::thread::spawn(move || {
                    // With one reply left it answers every ask, which is what a retry test wants to
                    // see; more than one and each ask spends the next.
                    let reply = script
                        .lock()
                        .map(|mut list| {
                            if list.len() > 1 {
                                list.remove(0)
                            } else {
                                list.first().cloned().unwrap_or_default()
                            }
                        })
                        .unwrap_or_default();
                    std::thread::sleep(delay);
                    if let Some(mut seen) = serve(stream, &reply) {
                        seen.reply = reply;
                        let _ = sender.send(seen);
                    }
                });
            }
        });
        FakeLlm { port, received }
    }

    /// A port nothing listens on: the down-server case.
    pub fn dead_port() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind to hand out a port");
        listener.local_addr().expect("a local address").port()
    }

    /// Anything the fake received within a short grace period, `None` when nothing arrived. The negative form a
    /// refused press needs: a pass is synchronous, so by the time its press returned a request WOULD already be
    /// queued; the brief wait only covers a late byte on the socket.
    pub fn seen_within(&self, for_: Duration) -> Option<Seen> {
        self.received.recv_timeout(for_).ok()
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn next_seen(&self) -> Seen {
        self.received
            .recv_timeout(Duration::from_secs(15))
            .expect("the captions ask reached the fake server")
    }

    /// Every request that has arrived, waiting briefly for the first so a caller can read the whole
    /// conversation after a synchronous flow finished. `next_seen` is the one-request form; this is what
    /// a multi-round ask needs, because counting requests is how a test proves a second round happened.
    pub fn drain(&self) -> Vec<Seen> {
        let mut seen = vec![self.next_seen()];
        loop {
            match self.received.recv_timeout(Duration::from_millis(250)) {
                Ok(more) => seen.push(more),
                Err(_) => return seen,
            }
        }
    }
}

/// The CAPTIONS document §F3.9's prompt specifies, wrapped in the chat envelope a real server answers
/// with, so the pass reads it through `llm_request::parse_reply` exactly as it would live.
///
/// `clips` is one entry per clip the model answered about: its number and its `(start, end, text)`
/// captions in the order it asked for them.
/// One clip the model answered about: its number and its `(start, end, text)` captions.
pub type ClipCaptions<'a> = (u32, &'a [(f64, f64, &'a str)]);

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

/// Wrap arbitrary content in the chat envelope. Anything that is not a CAPTIONS document goes through
/// here when a scenario wants to see the pass refuse it.
pub fn envelope_of(content: &str) -> String {
    json!({ "choices": [ { "message": { "content": content } } ] }).to_string()
}

/// A tool-call answer: what a model that took the §3.7 offer actually replies with, in the envelope shape
/// `f3_10_s1` spells by hand. `(name, args)` pairs are turned into `function` calls, the arguments as a JSON
/// STRING the way a real server sends them.
pub fn calls_json(calls: &[(&str, serde_json::Value)]) -> String {
    call_round(calls)
}

/// The same, named for what it builds: the envelope one round answered with.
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

/// `add_caption` calls for `(clip, start, end, text)` tuples — the caption answer as a tool conversation,
/// closed by `finish` the way §F3.9's flowchart has the model close it (`tools: add_caption · finish`). A reply
/// that asks for captions AND says it is done is one round, not two.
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

/// The same four-tuple spelling, named so a caller of another pass reads its own argument list rather than a
/// bare tuple. (Also keeps clippy's `type_complexity` off a second copy of the signature.)
pub type CaptionArgs = (u32, f64, f64, &'static str);

/// `set_clip_speed` calls for `(clip, rate)` pairs, closed by `finish` -- §F3.10's `tools: set_clip_speed ·
/// finish` as one round. A model that asks for rates and says it is done has answered; the pass must not dial
/// again for it.
#[allow(clippy::type_complexity)] // `(clip, rate)` is the call's own two args, spelled out to read
pub fn set_speeds_json(speeds: &[(u32, f64)]) -> String {
    let mut calls: Vec<(&str, serde_json::Value)> = speeds
        .iter()
        .map(|(clip, rate)| ("set_clip_speed", json!({ "clip": clip, "rate": rate })))
        .collect();
    calls.push(("finish", json!({})));
    calls_json(&calls)
}

/// `add_effect` calls for `(clip, kind, start, end)` entries with an optional gain, closed by `finish` —
/// §F3.11's `tools: add_effect zoom · stop · volume · finish` as one round.
pub fn add_effects_json(effects: &[serde_json::Value]) -> String {
    let mut calls: Vec<(&str, serde_json::Value)> = effects
        .iter()
        .map(|entry| ("add_effect", entry.clone()))
        .collect();
    calls.push(("finish", json!({})));
    calls_json(&calls)
}

/// A tool answer that asked for nothing: `finish` and no caption. §F3.9's `{clips:[]}` in tool shape — a whole
/// answer, not a failure.
pub fn finish_json() -> String {
    calls_json(&[("finish", json!({}))])
}

/// The session folder this scenario runs in, with its settings folder and project beside it.
pub struct Fixture {
    pub root: PathBuf,
    pub tree: Tree,
}

/// Build the whole scenario under one temp root and point every path the ask could read at it:
/// settings (`XDG_CONFIG_HOME`), data (`XDG_DATA_HOME`), the working directory, and the project
/// folder itself. Nothing outside this root is read or written.
///
/// One scenario per test BINARY. `set_var` is unsafe and process-wide, so two fixtures in one binary
/// would each read whichever env the other set last; that is why the F3.9 live scenarios are separate
/// test targets rather than two `#[test]`s sharing a file.
pub fn fixture(tag: &str) -> Fixture {
    if FIXTURES.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0 {
        panic!("two fixtures in one test binary: the process-wide env races -- one scenario per binary");
    }
    // The pid rides the name: `cargo test` runs binaries in parallel, two may ask for the same tag, and a
    // per-process counter restarts at 0 in each -- without it they share one folder and one `requests.tsv`.
    // Same rule as `join_live_harness::fixture`.
    let root = std::env::temp_dir().join(format!("naivepost-f39live-{tag}-{}", std::process::id()));
    // Wipe the whole scenario root, including any answer cached under an earlier run of this tag: a
    // cached reply would answer the ask without ever reaching the fake server, and the test would then
    // assert about a request that never went out.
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
    // The LLM address is deliberately NOT written here: `settings::save` replaces the whole file, so
    // an address set before this call would be wiped and the ask would dial the default instead of
    // the fake. Every scenario sets it with `point_at` AFTER building the fixture.
    let mut conf = Conf::default();
    conf.model = "captions-model".to_string();
    settings::save(&paths, &conf).expect("settings written");
    let tree = Tree::new(&session).expect("a .naivepost folder is a project");
    Fixture { root, tree }
}

/// Rewrite the settings' LLM address. This is the seam: the next ask dials what is in the file now.
pub fn point_at(port_url: &str) -> String {
    let paths = settings::from_environment().expect("settings folder");
    let mut conf = settings::read(&paths).expect("settings read back");
    conf.server = port_url.to_string();
    settings::save(&paths, &conf).expect("new address written");
    port_url.to_string()
}

/// How many fixtures this process has built. Each re-points the process-wide environment, so counting
/// keeps every scenario's folder separate.
static FIXTURES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Read a file the scenario wrote, empty when it never appeared (so the assertion names the path).
pub fn read(path: &PathBuf) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|_| panic!("expected a file at {path:?}"))
}

/// A word inside a clip: the clip's number, its offset and its text.
pub type CaptionWord = (u32, f64, String);

/// Two kept clips of 14.2 s and 9.0 s, with three words inside the first at +0.4, +2.0 and +5.0.
/// Returns the clip list, the word list and the offsets in the shapes `captions_ask::ask` takes.
pub fn two_clips_with_words() -> (Vec<(u32, f64)>, Vec<CaptionWord>) {
    let clips = vec![(1u32, 14.2f64), (2u32, 9.0f64)];
    let words = vec![
        (1u32, 0.4f64, "the network".to_string()),
        (1u32, 2.0f64, "is live".to_string()),
        (2u32, 0.5f64, "today".to_string()),
    ];
    (clips, words)
}
