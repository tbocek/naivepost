//! F0.2 S4: the ▶ press itself asks no model; the retake and joins passes run only as stages, off the window thread.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::footage;
use naivepost::layout::Tree;
use naivepost::project::{MarkingPass, Project};
use naivepost::requests::{self, Word, WordsDoc};
use naivepost::transcribe::SAMPLE_RATE;
use naivepost::ui;

/// A root with `<root>/session.naivepost/` made and cwd pinned to the root.
fn pin_session(tag: &str) -> (PathBuf, Tree) {
    let root = std::env::temp_dir().join(format!("naivepost-f02s4-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = naivepost::startup::session_dir(&root);
    std::fs::create_dir_all(&dir).expect("session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the session root");
    let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
    (root, tree)
}

fn seed_transcript(tree: &Tree, lane: &str, rows: &[(f64, f64, &str)]) {
    let path = tree.transcript_tsv(lane);
    std::fs::create_dir_all(path.parent().expect("transcript dir")).expect("transcript dir");
    let text: String = rows
        .iter()
        .map(|(start, end, said)| format!("{start:.2}\t{end:.2}\tAda\t{said}\n"))
        .collect();
    std::fs::write(&path, text).expect("transcript written");
}

/// Write `words.json` for one lane, one word a second: what F1.10's joins pass reads.
fn seed_words(tree: &Tree, lane: &str, words: &[&str]) {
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

#[test]
fn f0_2_s4_the_press_asks_no_model() {
    static RAN: AtomicBool = AtomicBool::new(false);
    let app = adw::Application::builder()
        .application_id(ui::APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(|app| {
        crate::common::serve_fake_audio();
        let (_keep, tree) = pin_session("press");
        // Four lines, one after a 2 s gap: enough for the retake pass to brief on.
        seed_transcript(
            &tree,
            "lecture",
            &[
                (0.0, 1.0, "so the ledger records every transfer"),
                (3.0, 4.0, "and the chain keeps the total"),
                (4.5, 5.5, "which is what we audit"),
                (6.0, 7.0, "every quarter without fail"),
            ],
        );
        let model = Project {
            sources: vec![footage("project:sources/lecture.mkv")],
            ..Default::default()
        };
        assert_eq!(
            model.policy.marking_pass.value,
            MarkingPass::Retakes,
            "the default pass is the one that used to run at the press"
        );
        let window = ui::build_window(app, &model, "Prepare");
        window.present();

        ui::play_button(&window)
            .expect("the run bar has a ▶")
            .emit_clicked();
        assert!(
            naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
            "the press's worker answered"
        );

        let logs = ui::window_logs();
        assert!(
            logs.iter()
                .any(|line| line == ">>> prepare: 1 input file(s)"),
            "the press reached Prepare's started path: {logs:?}"
        );
        assert!(
            !logs.iter().any(|line| line.starts_with(">>> retakes:")),
            "the press briefed no retake pass: {logs:?}"
        );
        assert!(
            !tree.retakes_tsv().exists(),
            "and wrote no marks file: {:?}",
            tree.retakes_tsv()
        );
        press_joins_asks_nothing(app);
        RAN.store(true, Ordering::SeqCst);
        app.quit();
    });
    app.run_with_args::<String>(&[]);
    assert!(RAN.load(Ordering::SeqCst), "the press check never ran");
}

fn press_joins_asks_nothing(app: &adw::Application) {
    let (_keep, tree) = pin_session("joins");
    seed_words(&tree, "take-a", &["one", "two", "three", "four"]);
    seed_words(&tree, "take-b", &["five", "six", "seven", "eight"]);
    let model = Project {
        sources: vec![
            footage("project:sources/take-a.mkv"),
            footage("project:sources/take-b.mkv"),
        ],
        ..Default::default()
    };
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    ui::set_marking_pass(MarkingPass::Joins);

    ui::play_button(&window)
        .expect("the run bar has a ▶")
        .emit_clicked();
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );

    let logs = ui::window_logs();
    assert!(
        logs.iter()
            .any(|line| line == ">>> prepare: 2 input file(s)"),
        "the joins press reached Prepare's started path: {logs:?}"
    );
    assert!(
        !logs.iter().any(|line| line.starts_with(">>> text edit:")),
        "the press briefed no joins pass: {logs:?}"
    );
    assert!(
        !tree.final_txt().exists() && !tree.retakes_tsv().exists(),
        "and wrote neither file: {:?} {:?}",
        tree.final_txt(),
        tree.retakes_tsv()
    );
}
