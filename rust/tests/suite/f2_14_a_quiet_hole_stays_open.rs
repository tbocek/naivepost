//! 05 F2.14 S3 (2026-11-22, review Cut #9): the walk-back closes a hole the model left, up to P.eng.seamMaxSeconds,
//! only where somebody talked in it. "Somebody talked" is asked of the spoken words when the recordings' words are
//! known. First rewrite: it was asked of each recording from its first word to its last, so every hole inside a
//! recording read as talked in, and a pause the model had left out was put back.

use naivepost::suggest::{self, Walk};

/// One recording 0–30 s, words at 1–9.5 s and 11.8–19 s: a quiet second between 9.5 and 11.8.
fn walk(words: Vec<(f64, f64)>) -> Walk {
    Walk {
        talked: vec![(0.5, 29.0)],
        silences: vec![],
        snap_points: vec![],
        marks: vec![],
        words,
    }
}

#[test]
fn f2_14_s3_a_hole_with_no_word_in_it_stays_open() {
    let model = [(0.0, 10.0), (11.0, 20.0)];
    let quiet = walk(vec![(1.0, 9.5), (11.8, 19.0)]);
    let walked = suggest::walk_back_spans(&model, &quiet);
    assert_eq!(
        walked.segs,
        vec![(0.0, 10.0), (11.0, 20.0)],
        "the pause stays out"
    );
    assert_eq!(walked.closed_len, 2);

    // A word said inside the hole: closing it keeps the word whole.
    let spoken = walk(vec![(1.0, 9.5), (10.2, 10.8), (11.8, 19.0)]);
    let walked = suggest::walk_back_spans(&model, &spoken);
    assert_eq!(walked.segs, vec![(0.0, 20.0)], "the hole had a word in it");

    // Runs that know no words: the run's span still decides, as before.
    let blind = walk(Vec::new());
    assert_eq!(
        suggest::walk_back_spans(&model, &blind).segs,
        vec![(0.0, 20.0)]
    );
}
