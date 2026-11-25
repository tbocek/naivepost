//! §10-parameters · P.eng.sepLopsidedDB = 10 dB: a stem this much quieter than the mix earns a note on the
//! loudness line so the user can discard it by hand; both stems stay on disk.

use crate::common::params;
use naivepost::asr;
use naivepost::separate;

use crate::common;
use common::all_rows;

#[test]
fn p_eng_seplopsideddb_s1_the_threshold_is_10_and_catalogued_once() {
    assert_eq!(separate::LOPSIDED_DB, 10.0);

    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.sepLopsidedDB")
        .expect("the lop-sided split threshold must be catalogued for Prepare, whose split pass reads it");
    assert_eq!(
        row.from, "separate::LOPSIDED_DB",
        "a row must name the constant its rule reads (the prototype called it sepLopsidedDB)"
    );
    // num() takes the integer branch for a whole value, which is how §10 spells this one: "10".
    assert_eq!(row.spelled, "10");
    assert_eq!(row.spelled.parse::<f64>().unwrap(), 10.0);

    assert_eq!(
        params::family("P.eng.sepLopsidedDB"),
        params::Family::Eng,
        "§10 files it among the engineering constants"
    );

    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.sepLopsidedDB")
            .count(),
        1,
        "P.eng.sepLopsidedDB catalogued more than once"
    );
}

#[test]
fn p_eng_seplopsideddb_s2_the_threshold_is_inclusive_at_exactly_ten_decibels() {
    // A gap of exactly LOPSIDED_DB warns: the guard says nothing only for `gap < LOPSIDED_DB`.
    assert_eq!(
        (-20.0f64) - (-30.0f64),
        separate::LOPSIDED_DB,
        "the fixture sits exactly on the boundary"
    );
    assert!(
        separate::lopsided("-20.0 dB", "-30.0 dB").is_some(),
        "exactly ten decibels down earns the note"
    );

    assert!(
        separate::lopsided("-20.0 dB", "-29.9 dB").is_none(),
        "9.9 dB is a normal split"
    );
    const {
        assert!(
            (-20.0f64) - (-29.9f64) < separate::LOPSIDED_DB,
            "and the arithmetic shows why it falls short"
        )
    };

    assert!(
        separate::lopsided("-20.0 dB", "-45.0 dB").is_some(),
        "25 dB down still warns"
    );
}

#[test]
fn p_eng_seplopsideddb_s3_only_a_quieter_rest_counts_and_the_gap_is_what_gets_said() {
    assert!(
        separate::lopsided("-30.0 dB", "-20.0 dB").is_none(),
        "a louder rest never triggers the note"
    );
    assert!(
        separate::lopsided("-20.0 dB", "-20.0 dB").is_none(),
        "an even split says nothing"
    );

    // The note quotes the measured 13 dB, not the 10 dB threshold that decided it.
    let note = separate::lopsided("-20.0 dB", "-33.0 dB").expect("13 dB down is worth saying");
    assert!(
        note.contains("13 dB under the mix"),
        "the measured gap is quoted: {note}"
    );
    assert!(
        !note.contains("10 dB"),
        "the deciding threshold is not printed: {note}"
    );
    assert!(
        note.contains("voice half"),
        "the remedy names the other half: {note}"
    );
    assert!(
        note.contains("half named for the room has little in it"),
        "and says what went wrong: {note}"
    );

    let deeper = separate::lopsided("-20.0 dB", "-40.0 dB").expect("20 dB down");
    assert!(
        deeper.contains("20 dB under the mix"),
        "a deeper gap reports 20: {deeper}"
    );
    assert!(
        !deeper.contains("13 dB"),
        "and not the previous fixture's number: {deeper}"
    );
}

#[test]
fn p_eng_seplopsideddb_s4_an_unmeasurable_level_never_reaches_the_threshold() {
    // A missing number is not evidence: the parse bails before any comparison.
    assert!(
        separate::lopsided("", "-31.0 dB").is_none(),
        "no mix level says nothing"
    );
    assert!(
        separate::lopsided("-20.0 dB", "n/a").is_none(),
        "no rest level says nothing"
    );
    assert!(
        separate::lopsided("", "").is_none(),
        "neither level says nothing"
    );
    assert!(
        separate::lopsided("quiet", "silent").is_none(),
        "words where numbers belong are not a measurement"
    );

    assert!(separate::lopsided("-20.0 dB", "n/a").is_none());
    assert!(
        separate::lopsided("n/a", "-20.0 dB").is_none(),
        "either side unparseable gives the same answer"
    );

    // Some volumedetect spellings carry a trailing percent: "-20.0%" parses as -20.0.
    let percent = separate::lopsided("-20.0%", "-35.0%").expect("percent spellings parse");
    assert!(
        percent.contains("15 dB under the mix"),
        "15 dB from the percent pair: {percent}"
    );
    assert!(
        separate::lopsided("-20.0%", "-25.0%").is_none(),
        "5 dB in percent spelling is still a normal split"
    );
}

#[test]
fn p_eng_seplopsideddb_s5_wiring_and_neighbours_by_home_not_by_number() {
    // The note is appended only when the gap crosses: gap 10 here.
    let crossed = separate::loudness_report("lecture.mkv", "-20.0 dB", "-21.0 dB", "-30.0 dB");
    assert!(
        crossed.ends_with("cut from the original instead of the split."),
        "the remedy closes the report: {crossed}"
    );
    assert!(
        crossed.starts_with(">>> [lecture.mkv] the mix averaged -20.0 dB"),
        "{crossed}"
    );

    // Gap 5: the plain log line and nothing more.
    let base = separate::loudness_log("lecture.mkv", "-20.0 dB", "-21.0 dB", "-25.0 dB");
    let plain = separate::loudness_report("lecture.mkv", "-20.0 dB", "-21.0 dB", "-25.0 dB");
    assert_eq!(
        plain, base,
        "under the threshold the report is just the log line"
    );
    assert!(!plain.contains("lop"), "no warning smuggled in: {plain}");

    let chunk =
        params::find("P.machine.sepChunkMaxSeconds").expect("sepChunkMaxSeconds is catalogued");
    assert_eq!(chunk.from, "separate::CHUNK_MAX_SECONDS");
    assert_eq!(chunk.spelled, "300");
    let lopsided_row = params::find("P.eng.sepLopsidedDB").expect("sepLopsidedDB is catalogued");
    assert_ne!(
        lopsided_row.from, chunk.from,
        "a chunk size and a loudness threshold are different rules"
    );
    assert_eq!(separate::CHUNK_MAX_SECONDS, 300.0);

    // separate::SEEK_WINDOW has no §10 row of its own, so only its value is checked.
    assert_eq!(separate::SEEK_WINDOW, 20.0);
    const {
        assert!(
            separate::SEEK_WINDOW > separate::LOPSIDED_DB,
            "ordering only; SEEK_WINDOW has no catalogue row"
        )
    };

    // asr::QUIET_DB is an absolute silence level; this constant is a relative gap between two stems.
    let quiet =
        params::find("P.machine.silenceThresholdDB").expect("silenceThresholdDB is catalogued");
    assert_eq!(quiet.from, "asr::QUIET_DB");
    const {
        assert!(
            asr::QUIET_DB < 0.0,
            "the silence threshold is an absolute level below zero"
        )
    };
    const {
        assert!(
            separate::LOPSIDED_DB > 0.0,
            "this one is a positive difference between two measurements"
        )
    };
    assert_ne!(
        lopsided_row.from, quiet.from,
        "distinct homes for distinct rules"
    );

    // Both stems under the silence threshold, yet only 5 dB apart: no note.
    const {
        assert!(
            asr::QUIET_DB == -35.0,
            "both fixtures here are at or under the silence level"
        )
    };
    assert!(
        separate::lopsided("-40.0 dB", "-35.0 dB").is_none(),
        "two silent-ish stems 5 dB apart are not lop-sided"
    );
    assert!(
        separate::lopsided("-35.0 dB", "-40.0 dB").is_none(),
        "direction matters too"
    );
}
