// §10-parameters · P.eng.edgeTailDB — the fenced edge placement's tail threshold: 12 dB under the word's own peak.
// Fixtures: a hand-written 200 Hz envelope, ROOM = 8, WORD = 200; the room floor in these windows is 24.

use crate::common::params;
use naivepost::edges::{self as edge, Edges};

use crate::common;
use common::{all_rows, anywhere, word};

const HZ: f64 = 200.0;
const ROOM: u8 = 8;
const WORD: u8 = 200;

fn edges(total: f64, spans: &[(f64, f64, u8)]) -> Edges {
    Edges::new(common::wave(total, spans, HZ, ROOM), 0.0)
}

#[test]
fn p_eng_edgetaildb_s1_the_threshold_is_12_db_and_catalogued_once() {
    // The cache holds linear peaks while the threshold is in dB on a −70…0 meter: 12 dB is 44 bytes (kept, §04).
    assert_eq!((edge::EDGE_TAIL_DB * 255.0 / 70.0).round(), 44.0);

    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.edgeTailDB")
        .expect(
            "the tail threshold must be catalogued for Prepare, whose fenced placement reads it",
        );
    assert_eq!(
        row.from, "edges::EDGE_TAIL_DB",
        "a row must name the constant its rule reads"
    );
    assert_eq!(row.spelled, "12");
    assert_eq!(row.spelled.parse::<f64>().unwrap(), 12.0);

    assert_eq!(params::family("P.eng.edgeTailDB"), params::Family::Eng);

    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.edgeTailDB")
            .count(),
        1,
        "P.eng.edgeTailDB catalogued more than once"
    );
}

#[test]
fn p_eng_edgetaildb_s2_a_tail_within_the_threshold_is_followed() {
    // Threshold 200 − 44 = 156; the 170 plateau is inside it, so it is still the word's sound.
    let e = edges(8.0, &[(1.0, 1.5, WORD), (1.5, 2.4, 170)]);
    let w = word("stays", 1.0, 1.5);
    assert_eq!(
        e.end_after(&w, 4.0),
        1.75,
        "the tail is walked to the follow-cap, not dropped at the stamp"
    );
    assert!(
        e.end_after(&w, 4.0) > w.e,
        "inside the threshold the cut goes past the aligner's end"
    );
}

#[test]
fn p_eng_edgetaildb_s3_a_tail_deeper_than_the_threshold_is_left_behind() {
    // Linear envelope: 12 dB under 200 is 50, so a plateau at 40 is past the threshold.
    let e = edges(8.0, &[(1.0, 1.5, WORD), (1.5, 2.4, 40)]);
    let w = word("stays", 1.0, 1.5);
    assert_eq!(
        e.end_after(&w, 4.0),
        1.5,
        "the cut lands on the aligner's end: the plateau is not the word"
    );
    assert!(
        e.end_after(&w, 4.0) <= w.e,
        "never dragged past the word by what follows it"
    );

    let kept = edges(8.0, &[(1.0, 1.5, WORD), (1.5, 2.4, 170)]);
    assert_ne!(
        kept.end_after(&w, 4.0),
        e.end_after(&w, 4.0),
        "1.75 vs 1.5, the twelve-decibel line"
    );
}

#[test]
fn p_eng_edgetaildb_s4_the_threshold_is_the_words_own_peak_minus_twelve_decibels_not_an_absolute_level(
) {
    // A quieter word (140) puts the threshold at 35; exactly at it still counts (`sound` compares >=).
    let at = edges(8.0, &[(1.0, 1.5, 140), (1.5, 2.0, 35)]);
    assert_eq!(
        at.end_after(&word("stays", 1.0, 1.5), 4.0),
        2.0,
        "exactly at the threshold it still counts"
    );

    let under = edges(8.0, &[(1.0, 1.5, 140), (1.5, 2.0, 34)]);
    assert_eq!(
        under.end_after(&word("stays", 1.0, 1.5), 4.0),
        1.5,
        "one byte under and the tail is gone"
    );

    let loud = edges(8.0, &[(1.0, 1.5, WORD), (1.5, 2.0, 35)]);
    assert_eq!(
        loud.end_after(&word("stays", 1.0, 1.5), 4.0),
        1.5,
        "35 is not the word under a 200 peak"
    );
}

#[test]
fn p_eng_edgetaildb_s5_the_tail_threshold_belongs_to_the_fenced_side_and_is_not_its_neighbours() {
    let e = edges(8.0, &[(1.0, 1.5, WORD), (1.5, 2.4, 40)]);
    let w = word("stays", 1.0, 1.5);
    assert_eq!(e.end_after(&w, 4.0), 1.5);
    // `end_before` judges against the room floor (24), not peak-minus-twelve; 2.4 + 0.05 is inexact, so a tolerance.
    assert!(
        (e.end_before(2.5) - 2.45).abs() < 1e-9,
        "to the envelope-only rule the plateau is sound: the pad lands after it"
    );
    assert_ne!(
        e.end_after(&w, 4.0),
        e.end_before(2.5),
        "two rules, two thresholds, two answers"
    );

    assert_eq!(edge::EDGE_PAD, 0.05);
    assert_eq!(edge::WORD_PAD, 0.08);
    assert_eq!(edge::EDGE_REACH, 0.8);
    assert_eq!(edge::LATE_STAMP, 0.6);
    assert_eq!(edge::TROUGH_REACH, 0.4);

    assert_ne!(
        edge::EDGE_TAIL_DB,
        edge::EDGE_PAD,
        "a level is not a length"
    );
    assert_ne!(edge::EDGE_TAIL_DB, edge::WORD_PAD, "a level is not a room");
    assert_ne!(
        edge::EDGE_TAIL_DB,
        edge::EDGE_REACH,
        "a level is not a reach"
    );
    assert_ne!(
        edge::EDGE_TAIL_DB,
        edge::LATE_STAMP,
        "a level is not a lateness"
    );
    assert_ne!(
        edge::EDGE_TAIL_DB,
        edge::TROUGH_REACH,
        "a level is not a search distance"
    );
    assert_ne!(
        edge::EDGE_TAIL_DB,
        edge::EDGE_TAIL_MAX,
        "how deep a tail may be is not how long it is followed"
    );
    assert_ne!(
        edge::EDGE_TAIL_DB,
        edge::ENVELOPE_WINDOW,
        "a level is not a window"
    );

    assert_eq!(anywhere("P.eng.edgeTailDB").from, "edges::EDGE_TAIL_DB");
}
