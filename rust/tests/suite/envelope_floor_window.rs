// §10-parameters · P.eng.envelopeWindowSeconds — the ±4 s searched for a recording's room floor (`Edges::floor`).
// 200 Hz envelope: the window around t = 7.0 is buckets 600..2199, so the 20th percentile is index 320.

use crate::common::params;
use naivepost::edges::{self as edge, Edges};

use crate::common;
use common::{all_rows, anywhere};

const HZ: f64 = 200.0;
const ROOM: u8 = 8;
const WORD: u8 = 200;

fn edges(total: f64, spans: &[(f64, f64, u8)]) -> Edges {
    Edges::new(common::wave(total, spans, HZ, ROOM), 0.0)
}

#[test]
fn p_eng_envelopewindowseconds_s1_the_window_is_4_seconds_and_catalogued_once() {
    assert_eq!((edge::ENVELOPE_WINDOW * HZ) as usize, 800);

    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.envelopeWindowSeconds")
        .expect("the room window must be catalogued for Prepare, whose floor reads it");
    assert_eq!(
        row.from, "edges::ENVELOPE_WINDOW",
        "a row must name the constant its rule reads"
    );
    assert_eq!(row.spelled, "4");
    assert_eq!(row.spelled.parse::<f64>().unwrap(), 4.0);

    assert_eq!(
        params::family("P.eng.envelopeWindowSeconds"),
        params::Family::Eng
    );

    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.envelopeWindowSeconds")
            .count(),
        1,
        "P.eng.envelopeWindowSeconds catalogued more than once"
    );
}

#[test]
fn p_eng_envelopewindowseconds_s2_room_inside_the_window_sets_the_floor() {
    // ROOM occupies [5.0, 7.0): 400 buckets of the window's 1600.
    let e = edges(14.0, &[(0.0, 5.0, WORD), (7.0, 14.0, WORD)]);
    assert_eq!(e.floor(7.0), 24, "room 8 raised to max(3*8, 8+8) = 24");
    assert!(
        e.floor(7.0) > ROOM,
        "the floor sits above raw room so a breath still counts as sound"
    );
    assert!(
        e.floor(7.0) < WORD,
        "and far below the talk level, so speech is not mistaken for room"
    );
}

#[test]
fn p_eng_envelopewindowseconds_s3_room_beyond_the_window_is_not_found() {
    // ROOM [1.0, 3.0) ends at bucket 599; the window starts at 600.
    let out = edges(14.0, &[(0.0, 1.0, WORD), (3.0, 14.0, WORD)]);
    assert_eq!(
        out.floor(7.0),
        u8::MAX,
        "window all talk: max(3*200, 200+8) clamps to 255"
    );

    let inside = edges(14.0, &[(0.0, 5.0, WORD), (7.0, 14.0, WORD)]);
    assert_ne!(
        inside.floor(7.0),
        out.floor(7.0),
        "inside the window it is found, outside it is not"
    );
    assert_eq!(inside.floor(7.0), 24);
}

#[test]
fn p_eng_envelopewindowseconds_s4_the_window_reaches_the_far_side_too() {
    // P.eng.envelopeWindowSeconds: ROOM immediately after the stamp ([7.0, 9.0)) is inside the window.
    let near = edges(14.0, &[(0.0, 7.0, WORD), (9.0, 14.0, WORD)]);
    assert_eq!(
        near.floor(7.0),
        24,
        "room ahead of the stamp is inside the forward half of the window"
    );

    // Room from 11.0 starts at bucket 2200, one past the window's last.
    let far = edges(14.0, &[(0.0, 11.0, WORD)]);
    assert_eq!(
        far.floor(7.0),
        u8::MAX,
        "beyond the forward edge the room is not there to find"
    );
    assert_ne!(
        near.floor(7.0),
        far.floor(7.0),
        "the forward reach is bounded like the backward one"
    );
}

#[test]
fn p_eng_envelopewindowseconds_s5_the_window_clamps_at_the_file_and_is_not_its_neighbours() {
    // A 2 s all-room file clamps the window to 400 buckets and still finds its room.
    assert_eq!(edges(2.0, &[]).floor(1.0), 24);

    // Outside the file there is no envelope: the floor is the ceiling.
    assert_eq!(edges(2.0, &[]).floor(-1.0), u8::MAX);

    assert_eq!(edge::EDGE_REACH, 0.8);
    assert_eq!(edge::LATE_STAMP, 0.6);
    assert_eq!(edge::TROUGH_REACH, 0.4);

    assert_ne!(
        edge::ENVELOPE_WINDOW,
        edge::EDGE_REACH,
        "where the room is measured is not how far an edge moves"
    );
    assert_ne!(
        edge::ENVELOPE_WINDOW,
        edge::LATE_STAMP,
        "the room window is not the stamp-lateness bound"
    );
    assert_ne!(
        edge::ENVELOPE_WINDOW,
        edge::TROUGH_REACH,
        "the room window is not the in-fence trough reach"
    );
    const {
        assert!(
            edge::ENVELOPE_WINDOW > edge::EDGE_REACH * 4.0,
            "the room window is five times the walk's reach: room needs a stretch, an edge does not"
        )
    };

    assert_eq!(
        anywhere("P.eng.envelopeWindowSeconds").from,
        "edges::ENVELOPE_WINDOW"
    );
}
