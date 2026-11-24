//! Every mark in `retakes.tsv` is in SESSION seconds, because the merge and the words cut read it so. Two of its
//! writers made theirs in each recording's own seconds: the retakes pass (its lines straight from each recording's
//! `transcript.tsv`) and a hand-edited `final.txt` (its words straight from each `words.json`). With two or more
//! recordings, a stumble in recording 2 at its own 10 s was marked at session 10 s, inside recording 1.

use naivepost::layout::Tree;
use naivepost::project::{Project, Source};
use naivepost::requests::{Word, WordsDoc};

const FIRST: &str = "2026-11-20 09-10-11";
const SECOND: &str = "2026-11-20 09-12-26";

fn tree(tag: &str) -> Tree {
    let dir = std::env::temp_dir().join(format!(
        "naivepost-retake-clock-{tag}-{}.naivepost",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Tree::new(&dir).unwrap()
}

fn stored(name: &str) -> String {
    format!("project:sources/{name}.mkv")
}

fn project() -> Project {
    Project {
        sources: [FIRST, SECOND]
            .iter()
            .map(|name| Source {
                path: stored(name),
                footage: true,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// Where the second recording starts on the session clock, by the same rule the merge places it.
fn second_start() -> f64 {
    let names = [format!("{FIRST}.mkv"), format!("{SECOND}.mkv")];
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let at = naivepost::fix_transcripts::placement(&refs)[1];
    assert!(
        at > 100.0,
        "the stamps put the second recording 135 s in: {at}"
    );
    at
}

#[test]
fn f1_9_the_retakes_pass_numbers_lines_on_the_session_clock() {
    let tree = tree("lines");
    for (lane, row) in [
        (FIRST, "0.50\t2.00\tSPEAKER_00\thello and welcome\n"),
        (SECOND, "1.40\t5.72\tSPEAKER_00\tund aktuell sehen wir\n"),
    ] {
        let path = tree.transcript_tsv(lane);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, row).unwrap();
    }
    let lines = naivepost::retakes::spoken_lines(&tree, &project());
    assert_eq!(lines.len(), 2);
    assert_eq!((lines[0].n, lines[0].start, lines[0].end), (1, 0.5, 2.0));
    let at = second_start();
    assert_eq!(lines[1].n, 2);
    assert!(
        (lines[1].start - (at + 1.4)).abs() < 1e-9 && (lines[1].end - (at + 5.72)).abs() < 1e-9,
        "the second recording's line sits at its session second: {:?}",
        (lines[1].start, lines[1].end)
    );
}

fn words(text: &[(&str, f64, f64)]) -> WordsDoc {
    WordsDoc {
        text: String::new(),
        words: text
            .iter()
            .map(|(word, start, end)| Word {
                word: word.to_string(),
                start_sample: (start * 16_000.0) as u64,
                end_sample: (end * 16_000.0) as u64,
            })
            .collect(),
    }
}

#[test]
fn f1_12_a_hand_edit_reads_the_words_on_the_session_clock() {
    let tree = tree("hand");
    naivepost::project::save(&project(), tree.dir()).unwrap();
    // No word list: each recording's own words, placed by its name and taken in clock order.
    naivepost::requests::write_words(&tree, SECOND, &words(&[("zweite", 1.0, 1.5)])).unwrap();
    naivepost::requests::write_words(&tree, FIRST, &words(&[("erste", 0.5, 0.9)])).unwrap();
    let sources = vec![stored(FIRST), stored(SECOND)];
    let (said, times) = naivepost::hand_edit::session_words(&tree, &sources);
    assert_eq!(said, ["erste", "zweite"]);
    let at = second_start();
    assert!((times[1].0 - (at + 1.0)).abs() < 1e-3, "{times:?}");

    // With the session word list Prepare wrote, that list: its words as written, on its (session) clock.
    let list = serde_json::json!([
        {"source": FIRST, "match_word": "erste", "written": "Erste", "start": 0.5, "end": 0.9, "stray": false},
        {"source": SECOND, "match_word": "zweite", "written": "zweite,", "start": at + 1.0, "end": at + 1.5, "stray": false}
    ]);
    let path = tree.session_word_list_json();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, list.to_string()).unwrap();
    let (said, times) = naivepost::hand_edit::session_words(&tree, &sources);
    assert_eq!(said, ["Erste", "zweite,"], "as final.txt was written");
    assert_eq!(times[1], (at + 1.0, at + 1.5));
}
