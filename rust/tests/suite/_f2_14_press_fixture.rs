//! F2.14's press scenarios, shared by the one-scenario-per-binary files `f2_14_press_{words,model,dead}.rs`:
//! GTK allows one `run_with_args` per process.

use naivepost::cut::{Cut, Seg};
use naivepost::layout::Tree;
use naivepost::project::Project;
use naivepost::requests::{self, AlignedDoc, Word, WordsDoc};
use naivepost::settings::{self, Conf};
use naivepost::textfmt::Retake;

use crate::common::{fixture_dir, temp_dir};

/// A session folder with everything §S1's guards and §S2's inputs read, under a throwaway root.
pub struct Fixture {
    pub root: std::path::PathBuf,
    pub tree: Tree,
    pub project: Project,
}

impl Fixture {
    pub fn fresh(tag: &str) -> Self {
        crate::common::pin_private_cwd();
        let root = temp_dir(tag);
        std::fs::create_dir_all(&root).expect("create the throwaway root");
        let dir = root.join("session.naivepost");
        std::fs::create_dir_all(&dir).expect("create the session folder");
        let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
        std::fs::create_dir_all(
            tree.session_txt()
                .parent()
                .expect("session.txt sits in a folder"),
        )
        .expect("the transcript folder");
        let project = naivepost::project::load(&fixture_dir()).expect("fixture loads");
        let json = serde_json::to_string_pretty(&project).expect("project serialises");
        std::fs::write(dir.join(naivepost::project::PROJECT_FILE), json)
            .expect("write naivepost.json");
        Self {
            root,
            tree,
            project,
        }
    }

    /// §S1's timeline marker, and the seconds the model copies its stamps off.
    pub fn with_timeline(self) -> Self {
        std::fs::write(
            self.tree.session_txt(),
            "0:03 hello there\n0:31 second half\n0:52 that is all\n",
        )
        .expect("write session.txt");
        self
    }

    /// Usable words for `cam0`: `words.json` AND `words.aligned.json`, both non-empty, at 16 kHz.
    pub fn with_words(self, spoken: &[(&str, f64)]) -> Self {
        self.with_words_on("cam0", spoken)
    }

    /// Words filed under the lane the recording's own file names (its stem), where `runs_of` looks them up.
    pub fn with_words_on(self, lane: &str, spoken: &[(&str, f64)]) -> Self {
        let words: Vec<Word> = spoken
            .iter()
            .map(|(text, at)| Word {
                word: text.to_string(),
                start_sample: (*at * 16000.0) as u64,
                end_sample: ((at + 0.3) * 16000.0) as u64,
            })
            .collect();
        let doc = WordsDoc {
            text: spoken
                .iter()
                .map(|(w, _)| *w)
                .collect::<Vec<&str>>()
                .join(" "),
            words,
        };
        requests::write_words(&self.tree, lane, &doc).expect("write words.json");
        requests::write_aligned(&self.tree, lane, &AlignedDoc { words: doc.words })
            .expect("write words.aligned.json");
        self
    }

    pub fn with_marks(self, marks: &[Retake]) -> Self {
        textfmt_write_retakes(marks, &self.tree.retakes_tsv()).expect("write retakes.tsv");
        self
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn textfmt_write_retakes(marks: &[Retake], path: &std::path::Path) -> Result<(), String> {
    naivepost::textfmt::write_retakes(marks, path)
}

pub fn retake(s: f64, e: f64) -> Retake {
    Retake {
        s,
        e,
        again: 0.0,
        to: e,
        text: String::new(),
        whole: String::new(),
    }
}

/// §S2a's start: nothing marked, no `final.txt`, the page's multi-scene cut as the base.
pub fn words_cut() -> Cut {
    let text =
        std::fs::read_to_string(fixture_dir().join("cut/cut.json")).expect("fixture cut.json");
    serde_json::from_str(&text).expect("the fixture cut parses")
}

/// One scene plus room beyond it: what the model is asked about in §S2b.
pub fn one_scene_cut() -> Cut {
    Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 60.0,
            cam: 0,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Points the settings at a throwaway config/data pair and the fake LLM; the press re-reads it per request.
pub fn point_llm_at(url: &str) {
    let root = temp_dir("press-env");
    std::fs::create_dir_all(&root).expect("scenario root");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
    }
    let paths = settings::from_environment().expect("settings folder from the pinned env");
    let mut conf = Conf::default();
    conf.model = "suggest-model".to_string();
    conf.server = url.to_string();
    settings::save(&paths, &conf).expect("settings written");
}

/// `save_insert_cut` writes to the `session.naivepost` beside the working directory, not the folder opened.
pub fn run_tree() -> Tree {
    crate::common::pin_private_cwd();
    let root = std::env::current_dir().expect("the process has a working directory");
    Tree::new(naivepost::startup::session_dir(&root))
        .expect("the working copy is a .naivepost folder")
}

/// The model's answer framed as a real server frames it (`choices[0].message.tool_calls`).
pub fn tool_turn(calls: &[(&str, serde_json::Value)]) -> String {
    let list: Vec<serde_json::Value> = calls
        .iter()
        .map(|(name, args)| {
            serde_json::json!({
                "function": { "name": name, "arguments": args.to_string() },
            })
        })
        .collect();
    serde_json::json!({
        "choices": [{ "message": { "content": "", "tool_calls": list } }]
    })
    .to_string()
}
