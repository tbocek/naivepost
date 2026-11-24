// §04 F1.13: the session word list is kept on a re-press only while what it was built from is unchanged: a recording
// transcribed again (or added, or fixed again) makes it again. First rewrite: a list on disk was kept whatever changed,
// so joins and retakes read words the session no longer had.

use naivepost::project::{MarkingPass, Project, Source};
use naivepost::requests::{Word, WordsDoc};

fn words(tree: &naivepost::layout::Tree, lane: &str, said: &[&str]) {
    let doc = WordsDoc {
        text: said.join(" "),
        words: said
            .iter()
            .enumerate()
            .map(|(n, word)| Word {
                word: word.to_string(),
                start_sample: n as u64 * 16_000,
                end_sample: (n as u64 + 1) * 16_000,
            })
            .collect(),
    };
    naivepost::requests::write_words(tree, lane, &doc).unwrap();
}

#[test]
fn f1_13_a_recording_transcribed_again_rebuilds_the_list() {
    let root = crate::common::temp_dir("word-list-inputs");
    let session = root.join("session.naivepost");
    std::fs::create_dir_all(&session).unwrap();
    let tree = naivepost::layout::Tree::new(&session).unwrap();
    let project = Project {
        sources: vec![Source {
            path: "project:sources/take-a.mkv".into(),
            footage: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    words(&tree, "take-a", &["the", "network", "is", "live"]);
    let first = naivepost::word_list::press_word_list(&tree, &project, MarkingPass::Joins);
    assert!(
        first
            .iter()
            .any(|line| line.contains("words in the session list")),
        "built: {first:?}"
    );
    let again = naivepost::word_list::press_word_list(&tree, &project, MarkingPass::Joins);
    assert!(
        again.iter().any(|line| line.contains("kept as it is")),
        "unchanged: kept: {again:?}"
    );
    // Transcribed again: other words, another file.
    std::thread::sleep(std::time::Duration::from_millis(20));
    words(&tree, "take-a", &["the", "network", "goes", "live", "now"]);
    let rebuilt = naivepost::word_list::press_word_list(&tree, &project, MarkingPass::Joins);
    assert!(
        rebuilt
            .iter()
            .any(|line| line.contains("5 words in the session list")),
        "its words changed, so the list is made again: {rebuilt:?}"
    );
}
