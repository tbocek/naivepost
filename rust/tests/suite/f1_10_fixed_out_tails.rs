//! F1.10 (new): words the transcript fix took off the end of a recording are not in the cut.
//! 10-news, 2026-11-14: "…on behalf of travelers and its reason to book an agent" | "Its reasons to book an agent…".

use naivepost::joins;
use naivepost::word_list::{self, Word};

fn word(source: &str, text: &str, at: f64) -> Word {
    Word {
        source: source.to_string(),
        match_word: word_list::bare(text),
        written: text.to_string(),
        start: at,
        end: at + 0.4,
        stray: false,
        dropped: false,
    }
}

fn line(source: &str, text: &str, from: f64) -> Vec<Word> {
    text.split_whitespace()
        .enumerate()
        .map(|(index, each)| word(source, each, from + index as f64 * 0.5))
        .collect()
}

#[test]
fn f1_10_words_left_over_after_a_line_that_matched_are_marked_taken_out() {
    let mut words = line(
        "a",
        "on behalf of travelers and its reason to book an agent",
        0.0,
    );
    assert!(word_list::respelled(
        &mut words,
        &["on", "behalf", "of", "travelers."]
    ));
    let written: Vec<&str> = words.iter().map(|w| w.written.as_str()).collect();
    assert_eq!(
        written,
        [
            "on",
            "behalf",
            "of",
            "travelers.",
            "",
            "",
            "",
            "",
            "",
            "",
            ""
        ]
    );
    let dropped: Vec<bool> = words.iter().map(|w| w.dropped).collect();
    assert_eq!(
        dropped,
        [false, false, false, false, true, true, true, true, true, true, true]
    );
}

#[test]
fn f1_10_words_folded_into_one_printed_word_are_not_taken_out() {
    // "x four oh two" printed as "x402": the three behind it are part of that word, not removed speech.
    let mut words = line("a", "pay with x four oh two", 0.0);
    assert!(word_list::respelled(&mut words, &["pay", "with", "x402"]));
    assert!(words.iter().all(|w| !w.dropped), "{words:?}");
    assert_eq!(words[2].written, "x402");
}

#[test]
fn f1_10_only_the_unbroken_run_at_a_recordings_end_goes() {
    let mut a = line("a", "of travelers and its reason", 0.0);
    for each in &mut a[2..] {
        each.written.clear();
        each.dropped = true;
    }
    // Taken out in mid-recording: stays, a cut there would be a new cut in the middle of a take.
    let mut b = line("b", "its reasons um to book", 10.0);
    b[2].written.clear();
    b[2].dropped = true;
    let mut c = line("c", "the end oh oh", 20.0);
    for each in &mut c[2..] {
        each.written.clear();
        each.dropped = true;
    }
    let words: Vec<Word> = a.into_iter().chain(b).chain(c).collect();
    assert_eq!(joins::fixed_out_tails(&words), [2, 3, 4, 12, 13]);
    assert_eq!(
        joins::fixed_out_log(5, 2),
        ">>> text edit: 5 word(s) at the end of 2 recording(s) were taken out by the transcript fix -- not in the cut"
    );
}

#[test]
fn f1_10_a_list_saved_before_the_mark_existed_still_loads() {
    let old = r#"[{"source":"a","match_word":"this","written":"This","start":3.0,"end":3.4,"stray":false}]"#;
    let words: Vec<Word> = serde_json::from_str(old).unwrap();
    assert!(!words[0].dropped);
}
