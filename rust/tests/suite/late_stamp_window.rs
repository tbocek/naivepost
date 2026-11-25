//! §10-parameters P.eng.lateStampSeconds (0.6 s): a resume stamp on quiet walks back over at most that much
//! quiet to the sound before it (`Edges::start_at`); on the 200 Hz fixture envelope that is 120 buckets.

use crate::common::params;
use naivepost::edges::{self as edge, Edges};
use naivepost::textfmt::Retake;

use crate::common;
use common::{all_rows, anywhere};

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

#[test]
fn p_eng_latestampseconds_s1_the_window_is_0_6_and_catalogued_once() {
    assert_eq!(edge::LATE_STAMP, 0.6);

    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.lateStampSeconds")
        .expect(
            "the late-stamp window must be catalogued for Prepare, whose edge placement reads it",
        );
    assert_eq!(
        row.from, "edges::LATE_STAMP",
        "a row must name the constant its rule reads"
    );
    assert_eq!(row.spelled, "0.6");
    assert_eq!(row.spelled.parse::<f64>().unwrap(), 0.6);

    assert_eq!(
        params::family("P.eng.lateStampSeconds"),
        params::Family::Eng
    );

    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.lateStampSeconds")
            .count(),
        1,
        "P.eng.lateStampSeconds catalogued more than once"
    );
}

#[test]
fn p_eng_latestampseconds_s2_a_stamp_inside_the_window_resumes_at_the_sound_that_runs_late() {
    // 0.1 s of quiet < 0.6 s, so the stamp still belongs to the run behind it.
    let e = edges(8.0, &[(4.6, 4.9, WORD)]);
    assert_eq!(
        e.start_at(5.0),
        4.545,
        "at the run's onset, less the post-envelope pad"
    );
    assert!(
        e.start_at(5.0) < 5.0,
        "inside the window the envelope answers, so the resume moves earlier"
    );
    assert!(
        e.start_at(5.0) < 4.6,
        "and it opens onto the sound, not merely off the stamp"
    );
}

/// S3: the window bounds the quiet crossing, not the walk over the sound.
const _: () = assert!((5.0 - 4.25) > edge::LATE_STAMP);
const _: () = assert!((5.0 - 4.25) < edge::EDGE_REACH);
#[test]
fn p_eng_latestampseconds_s3_a_wider_short_run_still_lands_inside_the_window() {
    // Quiet 0.5 s ≤ the 120-bucket window, so the crossing is allowed.
    let e = edges(8.0, &[(4.3, 4.5, WORD)]);
    assert_eq!(
        e.start_at(5.0),
        4.25,
        "the resume lands on the run's onset, less the pad"
    );
    // The walk back exceeds the window yet is legal: how far sound is followed is the reach's business.
    assert_eq!((5.0 - 4.25) * HZ, 150.0, "total travel exceeds the window");
}

#[test]
fn p_eng_latestampseconds_s4_quiet_longer_than_the_window_leaves_the_stamp_alone() {
    // 0.7 s of quiet > 0.6 s, so the stamp stands.
    let e = edges(8.0, &[(3.7, 4.3, WORD)]);
    assert_eq!(
        e.start_at(5.0),
        5.0,
        "too late to be that run's word: the stamp holds"
    );

    // A 0.65 s gap (130 buckets) is out of the window while its onset is inside the 160-bucket reach.
    let tight = edges(8.0, &[(4.3, 4.35, WORD)]);
    assert_eq!(
        tight.start_at(5.0),
        5.0,
        "out of the late window, though inside the reach"
    );
    // 0.6 < 0.8: the window is the tighter bound.
    const _: () = assert!(edge::LATE_STAMP < edge::EDGE_REACH);

    // Through the flow: out of the window the stamp is handed back, and `place_edges` moves the resume to it.
    let (marks, notes) = edge::place_edges(vec![mark(1.0, 4.6, 5.0, 4.0)], &[], |_| Some(&e), &[]);
    assert_eq!(
        marks[0].to, 5.0,
        "out of the window the envelope's answer is the stamp itself"
    );
    assert!(
        marks[0].to <= 5.0 && marks[0].to >= 4.6,
        "the resume stays inside the gap up to the stamp"
    );
    assert_eq!(notes.len(), 1, "the opened gap is reported once");
}

#[test]
fn p_eng_latestampseconds_s5_the_window_is_asked_only_when_the_stamp_lands_on_quiet() {
    // A stamp on sound skips the quiet crossing: straight to the onset.
    let on = edges(8.0, &[(4.5, 5.5, WORD)]);
    assert_eq!(
        on.start_at(5.0),
        4.45,
        "onset less the pad, with no late-stamp walk in between"
    );

    // The cut-end side never asks the window: `end_before` returns a stamp inside sound unchanged.
    assert_eq!(
        on.end_before(5.0),
        5.0,
        "end_before walks by its own reach/quiet rule, not by lateness"
    );

    // The neighbours are separate constants; TROUGH_REACH is a search bound inside a fence, not this item.
    assert_eq!(edge::EDGE_PAD, 0.05);
    assert_eq!(edge::WORD_PAD, 0.08);
    assert_eq!(edge::EDGE_REACH, 0.8);
    assert_eq!(edge::TROUGH_REACH, 0.4);

    assert_ne!(
        edge::LATE_STAMP,
        edge::EDGE_PAD,
        "how late a stamp may be is not what to leave behind"
    );
    assert_ne!(
        edge::LATE_STAMP,
        edge::WORD_PAD,
        "a stamp's lateness bound is not a word's room"
    );
    assert_ne!(
        edge::LATE_STAMP,
        edge::EDGE_REACH,
        "the quiet a stamp may trail is not the edge's reach"
    );
    assert_ne!(
        edge::LATE_STAMP,
        edge::TROUGH_REACH,
        "the stamp window is not the in-fence trough reach"
    );

    assert_eq!(anywhere("P.eng.lateStampSeconds").from, "edges::LATE_STAMP");
}
