//! F4.2's live half over a socket: the harness the narrate wire scenarios share. The seam is the Settings address,
//! so a round's tool calls reach the real `narrate_pass` tools and leave their rows in `requests.tsv`.

use std::path::{Path, PathBuf};

use crate::common;
use common::seg;
use naivepost::cut::{Cut, Seg};

use naivepost::layout::Tree;
use naivepost::project::{Project, Source};
use naivepost::settings::{self, Conf, Paths};
use serde_json::json;

pub use common::{point_llm_at as point_at, Fake as FakeLlm};

/// A content answer `{"entries":[{start,end,at,text,emotion}]}` (§F4.2), inline in the envelope's `content` string.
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

pub struct Fixture {
    pub root: PathBuf,
    pub tree: Tree,
    pub project: Project,
}

/// The whole scenario under one temp root (settings, data, cwd, project). One per process: `set_var` is global.
pub fn fixture(tag: &str) -> Fixture {
    if FIXTURES.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0 {
        panic!("two fixtures in one test binary: the process-wide env races -- one scenario per binary");
    }
    // The pid keeps the folder apart from other test binaries `cargo test` runs in parallel.
    let root = std::env::temp_dir().join(format!("naivepost-f42live-{tag}-{}", std::process::id()));
    // A stale cut or transcript from an earlier run would answer the brief without the seeded one.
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
    // No LLM address here: `settings::save` replaces the whole file, so each scenario calls `point_at` after this.
    let mut conf = Conf::default();
    conf.model = "narrate-model".to_string();
    settings::save(&paths, &conf).expect("settings written");

    let tree = Tree::new(&session).expect("a .naivepost folder is a project");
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

fn write_transcript(tree: &Tree) {
    let body = "1.0\t3.0\tlecture.mkv\tAnn\tThe chain moved to proof of stake.\n\
               5.0\t7.0\tlecture.mkv\tAnn\tThat cut the energy use by most.\n";
    tree.write_file(Path::new("prepare/transcript/session.tsv"), body.as_bytes())
        .expect("session.tsv written");
}

pub fn settings_folder() -> Paths {
    settings::from_environment().expect("settings folder")
}

/// Fixtures built in this process; guards the one-per-process rule.
static FIXTURES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn read(path: &PathBuf) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|_| panic!("expected a file at {path:?}"))
}

/// The timed rows of this scenario's `requests.tsv`, header off.
pub fn rows(fixture: &Fixture) -> Vec<String> {
    read(&fixture.tree.requests_tsv())
        .lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.to_string())
        .collect()
}

/// The request pair the leg would send for `segs`, built as `narrate_ask` builds it.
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

/// Ask one round as `narrate_ask::run` does: gather the material, build the pair, `narrate_live::ask_round`.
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

pub fn material(fixture: &Fixture) -> (Vec<Seg>, Vec<naivepost::textfmt::SessionLine>, String) {
    let cut = naivepost::cut::load(&fixture.tree).expect("cut read back");
    let rows = naivepost::textfmt::read_session(&fixture.tree.session_tsv())
        .expect("session.tsv read back");
    let narrator = naivepost::sources::narrator_of(&fixture.project, 1)
        .unwrap_or("")
        .to_string();
    (cut.segs, rows, narrator)
}
