// §10-parameters · P.eng.repeatSkip — how many words one repeat may step over (3) in
// `retakes::repeated_tail_match`; a skip spends a word on both sides.

use crate::common::params;
use naivepost::retakes::{self, REPEAT_SKIP};

use crate::common;
use common::all_rows;

/// Twenty words the matcher cannot confuse (no shared 3-byte start, never one edit apart).
const TAKE: [&str; 20] = [
    "apple", "bridge", "candle", "dolphin", "engine", "forest", "guitar", "harbor", "island",
    "jacket", "kettle", "lantern", "mirror", "needle", "orange", "pencil", "quarry", "rocket",
    "saddle", "timber",
];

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

/// S3: 16 of 20 words still clear the share, but the fourth step-over ends the run first.
#[test]
fn p_eng_repeatskip_s3_a_fourth_step_over_is_refused() {
    let attempt = heard_as(1..5, &["zebra", "yogurt", "walrus", "velvet"]);
    let later = heard_as(1..5, &["umbrella", "tornado", "sunset", "raven"]);
    const { assert!(16.0 / 20.0 >= retakes::REPEAT_SHARE) };
    assert_eq!(retakes::repeated_tail_match(&attempt, &later), None);
}

#[test]
fn p_eng_repeatskip_s4_nothing_to_match_finds_nothing() {
    let some = heard_as(0..0, &[]);
    assert_eq!(retakes::repeated_tail_match(&[], &some), None);
    assert_eq!(retakes::repeated_tail_match(&some, &[]), None);
}
