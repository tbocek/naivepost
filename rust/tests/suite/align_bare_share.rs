//! §10-parameters · P.eng.alignBareShare (0.08): the share of voiced audio under no word before a warning, ANDed
//! with the seconds floor `align::BARE_WARN`, so a long session's rounding stays quiet.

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
fn seek() -> f64 {
    align::CUT_SEEK
}
fn window() -> f64 {
    align::WINDOW
}

#[test]
fn p_eng_alignbareshare_s1_the_share_is_008_and_catalogued_once() {
    assert_eq!(align::BARE_SHARE, 0.08);

    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.alignBareShare")
        .expect("the bare-audio share must be catalogued for Prepare, whose align pass reads it");
    assert_eq!(
        row.from, "align::BARE_SHARE",
        "a row must name the constant its rule reads"
    );
    assert_eq!(row.spelled, "0.08");
    assert_eq!(row.spelled.parse::<f64>().unwrap(), 0.08);

    assert_eq!(
        params::family("P.eng.alignBareShare"),
        params::Family::Eng,
        "§10 files it among the engineering constants"
    );

    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.alignBareShare")
            .count(),
        1,
        "P.eng.alignBareShare catalogued more than once"
    );
}

/// S2: inclusive: 125 s of speech asks exactly the 10 s floor, and one more second lifts the ask past ten.
#[test]
fn p_eng_alignbareshare_s2_the_share_lands_exactly_on_the_floor_at_125_seconds() {
    // 0.08 * 125.0 = 10.0 exactly, so ten bare seconds meet both and the inclusive `>=` lets them through.
    assert_eq!(
        align::BARE_SHARE * 125.0,
        10.0,
        "the share meets the floor exactly at 125 s"
    );
    assert!(
        align::bare_warns(10.0, 125.0),
        "ten bare of one hundred twenty-five spoken warns"
    );

    // 126 s asks 10.08; the seconds floor is still cleared, so this constant alone refuses.
    assert!(
        !align::bare_warns(10.0, 126.0),
        "one more second of speech lifts the share's ask above the bare total"
    );
    let ask_126 = bare_share() * 126.0;
    assert!(
        ask_126 > 10.0,
        "the share now asks for more than ten seconds: {ask_126}"
    );
    let floor = floor_seconds();
    assert!(
        10.0 >= floor,
        "and the absolute floor is still satisfied -- the share is what stopped it"
    );
}

#[test]
fn p_eng_alignbareshare_s3_doubling_the_session_doubles_the_bare_audio_required() {
    assert!(
        align::bare_warns(20.0, 250.0),
        "twenty of 250 is eight percent"
    );
    assert!(
        !align::bare_warns(20.0, 251.0),
        "251 s of speech asks for 20.08"
    );
    let ask_251 = bare_share() * 251.0;
    assert!(ask_251 > 20.0, "the ask grew with the session: {ask_251}");

    assert!(
        align::bare_warns(40.0, 500.0),
        "forty of 500 is eight percent too"
    );
    assert!(!align::bare_warns(40.0, 501.0), "and 501 s asks for 40.08");

    // Twice the speech needs twice the bare seconds before anything is said.
    assert_eq!(
        align::BARE_SHARE * 500.0,
        2.0 * (align::BARE_SHARE * 250.0),
        "double the speech, double the ask"
    );
}

#[test]
fn p_eng_alignbareshare_s4_neither_half_of_the_rule_warns_alone() {
    // Eight of a hundred passes the share but not the absolute floor.
    let ask_100 = bare_share() * 100.0;
    assert!(8.0 >= ask_100, "the share condition alone is satisfied");
    assert!(8.0 < floor_seconds(), "and the seconds floor is not");
    assert!(!align::bare_warns(8.0, 100.0), "so the AND refuses");

    // Thirty of a thousand clears the floor but is only three percent.
    assert!(30.0 >= floor_seconds(), "the floor is cleared here");
    assert!(30.0 < bare_share() * 1000.0, "the share is not");
    assert!(!align::bare_warns(30.0, 1000.0), "so the AND refuses again");

    assert!(
        align::bare_warns(20.0, 250.0),
        "both halves satisfied warns"
    );
    assert_ne!(
        align::bare_warns(20.0, 250.0),
        align::bare_warns(8.0, 100.0),
        "same rule, one half missing, different answer"
    );

    // With no speech the share's product is zero, so `spoken > 0.0` is what refuses.
    assert_eq!(
        align::BARE_SHARE * 0.0,
        0.0,
        "the share would let anything pass against no speech"
    );
    assert!(
        !align::bare_warns(1.0, 0.0),
        "the guard is what stops it, not the share"
    );
}

#[test]
fn p_eng_alignbareshare_s5_neighbours_by_home_not_by_number() {
    let warn =
        params::find("P.eng.alignBareWarnSeconds").expect("alignBareWarnSeconds is catalogued");
    let share = params::find("P.eng.alignBareShare").expect("alignBareShare is catalogued");
    assert_eq!(warn.from, "align::BARE_WARN");
    assert_eq!(share.from, "align::BARE_SHARE");
    assert_ne!(warn.from, share.from, "two constants, two homes");
    assert_eq!(warn.spelled, "10");
    assert_eq!(share.spelled, "0.08");
    let seconds = floor_seconds();
    let ratio = bare_share();
    assert!(seconds > ratio, "seconds dwarf a dimensionless proportion");

    // `align::PAD` is also sub-1, but it is seconds, for the pad rule.
    assert_eq!(align::PAD, 0.25);
    assert!(pad() > bare_share(), "both small, different kinds");
    let pad_hundred = pad() * 100.0;
    let share_hundred = bare_share() * 100.0;
    assert!(
        pad_hundred != share_hundred,
        "swapping them would change every threshold the share decides"
    );
    assert_eq!(
        params::find("P.eng.alignSoundPadSeconds").map(|r| r.from),
        Some("align::PAD"),
        "the pad's row points at the pad"
    );

    // `CUT_SEEK` and `WINDOW` share no computation with this constant.
    assert_eq!(align::CUT_SEEK, 4.0);
    assert_eq!(align::WINDOW, 60.0);
    assert!(seek() < floor_seconds(), "ordering only");
    assert!(floor_seconds() < window(), "ordering only");

    // The log reports the measured seconds, never the ratio.
    let text = align::bare_warning(12.0, 100.0);
    assert!(text.starts_with("!!! align: "), "{text}");
    assert!(text.contains("12 s"), "the bare total is reported: {text}");
    assert!(text.contains("100 s"), "and the spoken total: {text}");
    assert!(
        !text.contains("0.08"),
        "the deciding ratio is not printed: {text}"
    );
}
