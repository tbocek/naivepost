//! §10 P.eng.joinReachWords = 3: `textedit::dedupe_joins` compares that many kept words either side of a cut;
//! a doubled saying drops the earlier copy, since what was said last is what the speaker meant to keep.

use crate::common::params;
use naivepost::hand_edit;
use naivepost::tools::textedit;

use crate::common;
use common::all_rows;

/// Words with one second each, so word `i` starts at second `i`.
fn fixture(words: &[&str]) -> (Vec<String>, Vec<(f64, f64)>) {
    let w: Vec<String> = words.iter().map(|s| s.to_string()).collect();
    let t: Vec<(f64, f64)> = (0..words.len())
        .map(|i| (i as f64, i as f64 + 1.0))
        .collect();
    (w, t)
}

fn kept(v: &[bool]) -> Vec<bool> {
    v.to_vec()
}

#[test]
fn p_eng_joinreachwords_s1_the_reach_is_3_and_catalogued_once() {
    assert_eq!(textedit::JOIN_REACH_WORDS, 3);

    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.joinReachWords")
        .expect("the join reach must be catalogued for Prepare, whose dedupe reads it");
    assert_eq!(
        row.from, "tools::textedit::JOIN_REACH_WORDS",
        "a row must name the constant its rule reads"
    );
    assert_eq!(row.spelled, "3");
    assert_eq!(row.spelled.parse::<usize>().unwrap(), 3);

    assert_eq!(params::family("P.eng.joinReachWords"), params::Family::Eng);

    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.joinReachWords")
            .count(),
        1,
        "P.eng.joinReachWords catalogued more than once"
    );
}

#[test]
fn p_eng_joinreachwords_s2_one_doubled_word_across_the_cut() {
    // The model dropped the stumble but kept both sayings of "start again": the case the keep-mask cannot see.
    let (w, t) = fixture(&[
        "so", "we", "start", "again", "gone", "start", "again", "now",
    ]);
    let mut k = kept(&[true, true, true, true, false, true, true, true]);
    let notes = textedit::dedupe_joins(&w, &t, &mut k, &[]);

    assert_eq!(notes.len(), 1, "one join, one note: {notes:?}");
    assert_eq!(
        &k[..4],
        &[true, true, false, false],
        "the earlier copy's tail is dropped"
    );
    assert!(
        k[5] && k[6],
        "the later copy stays: what was said last is what the speaker meant to keep"
    );
    // Stamped at the earlier copy's head (word 2 → second 2.0).
    assert_eq!(notes[0], textedit::dedupe_note(t[2].0, "start again"));
    assert!(
        notes[0].starts_with("2: "),
        "stamped at the earlier copy's start: {}",
        notes[0]
    );
    assert_eq!(
        &k,
        &[true, true, false, false, false, true, true, true],
        "the whole earlier copy goes"
    );
}

#[test]
fn p_eng_joinreachwords_s3_a_whole_reach_of_words_can_go_as_one_note() {
    let (w, t) = fixture(&["x", "a", "b", "c", "gone", "a", "b", "c", "y"]);
    let mut k = kept(&[true, true, true, true, false, true, true, true, true]);
    let notes = textedit::dedupe_joins(&w, &t, &mut k, &[]);

    assert_eq!(
        notes.len(),
        1,
        "the break after a match means one note per join: {notes:?}"
    );
    assert_eq!(
        &k,
        &[true, false, false, false, false, true, true, true, true],
        "all three earlier words go, x untouched"
    );
    assert!(
        notes[0].contains("\"a b c\""),
        "the note names all three words: {}",
        notes[0]
    );
    assert!(
        notes[0].starts_with("1: "),
        "stamped at the first dropped word's second: {}",
        notes[0]
    );
}

/// A longer repeat either lines up inside the window or is left to the retake matcher (F1.9).
#[test]
fn p_eng_joinreachwords_s4_only_the_reach_is_compared() {
    // (a) "x A B C D | B C D E": `before` is capped at B C D, so exactly those three drop.
    let (w, t) = fixture(&["x", "A", "B", "C", "D", "gone", "B", "C", "D", "E"]);
    let mut k = kept(&[true, true, true, true, true, false, true, true, true, true]);
    let notes = textedit::dedupe_joins(&w, &t, &mut k, &[]);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(
        &k,
        &[true, true, false, false, false, false, true, true, true, true],
        "three dropped, x and A still kept"
    );
    assert!(notes[0].contains("\"B C D\""), "{}", notes[0]);

    // (b) a four-word repeat: capped [B,C,D] never lines up with [A,B,C]; a retake is left to its matcher.
    let (w2, t2) = fixture(&["A", "B", "C", "D", "gone", "A", "B", "C", "D"]);
    let mut k2 = kept(&[true, true, true, true, false, true, true, true, true]);
    let notes2 = textedit::dedupe_joins(&w2, &t2, &mut k2, &[]);
    assert!(
        notes2.is_empty(),
        "a four-word repeat is beyond the reach: {notes2:?}"
    );
    assert_eq!(
        &k2,
        &[true, true, true, true, false, true, true, true, true],
        "nothing changed"
    );
}

#[test]
fn p_eng_joinreachwords_s5_scan_edges_inherited_word_equality_and_neighbours() {
    // (i) eight kept words before the run: the note still names at most the reach.
    let (w, t) = fixture(&[
        "one", "two", "three", "four", "five", "six", "seven", "go", "gone", "go", "on",
    ]);
    let mut k = kept(&[
        true, true, true, true, true, true, true, true, false, true, true,
    ]);
    let notes = textedit::dedupe_joins(&w, &t, &mut k, &[]);
    assert_eq!(notes.len(), 1, "{notes:?}");
    let named = notes[0].split('"').nth(1).unwrap_or("");
    assert!(
        named.split_whitespace().count() <= textedit::JOIN_REACH_WORDS,
        "a long near side still yields at most the reach: {named:?}"
    );
    assert_eq!(named, "go", "only the doubled word itself went: {named:?}");

    // (ii) a drop run with nothing kept after it ends the scan: no far side, no join.
    let (w2, t2) = fixture(&["kept", "gone", "also gone"]);
    let mut k2 = kept(&[true, false, false]);
    assert!(
        textedit::dedupe_joins(&w2, &t2, &mut k2, &[]).is_empty(),
        "no far side: nothing to compare"
    );
    assert_eq!(&k2, &[true, false, false], "and nothing dropped");

    // (iii) words compare by the retake matcher's `same_word`, not ==: a respelled long word still matches...
    let (w3, t3) = fixture(&["we", "start", "gone", "starts", "here"]);
    let mut k3 = kept(&[true, true, false, true, true]);
    let notes3 = textedit::dedupe_joins(&w3, &t3, &mut k3, &[]);
    assert_eq!(
        notes3.len(),
        1,
        "\"start\"/\"starts\" is one word to the matcher: {notes3:?}"
    );
    assert!(!k3[1], "the earlier copy goes");
    // ...while two-letter words must match exactly: "to"/"too" is not the same word.
    let (w4, t4) = fixture(&["next", "to", "gone", "too", "far"]);
    let mut k4 = kept(&[true, true, false, true, true]);
    assert!(
        textedit::dedupe_joins(&w4, &t4, &mut k4, &[]).is_empty(),
        "\"to\" and \"too\" are different words"
    );
    assert_eq!(&k4, &[true, true, false, true, true], "nothing dropped");

    // (iv) neighbours: P.eng.keepReachWords and P.machine.seamReachWords are other rules.
    assert_eq!(hand_edit::KEEP_REACH, 200);
    assert_eq!(textedit::SEAM_REACH_WORDS, 140);
    assert_ne!(
        textedit::JOIN_REACH_WORDS,
        hand_edit::KEEP_REACH,
        "a dedupe window is not the match's look-back"
    );
    assert_ne!(
        textedit::JOIN_REACH_WORDS,
        textedit::SEAM_REACH_WORDS,
        "what is compared for a doubling is not what is shown for the answer"
    );

    // P.eng.repeatSkip also equals 3 but is the repeat matcher's step-over, a different rule.
    assert_eq!(
        params::find("P.eng.repeatSkip").map(|r| r.from),
        Some("retakes::REPEAT_SKIP"),
    );
}

#[test]
fn p_eng_joinreachwords_s6_a_join_left_whole_is_looked_at_too() {
    // 12-admin: the model kept this join whole ("a complete sentence, then a new one"); the take had stopped on the
    // words the next one opens with, and the person cut "und Wrapped Ethers." by hand.
    let text = "dann braucht man eben diesen Wrapped Ether und Wrapped Ethers. Und Wrapped Ethers gibt es auch";
    let words: Vec<&str> = text.split(' ').collect();
    let seam = words
        .iter()
        .position(|w| *w == "Und")
        .expect("the next take opens with Und");
    let (w, t) = fixture(&words);
    let mut k = vec![true; w.len()];
    let notes = textedit::dedupe_joins(&w, &t, &mut k, &[seam]);
    assert_eq!(notes.len(), 1, "{notes:?}");
    let left: Vec<&str> = w
        .iter()
        .zip(&k)
        .filter(|(_, keep)| **keep)
        .map(|(word, _)| word.as_str())
        .collect();
    assert_eq!(
        left.join(" "),
        "dann braucht man eben diesen Wrapped Ether Und Wrapped Ethers gibt es auch",
        "the earlier saying goes, the next take stays whole"
    );

    // A join left whole with nothing said twice across it stays as it is.
    let (w, t) = fixture(&[
        "wartet", "man", "sieben", "Tage.", "Dann", "die", "nächste", "Aussage",
    ]);
    let mut k = vec![true; w.len()];
    assert!(textedit::dedupe_joins(&w, &t, &mut k, &[4]).is_empty());
    assert!(k.iter().all(|keep| *keep), "nothing dropped");
}

#[test]
fn p_eng_joinreachwords_s6_the_fixers_punctuation_hides_no_repeat() {
    // 14-news 4:55: the fixer glued a dash to the word ("— Anthropic"), the model kept the join whole, and the
    // dedupe compared the written words, so "Anthropic and OpenAI" stayed on both sides of the cut.
    let words = [
        "two", "labs", "went", "public", "— Anthropic", "and", "OpenAI.", "Anthropic", "and", "OpenAI", "each",
        "found",
    ];
    let seam = 7;
    let (w, t) = fixture(&words);
    let mut k = vec![true; w.len()];
    let notes = textedit::dedupe_joins(&w, &t, &mut k, &[seam]);
    assert_eq!(notes.len(), 1, "{notes:?}");
    let left: Vec<&str> = w
        .iter()
        .zip(&k)
        .filter(|(_, keep)| **keep)
        .map(|(word, _)| word.as_str())
        .collect();
    assert_eq!(
        left.join(" "),
        "two labs went public Anthropic and OpenAI each found",
        "the earlier saying goes, dash and full stop included"
    );

    // A mark with no letters is no word of a repeat: two dashes either side of a cut stay.
    let (w, t) = fixture(&["went", "public", "—", "—", "then", "more"]);
    let mut k = vec![true; w.len()];
    let _ = textedit::dedupe_joins(&w, &t, &mut k, &[3]);
    assert!(k[..2].iter().all(|keep| *keep), "the words before the mark stay");
}
