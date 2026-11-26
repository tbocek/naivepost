// §10-parameters · P.eng.edgeReachSeconds — the 0.8 s search reach of the envelope-only edge placement
// (`Edges::end_before` / `start_at`); with aligned word times the words fence the edge and it is never consulted.

use crate::common;
use crate::common::params;
use common::{all_rows, anywhere};
use naivepost::edges::{self as edge, Edges};
use naivepost::textfmt::Retake;

const HZ: f64 = 200.0;
const ROOM: u8 = 8;
const WORD: u8 = 120;

fn edges(total: f64, spans: &[(f64, f64, u8)]) -> Edges {
    Edges::new(common::wave(total, spans, HZ, ROOM), 0.0)
}

fn mark(s: f64, e: f64, again: f64, to: f64) -> Retake {
    Retake {
        s,
        e,
        again,
        to,
        text: String::new(),
        whole: String::new(),
    }
}

/// S1: `P.eng.edgeReachSeconds` = 0.8, held by `edges::EDGE_REACH`, catalogued once under the family §10 files it in.
#[test]
fn p_eng_edgereachseconds_s1_the_reach_is_0_8_and_catalogued_once() {
    assert_eq!(edge::EDGE_REACH, 0.8);

    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.edgeReachSeconds")
        .expect("the reach must be catalogued for Prepare, whose edge placement reads it");
    assert_eq!(
        row.from, "edges::EDGE_REACH",
        "a row must name the constant its rule reads"
    );
    assert_eq!(row.spelled, "0.8");
    assert_eq!(row.spelled.parse::<f64>().unwrap(), 0.8);

    assert_eq!(
        params::family("P.eng.edgeReachSeconds"),
        params::Family::Eng
    );

    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.edgeReachSeconds")
            .count(),
        1,
        "P.eng.edgeReachSeconds catalogued more than once"
    );
}

/// S2: half a second of quiet behind the stamp is within 0.8 s: the cut lands just past the sound, plus the pad.
#[test]
fn p_eng_edgereachseconds_s2_a_quiet_gap_inside_the_reach_moves_the_cut_to_where_the_sound_stopped()
{
    let e = edges(8.0, &[(1.0, 2.0, WORD)]);
    assert_eq!(
        e.end_before(2.5),
        2.0 + edge::EDGE_PAD,
        "where the sound before it stopped, plus the pad"
    );
    assert!(
        e.end_before(2.5) < 2.5,
        "inside the reach the envelope answers, so the cut ends earlier than the stamp"
    );
    // The moved distance is what the note reports: 0.5 - 0.05 of a second of quiet dropped.
    assert!((2.5 - e.end_before(2.5) - (0.5 - edge::EDGE_PAD)).abs() < 1e-9);
}

/// S3: a whole second of quiet exceeds the reach, so the stamp stands: a hard bound, not a soft preference.
#[test]
fn p_eng_edgereachseconds_s3_a_sound_further_off_than_the_reach_leaves_the_stamp_alone() {
    let e = edges(8.0, &[(1.0, 2.0, WORD)]);
    assert_eq!(
        e.end_before(3.0),
        3.0,
        "out of reach: the cut stays where the stamp says"
    );

    assert_ne!(e.end_before(2.5), 2.5, "0.5 s away IS within the reach");
    assert_eq!(e.end_before(3.0), 3.0, "1.0 s away is not");

    // Through the flow too: out of reach, the mark keeps its own second and no note is written.
    let (marks, notes) = edge::place_edges(vec![mark(3.0, 4.0, 0.0, 4.0)], &[], |_| Some(&e), &[]);
    assert_eq!(
        marks[0].s, 3.0,
        "out of reach, the stamp stands through place_edges as well"
    );
    assert!(notes.is_empty(), "a stamp that did not move writes no note");
}

/// S4: further back than the reach the resume side refuses to travel rather than clip the retake's sound.
#[test]
fn p_eng_edgereachseconds_s4_the_resume_side_walks_back_over_the_sound_only_inside_the_reach() {
    // The answer is a bucket boundary, `off + j/hz - EDGE_PAD`: 4.545 (bucket 910), not the round 4.55.
    let e = edges(8.0, &[(4.6, 4.9, WORD)]);
    assert!(
        (e.start_at(5.0) - (4.6 - edge::EDGE_PAD)).abs() < 1.0 / HZ + 1e-9,
        "at the retake's onset, less the pad, within one bucket of quantisation"
    );
    assert_eq!(e.start_at(5.0), 4.545, "the exact bucket the walk stops on");
    assert!(
        e.start_at(5.0) < 5.0,
        "inside the reach the envelope pulls the resume earlier"
    );

    let long = edges(8.0, &[(3.0, 5.0, WORD)]);
    assert_eq!(
        long.start_at(5.0),
        5.0,
        "past the reach the resume stays where the stamp says"
    );
}

const _: () = assert!(edge::LATE_STAMP < edge::EDGE_REACH);
#[test]
fn p_eng_edgereachseconds_s5_the_reach_is_not_the_late_stamp_window_nor_the_pad() {
    // 0.7 s of quiet: inside EDGE_REACH but outside LATE_STAMP (0.6), so moving forward would clip the word.
    let e = edges(8.0, &[(3.7, 4.3, WORD)]);
    assert_eq!(
        e.start_at(5.0),
        5.0,
        "the late-stamp window decides here, not the reach"
    );

    // P.eng.edgePadSeconds
    assert_eq!(edge::EDGE_PAD, 0.05);
    // P.eng.wordPadSeconds
    assert_eq!(edge::WORD_PAD, 0.08);
    // TROUGH_REACH: how far into a fenced gap the quietest moment is looked for.
    assert_eq!(edge::TROUGH_REACH, 0.4);

    assert_ne!(
        edge::EDGE_REACH,
        edge::EDGE_PAD,
        "how far to look is not what to leave behind"
    );
    assert_ne!(
        edge::EDGE_REACH,
        edge::WORD_PAD,
        "the envelope's reach is not the word's room"
    );
    assert_ne!(
        edge::EDGE_REACH,
        edge::LATE_STAMP,
        "the walk's bound is not the stamp-lateness bound"
    );
    assert_ne!(
        edge::EDGE_REACH,
        edge::TROUGH_REACH,
        "the stamp-side reach is not the in-fence trough reach"
    );

    assert_eq!(anywhere("P.eng.edgeReachSeconds").from, "edges::EDGE_REACH");
    assert_eq!(anywhere("P.eng.wordPadSeconds").from, "edges::WORD_PAD");
}
