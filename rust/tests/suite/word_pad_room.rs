// §10 P.eng.wordPadSeconds (0.08): the room a cut leaves a word, held by `edges::WORD_PAD` — opened on the right
// side of the word in each direction, and a room rather than a minimum (a fence or limit inside it wins).

use crate::common::params;
use naivepost::cut_select;
use naivepost::edges::{self as edge, Edges};
use naivepost::textfmt::Retake;

use crate::common;
use common::{all_rows, anywhere, word};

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

fn none(_: f64) -> Option<&'static Edges> {
    None
}

#[test]
fn p_eng_wordpadseconds_s1_the_pad_is_0_08_and_catalogued_once() {
    assert_eq!(edge::WORD_PAD, 0.08);

    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.wordPadSeconds")
        .expect("the pad must be catalogued for Prepare, whose edge placement reads it");
    assert_eq!(
        row.from, "edges::WORD_PAD",
        "a row must name the constant its rule reads"
    );
    assert_eq!(row.spelled, "0.08");
    assert_eq!(row.spelled.parse::<f64>().unwrap(), 0.08);

    assert_eq!(params::family("P.eng.wordPadSeconds"), params::Family::Eng);

    // Exactly one row for it across all five lists.
    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.wordPadSeconds")
            .count(),
        1,
        "P.eng.wordPadSeconds catalogued more than once"
    );
}

/// With no envelope there is nothing else to ask, so the pad is the whole answer.
#[test]
fn p_eng_wordpadseconds_s2_the_start_opens_past_the_word_that_stays() {
    let w = word("stays", 1.0, 1.5);
    let (marks, _) = edge::place_edges(
        vec![mark(3.0, 4.0, 0.0, 4.0)],
        std::slice::from_ref(&w),
        none,
        &[],
    );
    assert_eq!(marks[0].s, 1.58, "a pad after the last word that stays");

    // `end_after` follows the sound when the envelope is silent, so the pad shows via `place_edges`, its real caller.
    let e = edges(8.0, &[]);
    assert!(
        e.end_after(&w, 4.0) >= w.e,
        "never short of the word that stays"
    );
    // Clamped to the mark's own second above, and exactly `w.e + WORD_PAD` at the boundary case.
    assert_eq!((w.e + edge::WORD_PAD).min(3.0), 1.58);
}

#[test]
fn p_eng_wordpadseconds_s3_the_end_opens_before_the_word_that_stays() {
    let words = [word("first", 5.0, 5.4)];
    let (marks, _) = edge::place_edges(vec![mark(1.0, 4.0, 5.0, 4.0)], &words, none, &[]);
    assert_eq!(marks[0].to, 4.92, "a pad before the retake's first word");
    assert!(
        marks[0].to < words[0].s,
        "the room sits BEFORE the word, not after it"
    );

    // `start_before` pads only where the fence has width; otherwise it answers the aligner's own time.
    let e = edges(8.0, &[]);
    assert_eq!(
        e.start_before(&words[0], 5.0),
        5.0,
        "no fence width, no pad"
    );
    assert!(
        e.start_before(&words[0], 1.0) <= words[0].s,
        "never into the word that stays"
    );
}

#[test]
fn p_eng_wordpadseconds_s4_a_room_not_a_minimum_and_not_its_neighbours() {
    // A fence with no width never asks the sound: the aligner's own time is all there is, pad included.
    let e = edges(8.0, &[(1.0, 2.0, WORD)]);
    assert_eq!(
        e.end_after(&word("stays", 1.0, 1.5), 1.5),
        1.5,
        "no fence width, no pad"
    );
    assert_eq!(
        e.end_after(&word("stays", 1.0, 1.5), 1.2),
        1.5,
        "not even past the limit"
    );

    // A mark whose start is inside the pad keeps its own second rather than being pushed out to 1.58.
    let w = word("stays", 1.0, 1.5);
    let (marks, _) = edge::place_edges(vec![mark(1.52, 4.0, 0.0, 4.0)], &[w], none, &[]);
    assert_eq!(
        marks[0].s, 1.52,
        "the pad does not override where the mark already sat"
    );

    // A stamp on the retake's first word's start opens the resume to `again - WORD_PAD`; one past it sits beyond
    // a word spoken in between, so the fence holds.
    let words = [word("first", 5.0, 5.4)];
    let (marks, _) = edge::place_edges(vec![mark(1.0, 4.6, 5.0, 4.0)], &words, none, &[]);
    assert_eq!(
        marks[0].to, 4.92,
        "a stamp one pad off keeps the room in front of its word"
    );
    assert_eq!(
        marks[0].to,
        5.0 - edge::WORD_PAD,
        "and that room is exactly P.eng.wordPadSeconds"
    );

    let (marks_far, _) = edge::place_edges(vec![mark(1.0, 4.6, 5.2, 4.0)], &words, none, &[]);
    assert_eq!(
        marks_far[0].to, 4.0,
        "0.2 s off is outside the pad, so nothing moves"
    );

    // With a word spoken between, the fence decides: something was said there.
    let between = [word("in between", 4.9, 4.98), word("first", 5.0, 5.4)];
    let (marks_said, _) = edge::place_edges(vec![mark(1.0, 4.6, 5.08, 4.0)], &between, none, &[]);
    assert_eq!(
        marks_said[0].to, 4.0,
        "something was said between, so the pad does not open"
    );

    // Neighbours: `EDGE_PAD` (0.05) is left after the envelope places an edge; WORD_PAD is used with no envelope.
    assert_eq!(edge::EDGE_PAD, 0.05);
    assert_ne!(
        edge::WORD_PAD,
        edge::EDGE_PAD,
        "no-envelope room is not the post-envelope residue"
    );

    assert_ne!(
        edge::WORD_PAD,
        cut_select::MIN_SECONDS,
        "worth-keeping is not room-left-for-a-word"
    );
    assert_eq!(
        anywhere("P.eng.minPieceSeconds").from,
        "cut_select::MIN_SECONDS"
    );

    assert_eq!(anywhere("P.eng.wordPadSeconds").from, "edges::WORD_PAD");
}
