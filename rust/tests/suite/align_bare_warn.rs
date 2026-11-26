//! §10-parameters · P.eng.alignBareWarnSeconds (10 s): voiced audio under no word before a warning, ANDed with the
//! share `align::BARE_SHARE`. A misaligned transcript shows only as voiced audio with nothing over it.

use crate::common::params;
use naivepost::align;

use crate::common;
use common::all_rows;

/// Read through a call so clippy's `assertions_on_constants` does not fold the compare.
fn bare_share() -> f64 {
    align::BARE_SHARE
}
fn floor_seconds() -> f64 {
    align::BARE_WARN
}
fn pad() -> f64 {
    align::PAD
}
fn window() -> f64 {
    align::WINDOW
}

#[test]
fn p_eng_alignbarewarnseconds_s1_the_floor_is_10_and_catalogued_once() {
    assert_eq!(align::BARE_WARN, 10.0);

    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.alignBareWarnSeconds")
        .expect("the bare-audio floor must be catalogued for Prepare, whose align pass reads it");
    assert_eq!(
        row.from, "align::BARE_WARN",
        "a row must name the constant its rule reads"
    );
    assert_eq!(row.spelled, "10");
    assert_eq!(row.spelled.parse::<f64>().unwrap(), 10.0);

    assert_eq!(
        params::family("P.eng.alignBareWarnSeconds"),
        params::Family::Eng,
        "§10 files it among the engineering constants"
    );

    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.alignBareWarnSeconds")
            .count(),
        1,
        "P.eng.alignBareWarnSeconds catalogued more than once"
    );
}

#[test]
fn p_eng_alignbarewarnseconds_s2_the_floor_is_inclusive_at_ten_seconds() {
    assert!(align::bare_warns(10.0, 100.0), "exactly the floor warns");

    // 9.99 passes the share (>= 8.0), so what refuses is this floor.
    assert!(
        !align::bare_warns(9.99, 100.0),
        "under the floor stays quiet even with the share satisfied"
    );
    assert!(
        9.99 >= bare_share() * 100.0,
        "the share condition alone would have passed -- the floor is what stopped it"
    );

    assert!(!align::bare_warns(0.0, 100.0), "nothing bare never warns");
}

#[test]
fn p_eng_alignbarewarnseconds_s3_clearing_the_floor_is_not_enough_without_the_share() {
    // Thirty bare of a thousand spoken clears the floor but not 0.08 * 1000 = 80.
    assert!(
        !align::bare_warns(30.0, 1000.0),
        "thirty of a thousand is three percent -- rounding, not an error"
    );
    assert!(
        align::bare_warns(80.0, 1000.0),
        "eight percent of a long session warns"
    );
    assert!(
        30.0 >= floor_seconds() && 80.0 >= floor_seconds(),
        "both clear the absolute floor"
    );
    assert!(
        30.0 < bare_share() * 1000.0 && 80.0 >= bare_share() * 1000.0,
        "and only the second clears the share"
    );

    assert_eq!(align::BARE_SHARE, 0.08);
}

#[test]
fn p_eng_alignbarewarnseconds_s4_zero_spoken_never_warns_and_small_clips_bind_on_the_floor() {
    // `spoken > 0.0` is tested first: an empty transcript cannot be judged misaligned.
    assert!(
        !align::bare_warns(50.0, 0.0),
        "nothing spoken raises no warning"
    );
    assert!(
        !align::bare_warns(10.0, 0.0),
        "not even at exactly the floor"
    );

    // Ten bare of twelve spoken warns (10 >= 10 and 10 >= 0.96).
    assert!(
        align::bare_warns(10.0, 12.0),
        "ten bare of twelve spoken is a real error"
    );

    // Nine bare of ten clears the share (9 >= 0.8) but not the floor.
    assert!(
        !align::bare_warns(9.0, 10.0),
        "nine of ten clears the share but not the floor"
    );
    assert!(
        9.0 >= bare_share() * 10.0,
        "the share alone would have warned -- the floor kept it quiet"
    );
    assert_ne!(
        align::bare_warns(10.0, 12.0),
        align::bare_warns(9.0, 10.0),
        "one second of bare audio decides it, through this constant"
    );
}

#[test]
fn p_eng_alignbarewarnseconds_s5_neighbours_by_home_not_by_number() {
    // A proportion and a duration, ANDed, never multiplied into one threshold.
    assert!(floor_seconds() > bare_share(), "seconds dwarf the share");
    assert!(
        align::bare_warns(10.0, 10.0),
        "all of the spoken audio bare: both tests pass independently"
    );
    assert!(
        floor_seconds() * bare_share() < floor_seconds(),
        "their product is not the threshold -- the two are checked separately"
    );

    assert_eq!(align::PAD, 0.25);
    assert_eq!(align::WINDOW, 60.0);
    assert!(
        pad() < floor_seconds() && floor_seconds() < window(),
        "the floor sits between the pad and the window, doing neither of their jobs"
    );
    assert_eq!(
        params::find("P.eng.alignSoundPadSeconds").map(|r| r.from),
        Some("align::PAD"),
        "the pad's row names the pad"
    );
    assert_eq!(
        params::find("P.machine.alignChunkMaxSeconds").map(|r| r.from),
        Some("align::WINDOW"),
        "the window's row names the window"
    );
    assert_eq!(
        params::find("P.eng.alignBareWarnSeconds").map(|r| r.from),
        Some("align::BARE_WARN"),
        "and this floor's row names the floor"
    );

    // The warning reports the same number the floor decided on.
    let text = align::bare_warning(10.0, 100.0);
    assert!(text.starts_with("!!! align: "), "{text}");
    assert!(
        text.contains("10 s"),
        "the floor's number appears in the message: {text}"
    );
    assert!(
        text.contains("100 s"),
        "and so does the spoken total: {text}"
    );
    assert!(
        text.contains("no word over it"),
        "and what it means: {text}"
    );
}
