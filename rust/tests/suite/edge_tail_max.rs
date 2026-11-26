// §10-parameters · P.eng.edgeTailMaxSeconds — how long a word's tail is followed (0.25 s), fenced side only.
// 200 Hz envelope, ROOM = 8, WORD = 200: the cap is 50 buckets, the room floor 24, `tail_level` peak − 44.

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
fn p_eng_edgetailmaxseconds_s1_the_cap_is_0_25_and_catalogued_once() {
    assert_eq!((edge::EDGE_TAIL_MAX * HZ) as i64, 50);

    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.edgeTailMaxSeconds")
        .expect("the tail cap must be catalogued for Prepare, whose fenced placement reads it");
    assert_eq!(
        row.from, "edges::EDGE_TAIL_MAX",
        "a row must name the constant its rule reads"
    );
    assert_eq!(row.spelled, "0.25");
    assert_eq!(row.spelled.parse::<f64>().unwrap(), 0.25);

    assert_eq!(
        params::family("P.eng.edgeTailMaxSeconds"),
        params::Family::Eng
    );

    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.edgeTailMaxSeconds")
            .count(),
        1,
        "P.eng.edgeTailMaxSeconds catalogued more than once"
    );
}

#[test]
fn p_eng_edgetailmaxseconds_s2_the_cap_stops_the_follow_when_the_sound_kept_going() {
    // The word peaks at 200 (threshold 156); the 170 plateau clears it for 1.5 s, far past the cap.
    let e = edges(8.0, &[(1.0, 1.5, WORD), (1.5, 3.0, 170)]);
    let w = word("stays", 1.0, 1.5);
    // Sound runs to bucket 600; the walk stops at 300 + 50 = 350 and no trough is quieter: 350/200.
    assert_eq!(
        e.end_after(&w, 4.0),
        1.75,
        "the follow stops at the cap, not where the sound stops"
    );
    assert_eq!(
        e.end_after(&w, 4.0),
        w.e + edge::EDGE_TAIL_MAX,
        "exactly the cap past the aligner's end"
    );
    assert!(
        e.end_after(&w, 4.0) < 3.0,
        "the cap cuts the tail off long before the sound does"
    );
}

#[test]
fn p_eng_edgetailmaxseconds_s3_the_cap_is_a_ceiling_not_a_target() {
    // The 0.1 s plateau ends at bucket 320, inside the fifty-bucket window.
    let e = edges(8.0, &[(1.0, 1.5, WORD), (1.5, 1.6, 170)]);
    let w = word("stays", 1.0, 1.5);
    assert_eq!(
        e.end_after(&w, 4.0),
        1.6,
        "a short tail lands where it stops, well short of the cap"
    );
    assert!(
        e.end_after(&w, 4.0) < w.e + edge::EDGE_TAIL_MAX,
        "nowhere near the ceiling"
    );

    let long = edges(8.0, &[(1.0, 1.5, WORD), (1.5, 3.0, 170)]);
    assert!(
        e.end_after(&w, 4.0) < long.end_after(&w, 4.0),
        "1.6 < 1.75: the cap truncates, never extends"
    );
}

#[test]
fn p_eng_edgetailmaxseconds_s4_the_same_cap_bounds_the_resume_side() {
    // The plateau runs a full second ahead of the word, but the walk back stops at 400 − 50 = 350.
    let e = edges(8.0, &[(1.0, 2.0, 170), (2.0, 2.5, WORD)]);
    let w = word("resumes", 2.0, 2.5);
    assert_eq!(
        e.start_before(&w, 1.0),
        1.75,
        "the walk back stops at the cap: 2.0 - 0.25"
    );
    assert_eq!(
        e.start_before(&w, 1.0),
        w.s - edge::EDGE_TAIL_MAX,
        "exactly the cap before the word starts"
    );
    assert!(
        e.start_before(&w, 1.0) > 1.0,
        "and nowhere near the fence the words set"
    );
}

// Compile-time: the tail is followed for less time than the trough is searched after it.
const _: () = assert!(edge::EDGE_TAIL_MAX < edge::TROUGH_REACH);
#[test]
fn p_eng_edgetailmaxseconds_s5_the_cap_is_fenced_only_and_is_not_its_neighbours() {
    let e = edges(8.0, &[(1.0, 1.5, WORD), (1.5, 3.0, 170)]);
    let w = word("stays", 1.0, 1.5);
    assert_eq!(e.end_after(&w, 4.0), 1.75);
    // `end_before` asks where the sound before ended (bounded by EDGE_REACH), so it travels 0.45 s, past the cap.
    assert!(
        (e.end_before(3.5) - 3.05).abs() < 1e-9,
        "end_before ignores the tail cap: the pad lands after the run"
    );
    assert!(
        3.5 - e.end_before(3.5) > edge::EDGE_TAIL_MAX,
        "it travels further than the tail cap allows"
    );

    assert_eq!(edge::TROUGH_REACH, 0.4);
    assert_eq!(edge::EDGE_PAD, 0.05);
    assert_eq!(edge::WORD_PAD, 0.08);
    assert_eq!(edge::EDGE_REACH, 0.8);
    assert_eq!(edge::LATE_STAMP, 0.6);
    assert_eq!(edge::ENVELOPE_WINDOW, 4.0);

    assert_ne!(
        edge::EDGE_TAIL_MAX,
        edge::EDGE_TAIL_DB,
        "how long to chase the tail is not how deep it may be"
    );
    assert_ne!(
        edge::EDGE_TAIL_MAX,
        edge::TROUGH_REACH,
        "the follow window is not the search window after it"
    );
    assert_ne!(
        edge::EDGE_TAIL_MAX,
        edge::EDGE_PAD,
        "a follow bound is not a leftover pad"
    );
    assert_ne!(
        edge::EDGE_TAIL_MAX,
        edge::WORD_PAD,
        "a follow bound is not a word's room"
    );
    assert_ne!(
        edge::EDGE_TAIL_MAX,
        edge::EDGE_REACH,
        "the tail cap is not the edge's reach"
    );
    assert_ne!(
        edge::EDGE_TAIL_MAX,
        edge::LATE_STAMP,
        "the tail cap is not the stamp-lateness bound"
    );
    assert_ne!(
        edge::EDGE_TAIL_MAX,
        edge::ENVELOPE_WINDOW,
        "the tail cap is not the room window"
    );

    assert_eq!(
        anywhere("P.eng.edgeTailMaxSeconds").from,
        "edges::EDGE_TAIL_MAX"
    );
}
