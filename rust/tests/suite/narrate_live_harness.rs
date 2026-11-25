//! F4.2's live half over a socket: the harness the one-scenario-per-binary tests share.
//!
//! `tests/suite/narrate_call.rs` and `tests/suite/narrate_call_flow.rs` prove the message pair and the attempt
//! loop with answers handed in as text. This proves the wire: the pair `narrate_call::request`
//! assembled goes out over HTTP to the address the Settings hold, §3.8's six tools are offered on it,
//! a tool-call answer is dispatched to the SAME `narrate_pass` tools the program uses, and each round
//! leaves its timed row in `requests.tsv`. The seam is the settings address (`LLM_SERVER`), the same
//! one a person types into the Settings box — so no canned reply stands where the program would
//! telephone.
//!
//! `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and the working directory are process-wide, so each scenario
//! gets its own test BINARY (the sibling files) sharing this harness by `#[path]` include.
//!
//! Declared once in `suite/mod.rs` and `use`d by each test file; `just test` runs every file in a process of its own,
//! so the one-fixture guard holds one scenario per process.

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::common;
use common::seg;
pub use common::{serve, Seen};
use naivepost::cut::{Cut, Seg};

use naivepost::layout::Tree;
use naivepost::project::{Project, Source};
use naivepost::settings::{self, Conf, Paths};
use serde_json::json;

/// A fake LLM on a free loopback port, answering each ask with the next scripted reply.
pub struct FakeLlm {
    port: u16,
    received: mpsc::Receiver<Seen>,
}

impl FakeLlm {
    pub fn start(replies: Vec<String>) -> FakeLlm {
        FakeLlm::start_slow(replies, Duration::ZERO)
    }

    /// [`FakeLlm::start`] holding each answer back `delay`, so a ⏹ can land while the call is on the wire.
    pub fn start_slow(replies: Vec<String>, delay: Duration) -> FakeLlm {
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
                    // With one reply left it answers every ask with it, which is what a retry test
                    // wants to see; more than one and each ask spends the next.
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

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn next_seen(&self) -> Seen {
        self.received
            .recv_timeout(Duration::from_secs(25))
            .expect("the narration ask reached the fake server")
    }

    /// How many further requests arrive, waiting a moment for stragglers.
    pub fn drained(&self) -> usize {
        let mut got = 0usize;
        loop {
            match self.received.recv_timeout(Duration::from_millis(700)) {
                Ok(_) => got += 1,
                Err(_) => return got,
            }
        }
    }
}

// --- the two answer shapes a real server sends --------------------------------------------------

/// The prototype's own content answer: `{"entries":[{start,end,at,text,emotion}]}` (§F4.2's last
/// paragraph), as an INLINE JSON value inside the envelope's `content` string — the way a real server
/// sends it, since `content` is a string and the document is what the writer wrote inside it.
pub fn entries_answer(entries: &[(f64, f64, f64, &str, &str)]) -> String {
    let list: Vec<_> = entries
        .iter()
        .map(|(start, end, at, text, emotion)| {
            json!({ "start": start, "end": end, "at": at, "text": text, "emotion": emotion })
        })
        .collect();
    let document = json!({ "entries": list }).to_string();
    json!({ "choices": [ { "message": { "content": document } } ] }).to_string()
}

/// A round that answers with tool calls instead of content. `calls` is `(tool name, args JSON)`.
pub fn tool_calls_answer(calls: &[(&str, serde_json::Value)]) -> String {
    let list: Vec<_> = calls
        .iter()
        .map(|(name, args)| {
            json!({ "type": "function", "function": {
                "name": name,
                "arguments": args.to_string(),
            } })
        })
        .collect();
    json!({ "choices": [ { "message": { "content": "", "tool_calls": list } } ] }).to_string()
}

// --- the session this scenario runs in --------------------------------------------------------

/// The scenario's folder, its settings, and the session tree the call reads.
pub struct Fixture {
    pub root: PathBuf,
    pub tree: Tree,
    pub project: Project,
}

/// Build the whole scenario under one temp root and point every path the call could read at it:
/// settings (`XDG_CONFIG_HOME`), data (`XDG_DATA_HOME`), the working directory, and the project
/// folder itself. Nothing outside this root is read or written.
///
/// ONE scenario per test BINARY. `set_var` is process-wide, so two fixtures in one binary would each
/// read whichever env the other set last; the guard below turns that silent race into a loud failure.
pub fn fixture(tag: &str) -> Fixture {
    if FIXTURES.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0 {
        panic!("two fixtures in one test binary: the process-wide env races -- one scenario per binary");
    }
    // The pid rides the name, as in every other live harness here: `cargo test` runs binaries in parallel and a
    // tag alone is not unique across them -- two processes picking one folder wipe it out from under each other
    // and append their timed rows to one `requests.tsv`.
    let root = std::env::temp_dir().join(format!("naivepost-f42live-{tag}-{}", std::process::id()));
    // Wipe the whole scenario root, including anything an earlier run left under this tag: a stale
    // cut or transcript would answer the brief without the seeded one.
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
    // an address set before this call would be wiped and the call would dial the default instead of
    // the fake. Every scenario sets it with `point_at` AFTER building the fixture.
    let mut conf = Conf::default();
    conf.model = "narrate-model".to_string();
    settings::save(&paths, &conf).expect("settings written");

    let tree = Tree::new(&session).expect("a .naivepost folder is a project");
    // Two clips of ten seconds, and a transcript line over the first, so the brief has something to
    // show and a speech premise to decide on.
    let cut = Cut {
        segs: vec![seg(0.0, 10.0), seg(10.0, 20.0)],
        ..Default::default()
    };
    naivepost::cut::save(&cut, &tree).expect("cut.json written");
    write_transcript(&tree);

    let mut project = Project {
        context: "A lecture about Ethereum.".to_string(),
        ..Default::default()
    };
    project.sources = vec![Source {
        path: "project:sources/lecture.mkv".into(),
        footage: true,
        ..Default::default()
    }];
    Fixture {
        root,
        tree,
        project,
    }
}

/// The transcript the brief reads: two spoken lines over the first clip's seconds.
fn write_transcript(tree: &Tree) {
    let body = "1.0\t3.0\tlecture.mkv\tAnn\tThe chain moved to proof of stake.\n\
               5.0\t7.0\tlecture.mkv\tAnn\tThat cut the energy use by most.\n";
    tree.write_file(Path::new("prepare/transcript/session.tsv"), body.as_bytes())
        .expect("session.tsv written");
}

/// Rewrite the settings' LLM address. This is the seam: the next ask dials what is in the file now.
pub fn point_at(port_url: &str) -> String {
    let paths = settings_folder();
    let mut conf = settings::read(&paths).expect("settings read back");
    conf.server = port_url.to_string();
    settings::save(&paths, &conf).expect("new address written");
    port_url.to_string()
}

/// The settings folder as the environment answers it right now.
pub fn settings_folder() -> Paths {
    settings::from_environment().expect("settings folder")
}

/// How many fixtures this process has built. Each re-points the process-wide environment, so counting
/// keeps every scenario's folder separate — and guards the one-per-binary rule.
static FIXTURES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Read a file the scenario wrote; empty-string-free assertions read this (panics with the path).
pub fn read(path: &PathBuf) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|_| panic!("expected a file at {path:?}"))
}

/// The timed rows this scenario's `requests.tsv` holds, header off.
pub fn rows(fixture: &Fixture) -> Vec<String> {
    read(&fixture.tree.requests_tsv())
        .lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.to_string())
        .collect()
}

/// Build the request pair the leg would send for `segs`, the clips the round writes, the way the program's seam
/// (`narrate_ask`) does: the shipped prompts under this machine's edits, the brief numbering exactly those clips.
pub fn build_request(fixture: &Fixture, segs: &[Seg]) -> naivepost::narrate_call::Request {
    let voice = naivepost::narrate_data::read_voice(&fixture.tree);
    let paths = settings_folder();
    let read_prompt = |key: &str| {
        let shipped = naivepost::prompts::shipped_text(key).unwrap_or_default();
        settings::prompt_text(&paths, key, &shipped).unwrap_or(shipped)
    };
    naivepost::narrate_call::request_for_clips(
        &fixture.tree,
        &fixture.project,
        &voice,
        &read_prompt("narrate"),
        &read_prompt("system"),
        segs,
    )
}

/// Ask one round the way the program's own seam does: gather the session's material, build the pair,
/// hand it to `narrate_live::ask_round`. Tests call THIS rather than restating the gathering, so what
/// a test drives is what `narrate_ask::run` drives.
#[allow(clippy::too_many_arguments)]
pub fn ask_one(
    fixture: &Fixture,
    attempt: u32,
    thinking: bool,
    cancelled: &dyn Fn() -> bool,
) -> Result<naivepost::narrate_live::Round, String> {
    let (segs, transcript, narrator) = material(fixture);
    let request = build_request(fixture, &segs);
    naivepost::narrate_live::ask_round(
        &fixture.tree,
        &request,
        &segs,
        &transcript,
        &narrator,
        attempt,
        thinking,
        cancelled,
    )
}

/// The segments and transcript rows the leg reads, off the scenario's own session.
pub fn material(fixture: &Fixture) -> (Vec<Seg>, Vec<naivepost::textfmt::SessionLine>, String) {
    let cut = naivepost::cut::load(&fixture.tree).expect("cut read back");
    let rows = naivepost::textfmt::read_session(&fixture.tree.session_tsv())
        .expect("session.tsv read back");
    let narrator = naivepost::sources::narrator_of(&fixture.project, 1)
        .unwrap_or("")
        .to_string();
    (cut.segs, rows, narrator)
}
