//! §04-prepare §6: the join pass's two log lines (the summary and one per mark), with no model on the wire.
//! A reply planted in `cache/llm/textedit` stands in for the server; a dead socket would cost §3's whole patience.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use naivepost::layout::Tree;
use naivepost::project::Project;
use naivepost::requests::{self, Word as SampleWord, WordsDoc};
use naivepost::settings::{self, Conf, Paths};
use naivepost::transcribe::SAMPLE_RATE;
use naivepost::word_list::{self, Word};

/// One word, one second long.
fn w(source: &str, written: &str, start: f64) -> Word {
    Word {
        source: source.to_string(),
        match_word: word_list::bare(written),
        written: written.to_string(),
        start,
        end: start + 1.0,
        stray: false,
        dropped: false,
    }
}

fn run(source: &str, words: &[&str], start: f64) -> Vec<Word> {
    words
        .iter()
        .enumerate()
        .map(|(n, word)| w(source, word, start + n as f64))
        .collect()
}

/// Two recordings meeting at one seam; take-a trails off into a false start that take-b picks up.
fn two_takes() -> Vec<Word> {
    let mut words = run(
        "take-a",
        &["one", "two", "three", "four", "five", "six", "seven"],
        0.0,
    );
    words.extend(run("take-b", &["eight", "nine", "ten", "eleven"], 7.0));
    words
}

/// Repairs the seam by taking take-a's last two words off BEFORE, quoted as §3.5 answers.
const REPAIRED: &str = r#"{"drop_before":"six seven","drop_after":""}"#;

/// A private `XDG_CONFIG_HOME` and a project whose `cache/llm` starts empty; replies are planted where the pass looks.
struct Scene {
    root: PathBuf,
    tree: Tree,
    project: Project,
    conf: Conf,
    seams: Vec<usize>,
    times: Vec<(f64, f64)>,
}

impl Scene {
    fn new(tag: &str) -> Scene {
        let root =
            std::env::temp_dir().join(format!("naivepost-p6-joinsum-{tag}-{}", std::process::id()));
        // Wipe the root, earlier cache included: a leftover reply would answer an ask meant to go unanswered.
        let _ = std::fs::remove_dir_all(&root);
        let config = root.join("config");
        let session = root.join("session.naivepost");
        std::fs::create_dir_all(&session).expect("session folder");
        let paths = Paths {
            config_dir: config.join("naivepost"),
            data_dir: root.join("data"),
        };
        let mut conf = Conf::default();
        conf.model = "textedit-model".to_string();
        settings::save(&paths, &conf).expect("settings written");
        // The pass re-reads its settings from the environment on every ask (§02-services#1).
        unsafe { std::env::set_var("XDG_CONFIG_HOME", &config) };

        let mut project = Project {
            context: "A lecture about Ethereum.".to_string(),
            ..Project::default()
        };
        let _ = &mut project;
        let words = two_takes();
        let times: Vec<(f64, f64)> = words.iter().map(|word| (word.start, word.end)).collect();
        let seams = naivepost::joins::seams(&words);
        Scene {
            root,
            tree: Tree::new(&session).expect("a .naivepost folder is a project"),
            project,
            conf,
            seams,
            times,
        }
    }

    fn words(&self) -> Vec<Word> {
        two_takes()
    }

    fn ask(&self, k: usize, kept: &[bool]) -> naivepost::join_ask::Answered {
        let n = self.seams.len();
        let (wide, before, after) = self.windows(kept);
        naivepost::join_ask::ask_at(
            &self.tree,
            &self.conf,
            &self.project.context,
            k,
            n,
            &wide,
            &before,
            &after,
            0,
            None,
            &|| false,
        )
    }

    /// The cache key `ask_at` hashes for this seam.
    fn parts(&self, k: usize, kept: &[bool]) -> Vec<serde_json::Value> {
        let n = self.seams.len();
        let (wide, before, after) = self.windows(kept);
        naivepost::join_ask::seam_parts(
            &self.system(),
            &self.user(k, n, &wide, &before, &after),
            &self.conf.model,
            0,
        )
    }

    /// Plant a reply under the key the live door looks up, so the ask answers from disk.
    fn plant(&self, k: usize, kept: &[bool], reply: &str) {
        let stored =
            naivepost::llm_cache::store(&self.tree, "textedit", &self.parts(k, kept), reply);
        assert_eq!(
            stored,
            naivepost::llm_cache::Stored::Written,
            "the reply landed in the cache"
        );
    }

    fn system(&self) -> String {
        naivepost::prompt_assembly::system_message(
            &self.wording("system"),
            "textedit",
            &self.wording("textedit"),
            &self.project.context,
            false,
            false,
        )
    }

    /// The seam's three views from the pass's own doors; the one seam's AFTER runs to the end of the list.
    fn windows(&self, kept: &[bool]) -> (String, Vec<String>, Vec<String>) {
        let words = self.words();
        let seam = self.seams[0];
        let before = naivepost::join_ask::window_before(&words, kept, seam);
        let after = naivepost::join_ask::window_after(&words, kept, seam, words.len());
        let wide = naivepost::joins::wide_view(
            &words,
            kept,
            seam,
            &self.seams,
            naivepost::join_ask::WIDE_WORDS,
        );
        (wide, before, after)
    }

    fn user(&self, k: usize, n: usize, wide: &str, before: &[String], after: &[String]) -> String {
        naivepost::joins::request(&self.project.context, k, n, wide, before, after, None)
    }

    fn wording(&self, key: &str) -> String {
        let shipped = naivepost::prompts::shipped_text(key).unwrap_or_default();
        settings::prompt_text(&self.conf_paths(), key, &shipped).unwrap_or(shipped)
    }

    fn conf_paths(&self) -> Paths {
        Paths {
            config_dir: self.root.join("config/naivepost"),
            data_dir: self.root.join("data"),
        }
    }

    /// A seam whose BEFORE window is empty: the pass ends having spoken neither line.
    fn all_before_gone(&self) -> (Vec<Word>, Vec<bool>, usize) {
        let words = self.words();
        let mut kept = vec![true; words.len()];
        for slot in kept.iter_mut().take(self.seams[0]) {
            *slot = false;
        }
        (words, kept, self.seams[0])
    }
}

#[test]
fn sec_04_prepare_6_details_confirmed_against_the_code_verification_pass_joins_summary_names_both_halves(
) {
    let scene = Scene::new("cached");
    let words = scene.words();
    let kept: Vec<bool> = vec![true; words.len()];
    assert_eq!(
        scene.seams.len(),
        1,
        "one recording change, one seam to ask about"
    );
    scene.plant(1, &kept, REPAIRED);

    // Answered off the cache: `from_cache` is what §6's summary counts.
    let answered = scene.ask(1, &kept);
    assert!(
        answered.from_cache,
        "the planted reply was read back: {:?}",
        answered.outcome
    );
    assert_eq!(
        answered.outcome,
        naivepost::joins::Outcome::Applied {
            before: 2,
            after: 0,
            leave: 0
        },
        "and it repaired the seam by taking take-a's last two words"
    );

    scene.plant(1, &kept, REPAIRED);
    // Each join reports before it is asked, so the status line and bar move (§04-prepare F1.10).
    let mut reports: Vec<(f64, String)> = Vec::new();
    let pass = naivepost::join_ask::run_seams_saying(
        &scene.tree,
        &scene.project,
        &words,
        &scene.times,
        &mut |within, words| reports.push((within, words.to_string())),
        &mut |_| {},
    );
    let n = scene.seams.len();
    assert_eq!(
        reports,
        (0..n)
            .map(|index| (
                index as f64 / n as f64,
                format!("repairing join {} of {n}", index + 1)
            ))
            .collect::<Vec<_>>(),
        "one report per join, before its ask"
    );
    let applied = pass
        .logs
        .iter()
        .filter(|line| line.contains("word(s) off"))
        .count();
    assert_eq!(
        applied, 1,
        "the planted reply was read back and applied: {:?}",
        pass.logs
    );
    assert!(pass.removed > 0, "a repair removed words: {:?}", pass.logs);

    let want = naivepost::tools::textedit::joins_repaired_log(applied, applied);
    let said = pass
        .logs
        .iter()
        .find(|line| line.contains("join(s) repaired"))
        .unwrap_or_else(|| panic!("the pass ended without its summary line: {:?}", pass.logs));
    assert_eq!(
        said, &want,
        "every answer came from the cache, so both numbers are the same"
    );
    let at = pass
        .logs
        .iter()
        .position(|line| line.contains("join(s) repaired"))
        .expect("present");
    let seam_at = pass
        .logs
        .iter()
        .position(|line| line.contains("word(s) off"))
        .expect("seam line");
    let written_at = pass
        .logs
        .iter()
        .position(|line| line.contains("words removed in"))
        .expect("arithmetic");
    assert!(
        seam_at < at && at < written_at,
        "seam, summary, arithmetic, in that order: {:?}",
        pass.logs
    );
}

#[test]
fn sec_04_prepare_6_details_confirmed_against_the_code_verification_pass_joins_summary_absent_when_nothing_repaired(
) {
    let scene = Scene::new("nothing");
    // "0 join(s) repaired" would read as a press that got answers, so the summary shares the `removed > 0` gate.
    let gate = |removed: usize| removed > 0;
    assert!(
        !gate(0),
        "nothing removed means the summary's gate stays shut"
    );
    assert!(gate(1), "one word removed opens it");
    let (words, all_before_gone, seam) = scene.all_before_gone();
    assert!(
        naivepost::join_ask::window_before(&words, &all_before_gone, seam).is_empty(),
        "a seam with nothing left before it is not asked about"
    );
    let empty_times: Vec<(f64, f64)> = vec![];
    let pass = naivepost::join_ask::run_seams_saying(
        &scene.tree,
        &scene.project,
        &words,
        &empty_times,
        &mut |_, _| {},
        &mut |_| {},
    );
    assert_eq!(pass.removed, 0, "nothing was removed");
    assert!(
        !pass
            .logs
            .iter()
            .any(|line| line.contains("join(s) repaired") || line.contains("words removed in")),
        "no repair, neither line: {:?}",
        pass.logs
    );

    let scene2 = Scene::new("both");
    let words2 = scene2.words();
    let kept2: Vec<bool> = vec![true; words2.len()];
    scene2.plant(1, &kept2, REPAIRED);
    let times2 = scene2.times.clone();
    let repaired = naivepost::join_ask::run_seams_saying(
        &scene2.tree,
        &scene2.project,
        &words2,
        &times2,
        &mut |_, _| {},
        &mut |_| {},
    );
    let summary_at = repaired
        .logs
        .iter()
        .position(|line| line.contains("join(s) repaired"))
        .expect("the summary is said when something was repaired");
    let written_at = repaired
        .logs
        .iter()
        .position(|line| line.contains("words removed in"))
        .expect("and so is S6's line");
    assert!(summary_at < written_at, "{:?}", repaired.logs);
    assert_eq!(
        repaired.logs[written_at],
        naivepost::joins::written_log(repaired.removed, words2.len(), repaired.stretches),
        "the arithmetic line is the writer's own, unchanged"
    );
}

#[test]
fn sec_04_prepare_6_details_confirmed_against_the_code_verification_pass_joins_per_mark_line_spells_the_words(
) {
    // §6's per-mark line, driven as §F1.12 does: an edited `final.txt` newer than `retakes.tsv`.
    let scene = Marked::new();
    let outcome =
        naivepost::hand_edit::before_cut(&scene.tree, &["project:sources/lecture.mkv".to_string()])
            .expect("the edited text is newer than the marks, so the remake runs");
    assert!(!outcome.refused, "two of six is under the ceiling");
    assert_eq!(
        outcome.marks.len(),
        1,
        "one deleted stretch: {:?}",
        outcome.marks
    );
    let mark = &outcome.marks[0];
    let line = outcome
        .logs
        .iter()
        .find(|line| line.contains("goes"))
        .unwrap_or_else(|| panic!("no per-mark line among {:?}", outcome.logs));
    assert!(
        line.starts_with(">>> text edit: "),
        "§6 spells the line with the pass's own prefix: {line:?}"
    );
    assert_eq!(
        line,
        &format!(
            ">>> text edit: {}-{} goes ({:?})",
            naivepost::tools::mm_ss(mark.s),
            naivepost::tools::mm_ss(mark.to),
            mark.text
        ),
        "seconds and words both come from the mark"
    );
    assert!(
        line.contains(&format!("\"{}\"", mark.text)),
        "the words are quoted, as §6 writes them: {line:?}"
    );
    assert!(
        line.contains("goes (\""),
        "and the shape is `a-b goes (\"…\")`: {line:?}"
    );
    assert_eq!(
        naivepost::tools::mm_ss(mark.s),
        "00:02",
        "the stretch starts at 'three'"
    );
}

/// A session whose `final.txt` has been edited (two words deleted) and whose `retakes.tsv` predates it.
struct Marked {
    tree: Tree,
}

impl Marked {
    fn new() -> Marked {
        let root =
            std::env::temp_dir().join(format!("naivepost-p6-joinmark-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let session = root.join("session.naivepost");
        std::fs::create_dir_all(&session).expect("session folder");
        let tree = Tree::new(&session).expect("a .naivepost folder is a project");
        let words = ["one", "two", "three", "four", "five", "six"];
        // One second per word, so the mark's seconds are the word indices.
        let doc = WordsDoc {
            text: words.join(" "),
            words: words
                .iter()
                .enumerate()
                .map(|(n, word)| SampleWord {
                    word: word.to_string(),
                    start_sample: n as u64 * SAMPLE_RATE,
                    end_sample: (n as u64 + 1) * SAMPLE_RATE,
                })
                .collect(),
        };
        requests::write_words(&tree, "lecture", &doc).expect("words.json written");
        // `final.txt` sits under `prepare/transcript/`, which a bare `fs::write` does not create.
        std::fs::create_dir_all(tree.final_txt().parent().expect("final.txt has a parent"))
            .expect("transcript dir");
        std::fs::write(tree.final_txt(), "one two five six").expect("final.txt");
        std::fs::write(tree.retakes_tsv(), "0\t0\t0\t0\tthe old mark\t\n").expect("retakes.tsv");
        stamp(&tree.retakes_tsv(), Duration::from_secs(60));
        Marked { tree }
    }
}

/// Pin a file's mtime into the past: whether the remake runs is answered off the clock.
fn stamp(path: &Path, ago: Duration) {
    let when = SystemTime::now() - ago;
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(when)
        .unwrap();
}
