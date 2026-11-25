//! F1.10 S3's live half over a socket: the harness the one-scenario-per-binary tests share.
//!
//! `tests/suite/joins_flow.rs` proves the rules with answers handed in as text. This proves the wire: the
//! spec's own message goes out over HTTP to the address the settings hold, the reply is read as a
//! chat response, and the words it left out end up out of `final.txt` and in `retakes.tsv`. The
//! seam is the settings address (`LLM_SERVER`), the same one a person types into the Settings box,
//! so no canned reply stands where the program would telephone — the answer travelled through a
//! socket and was parsed by the client.
//!
//! The whole session lives under one temp root: `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and the working
//! directory are all pointed at it, so the settings file the pass reads is this test's own file
//! and the project it writes is this test's own folder. One scenario per test binary (see the
//! sibling files), because those variables are process-wide.
//!
//! Declared once in `suite/mod.rs` and `use`d by each test file; `just test` runs every file in a process of its own,
//! so the one-fixture guard holds one scenario per process.

use std::path::{Path, PathBuf};

use crate::common;
use common::footage;
use naivepost::layout::Tree;
use naivepost::project::{MarkingPass, Project};
use naivepost::requests::{self, Word, WordsDoc};
use naivepost::settings::{self, Conf};
use naivepost::transcribe::SAMPLE_RATE;

pub use common::{point_llm_at as point_at, Fake as FakeLlm};

/// Two takes meeting at a seam, five words each, one second per word. `take-a` ends
/// "the network is live today" and `take-b` says it again as "the network goes live now": a
/// restart, so leaving take-a's tail out is one stretch at the join.
pub const TAKE_A: [&str; 5] = ["the", "network", "is", "live", "today"];
pub const TAKE_B: [&str; 5] = ["the", "network", "goes", "live", "now"];

/// The session folder this scenario runs in, with its settings folder and project beside it.
pub struct Fixture {
    pub root: PathBuf,
    pub tree: Tree,
    pub project: Project,
}

/// Build the whole session under one temp root and point every path the pass could read at it:
/// settings (`XDG_CONFIG_HOME`), data (`XDG_DATA_HOME`), the working directory, and the project
/// folder itself. Nothing outside this root is read or written.
pub fn fixture(tag: &str) -> Fixture {
    let depth = FIXTURES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    // The pid is part of the name because `cargo test` runs test BINARIES in parallel and two of them may ask
    // for the SAME tag: `f1_10_s3_a_down_llm...` and another binary both call `fixture("down")`, and `depth` is a
    // PER-PROCESS counter that starts at 0 in each, so without the pid both pick one directory, both wipe it out
    // from under the other, and both append their `chat` rows to the same `requests.tsv`. The count this scenario
    // reads back then carries the sibling's dial too -- three asks where two were promised -- which is how it
    // failed in one suite run and passed in the next.
    let root = std::env::temp_dir().join(format!(
        "naivepost-f110live-{tag}-{}-{depth}",
        std::process::id()
    ));
    // Wipe the whole scenario root, INCLUDING any answer cached under an earlier run of this tag:
    // a cached reply would answer the ask without ever reaching the fake server, and the test would
    // then assert about a request that never went out.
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
    // The LLM address is deliberately NOT written here: `settings::save` replaces the whole file,
    // so an address set before this call would be wiped and the pass would dial the default
    // instead of the fake. Every scenario sets it with `point_at` AFTER building the fixture.
    let mut conf = Conf::default();
    conf.model = "textedit-model".to_string();
    settings::save(&paths, &conf).expect("settings written");
    let tree = Tree::new(&session).expect("a .naivepost folder is a project");
    seed_words(&tree, "take-a", &TAKE_A);
    seed_words(&tree, "take-b", &TAKE_B);
    let mut project = Project {
        context: "A lecture about Ethereum.".to_string(),
        ..Default::default()
    };
    project.sources = vec![
        footage("project:sources/take-a.mkv"),
        footage("project:sources/take-b.mkv"),
    ];
    Fixture {
        root,
        tree,
        project,
    }
}

/// How many times this process has built a fixture. Every fixture re-points the process-wide
/// environment, so fixtures nest: each one's root holds the ones made before it, and the previous
/// `session.naivepost` rides along as a `prepare/` folder inside the next one's. Counting keeps
/// every scenario's folder separate, which is what makes the pass read the words it was seeded with.
static FIXTURES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Write one lane's `words.json`: each word one second long, word `n` spanning `n .. n+1`.
pub fn seed_words(tree: &Tree, lane: &str, words: &[&str]) {
    let doc = WordsDoc {
        text: words.join(" "),
        words: words
            .iter()
            .enumerate()
            .map(|(n, word)| Word {
                word: word.to_string(),
                start_sample: n as u64 * SAMPLE_RATE,
                end_sample: (n as u64 + 1) * SAMPLE_RATE,
            })
            .collect(),
    };
    requests::write_words(tree, lane, &doc).expect("words.json written");
}

pub fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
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

/// Run the pass the same way the ▶ handler does: one call, gated on the joins pass.
pub fn press(tree: &Tree, project: &Project) -> Vec<String> {
    naivepost::joins::press_joins(
        tree,
        project,
        MarkingPass::Joins,
        &mut |_, _| {},
        &mut |_| {},
    )
}
