// §10 P.eng.troughReachSeconds (0.4 s, `edges::TROUGH_REACH`): how far past the word's tail the fenced side
// searches for the quietest place to cut. Base shape: word [1.0,1.5) at 200 with a 0.1 s plateau of 170, so the
// tail walk stops at bucket 320 and the scan covers 320..=400 (200 Hz).

use crate::common::params;
use naivepost::edges::{self as edge, Edges};

use crate::common;
use common::{all_rows, anywhere, word};

const HZ: f64 = 200.0;
const ROOM: u8 = 8;
const WORD: u8 = 200;
const DIP: u8 = 4;

fn edges(total: f64, spans: &[(f64, f64, u8)]) -> Edges {
    Edges::new(common::wave(total, spans, HZ, ROOM), 0.0)
}

#[test]
fn p_eng_troughreachseconds_s1_the_reach_is_0_4_and_catalogued_once() {
    assert_eq!(edge::TROUGH_REACH, 0.4);
    // The bucket count follows the cache rate (200 Hz).
    assert_eq!((edge::TROUGH_REACH * HZ) as i64, 80);

    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.troughReachSeconds")
        .expect("the trough reach must be catalogued for Prepare, whose fenced placement reads it");
    assert_eq!(
        row.from, "edges::TROUGH_REACH",
        "a row must name the constant its rule reads"
    );
    assert_eq!(row.spelled, "0.4");
    assert_eq!(row.spelled.parse::<f64>().unwrap(), 0.4);

    assert_eq!(
        params::family("P.eng.troughReachSeconds"),
        params::Family::Eng
    );

    // Exactly one row for it across all five lists.
    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.troughReachSeconds")
            .count(),
        1,
        "P.eng.troughReachSeconds catalogued more than once"
    );
}

#[test]
fn p_eng_troughreachseconds_s2_the_cut_settles_into_a_trough_inside_the_reach() {
    // The dip starts at bucket 370, inside the window and below even the room's 8.
    let e = edges(8.0, &[(1.0, 1.5, WORD), (1.5, 1.6, 170), (1.85, 1.95, DIP)]);
    let w = word("stays", 1.0, 1.5);
    assert_eq!(
        e.end_after(&w, 4.0),
        1.85,
        "the cut moves off the tail's end onto the quietest bucket in reach"
    );
    assert!(
        e.end_after(&w, 4.0) > 1.6,
        "further from the word than the tail's end: the trough pulled it"
    );
    assert!(
        e.end_after(&w, 4.0) <= 1.5 + edge::EDGE_TAIL_MAX + edge::TROUGH_REACH,
        "never past tail cap plus reach"
    );
}

/// S3: the boundary itself is scanned.
#[test]
fn p_eng_troughreachseconds_s3_a_quieter_spot_beyond_the_reach_is_not_found() {
    let w = word("stays", 1.0, 1.5);
    let e = edges(8.0, &[(1.0, 1.5, WORD), (1.5, 1.6, 170), (2.1, 2.2, DIP)]);
    assert_eq!(
        e.end_after(&w, 4.0),
        1.6,
        "the dip is out of reach: the cut stays on the tail's end"
    );

    // 2.0 s is bucket 400, which is trough_end: the range is inclusive.
    let at = edges(8.0, &[(1.0, 1.5, WORD), (1.5, 1.6, 170), (2.0, 2.05, DIP)]);
    assert_eq!(
        at.end_after(&w, 4.0),
        2.0,
        "bucket 400 IS trough_end and is scanned"
    );

    assert_ne!(
        e.end_after(&w, 4.0),
        at.end_after(&w, 4.0),
        "0.1 s decides whether the trough is reachable"
    );
}

#[test]
fn p_eng_troughreachseconds_s4_the_earliest_quietest_bucket_wins_and_the_reach_mirrors_on_the_resume_side(
) {
    let w = word("stays", 1.0, 1.5);
    // The comparison is strict `<`, so the nearer of two identical dips wins.
    let ties = edges(
        8.0,
        &[
            (1.0, 1.5, WORD),
            (1.5, 1.6, 170),
            (1.7, 1.75, DIP),
            (1.9, 1.95, DIP),
        ],
    );
    assert_eq!(
        ties.end_after(&w, 4.0),
        1.7,
        "equal dips: the strict less-than keeps the first, toward the word"
    );

    // Mirrored: with silence right before r = [2.2, 2.7) the window is buckets 360..=440; the dip's first bucket
    // there is 370, so the resume lands on 1.85.
    let r = word("resumes", 2.2, 2.7);
    let back = edges(
        8.0,
        &[(1.75, 1.85, 170), (1.85, 1.9, DIP), (2.2, 2.7, WORD)],
    );
    assert_eq!(
        back.start_before(&r, 1.0),
        1.85,
        "the dip inside the backward reach takes the resume"
    );

    // The dip moved to [1.5,1.55) is outside the 360 floor; the [1.75,1.85) plateau's tail still resumes at 1.85.
    let far = edges(
        8.0,
        &[(1.5, 1.55, DIP), (1.75, 1.85, 170), (2.2, 2.7, WORD)],
    );
    // The cut resumes a pad (0.05 s) ahead of the first trough's floor, the room right in front of the word.
    assert!(
        (far.start_before(&r, 1.0) - 2.145).abs() < 1e-9,
        "a pad ahead of the word, in the room before it: {}",
        far.start_before(&r, 1.0)
    );

    // No reachable quiet: the dip buys nothing.
    let quiet = edges(8.0, &[(1.5, 1.55, DIP), (2.2, 2.7, WORD)]);
    // In plain room the cut resumes the same pad ahead of the word.
    assert!(
        (quiet.start_before(&r, 1.0) - 2.145).abs() < 1e-9,
        "plain room: a pad ahead of the word: {}",
        quiet.start_before(&r, 1.0)
    );
    assert_ne!(
        back.start_before(&r, 1.0),
        quiet.start_before(&r, 1.0),
        "a reachable dip moves the cut; an unreachable one does not"
    );
}

#[test]
fn p_eng_troughreachseconds_s5_there_is_no_trough_search_on_the_envelope_only_side_and_this_is_not_its_neighbours(
) {
    let e = edges(8.0, &[(1.0, 1.5, WORD), (1.5, 1.6, 170), (1.85, 1.95, DIP)]);
    let w = word("stays", 1.0, 1.5);
    assert_eq!(e.end_after(&w, 4.0), 1.85);
    // The envelope-only `end_before` follows the end of a sound run: at 2.5 s none is in reach, so it stays 2.5.
    assert_ne!(
        e.end_before(2.5),
        e.end_after(&w, 4.0),
        "two rules, two thresholds, two answers"
    );
    assert_ne!(
        e.end_before(2.5),
        1.85,
        "no trough search: the stamp is not pulled onto the quiet bucket"
    );

    // P.eng.edgePadSeconds (0.05): what is left of a sound once the edge has been placed.
    assert_eq!(edge::EDGE_PAD, 0.05);
    // P.eng.wordPadSeconds (0.08): the room a cut leaves a word when there is no envelope to ask.
    assert_eq!(edge::WORD_PAD, 0.08);
    // P.eng.edgeReachSeconds (0.8): how far an edge may move off its stamp at all.
    assert_eq!(edge::EDGE_REACH, 0.8);
    // P.eng.lateStampSeconds (0.6): how late a stamp may trail its sound.
    assert_eq!(edge::LATE_STAMP, 0.6);

    assert_ne!(
        edge::TROUGH_REACH,
        edge::EDGE_TAIL_MAX,
        "the search behind the tail is not the follow of the tail"
    );
    assert_ne!(
        edge::TROUGH_REACH,
        edge::EDGE_TAIL_DB,
        "a distance is not a level"
    );
    assert_ne!(
        edge::TROUGH_REACH,
        edge::EDGE_PAD,
        "a search distance is not a leftover pad"
    );
    assert_ne!(
        edge::TROUGH_REACH,
        edge::WORD_PAD,
        "a search distance is not a word's room"
    );
    assert_ne!(
        edge::TROUGH_REACH,
        edge::EDGE_REACH,
        "the trough search is not the edge's total reach"
    );
    assert_ne!(
        edge::TROUGH_REACH,
        edge::LATE_STAMP,
        "the trough search is not the stamp-lateness bound"
    );
    assert_ne!(
        edge::TROUGH_REACH,
        edge::ENVELOPE_WINDOW,
        "the trough search is not the room window"
    );

    const {
        assert!(
            edge::EDGE_TAIL_MAX < edge::TROUGH_REACH && edge::TROUGH_REACH < edge::EDGE_REACH,
            "tail cap < trough reach < edge reach: the three nested windows of one cut"
        )
    };
    const {
        assert!(
            edge::EDGE_TAIL_MAX + edge::TROUGH_REACH < edge::EDGE_REACH,
            "a fenced cut may travel tail cap plus reach, which stays inside the envelope-only reach"
        )
    };

    assert_eq!(
        anywhere("P.eng.troughReachSeconds").from,
        "edges::TROUGH_REACH"
    );
}
