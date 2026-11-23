// §10-parameters · P.eng.repeatSkip — how many words may be stepped over inside one repeat (3; prototype
// `repeatSkip`, go/retake.go), asked of the matcher the retake pass trims a mark with
// (`retakes::repeated_tail_match`). A skip spends a word on both sides: a misheard word in the attempt and its
// counterpart in the later take are passed together.

use crate::common::params;
use naivepost::retakes::{self, REPEAT_SKIP};

use crate::common;
use common::all_rows;

/// Twenty words no two of which the matcher could take for each other (no shared 3-byte start, never one edit
/// apart), so only the positions a fixture lines up can match.
const TAKE: [&str; 20] = [
    "apple", "bridge", "candle", "dolphin", "engine", "forest", "guitar", "harbor", "island",
    "jacket", "kettle", "lantern", "mirror", "needle", "orange", "pencil", "quarry", "rocket",
    "saddle", "timber",
];

/// The take with the words at `at` heard as `heard` instead.
fn heard_as(at: std::ops::Range<usize>, heard: &[&str]) -> Vec<String> {
    TAKE.iter()
        .enumerate()
        .map(|(n, word)| {
            if at.contains(&n) {
                heard[n - at.start].to_string()
            } else {
                word.to_string()
            }
        })
        .collect()
}

/// S1: `P.eng.repeatSkip` = 3, held by `retakes::REPEAT_SKIP`, catalogued once under the family §10 files it in.
#[test]
fn p_eng_repeatskip_s1_the_skip_is_3_and_catalogued_once() {
    assert_eq!(REPEAT_SKIP, 3);
    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.repeatSkip")
        .expect("the skip bound must be catalogued for Prepare, whose retake pass reads it");
    assert_eq!(
        row.from, "retakes::REPEAT_SKIP",
        "a row must name the constant its rule reads"
    );
    assert_eq!(row.spelled, "3");
    assert_eq!(params::family("P.eng.repeatSkip"), params::Family::Eng);
    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.repeatSkip")
            .count(),
        1,
        "P.eng.repeatSkip catalogued more than once"
    );
}

/// S2: three misheard words are stepped over, and the repeat is still found where it starts.
#[test]
fn p_eng_repeatskip_s2_three_words_of_step_over_are_allowed() {
    let attempt = heard_as(1..4, &["zebra", "yogurt", "walrus"]);
    let later = heard_as(1..4, &["umbrella", "tornado", "sunset"]);
    assert_eq!(
        retakes::repeated_tail_match(&attempt, &later),
        Some(0),
        "three words heard differently do not lose the repeat"
    );
}

/// S3/S4: a fourth one ends the run, and it is the skip that refuses, not the share: 16 of 20 words still match
/// (0.8, over the 0.7 bar), but the run stops at the fourth step-over before it reaches them.
#[test]
fn p_eng_repeatskip_s3_a_fourth_step_over_is_refused() {
    let attempt = heard_as(1..5, &["zebra", "yogurt", "walrus", "velvet"]);
    let later = heard_as(1..5, &["umbrella", "tornado", "sunset", "raven"]);
    // The share alone would accept it.
    const { assert!(16.0 / 20.0 >= retakes::REPEAT_SHARE) };
    assert_eq!(retakes::repeated_tail_match(&attempt, &later), None);
}

/// The guard clause: an empty attempt or an empty later take finds nothing, without walking anything.
#[test]
fn p_eng_repeatskip_s4_nothing_to_match_finds_nothing() {
    let some = heard_as(0..0, &[]);
    assert_eq!(retakes::repeated_tail_match(&[], &some), None);
    assert_eq!(retakes::repeated_tail_match(&some, &[]), None);
}
