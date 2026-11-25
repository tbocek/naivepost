//! F1.10 S3's live half over a socket: the harness the one-scenario-per-binary join tests share.
//! A scenario points the process-wide XDG dirs and working directory at one temp root, hence one per binary.

use std::path::{Path, PathBuf};

use crate::common;
use common::footage;
use naivepost::layout::Tree;
use naivepost::project::{MarkingPass, Project};
use naivepost::requests::{self, Word, WordsDoc};
use naivepost::settings::{self, Conf};
use naivepost::transcribe::SAMPLE_RATE;

pub use common::{point_llm_at as point_at, Fake as FakeLlm};

/// Two takes meeting at a seam, one second per word; `take-b` restarts take-a's tail, one stretch at the join.
pub const TAKE_A: [&str; 5] = ["the", "network", "is", "live", "today"];
pub const TAKE_B: [&str; 5] = ["the", "network", "goes", "live", "now"];

pub struct Fixture {
    pub root: PathBuf,
    pub tree: Tree,
    pub project: Project,
}

/// Build the session under one temp root: settings, data, working directory and project all point inside it.
pub fn fixture(tag: &str) -> Fixture {
    let depth = FIXTURES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    // The pid is in the name: test binaries run in parallel and `depth` restarts at 0 in each, so two binaries
    // asking for the same tag would otherwise share, and wipe, one directory.
    let root = std::env::temp_dir().join(format!(
        "naivepost-f110live-{tag}-{}-{depth}",
        std::process::id()
    ));
    // Wipe the whole root, cached answers included: a cached reply would never reach the fake server.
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
    // No LLM address here: `settings::save` replaces the whole file, so scenarios call `point_at` afterwards.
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

/// Fixtures built in this process; each nests inside the previous root, and the count keeps their folders apart.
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
