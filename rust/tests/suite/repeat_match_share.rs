// §10-parameters · P.eng.repeatShare — the share of an attempt's words that must recur for a repeat (0.7), applied
// as `ceil(share × words)` by `retakes::repeated_tail_match`.

use crate::common::params;
use naivepost::retakes::{self, REPEAT_SHARE};

use crate::common;
use common::{all_rows, anywhere};

/// Twenty words the matcher cannot confuse (no shared 3-byte start, never one edit apart).
const TAKE: [&str; 20] = [
    "apple", "bridge", "candle", "dolphin", "engine", "forest", "guitar", "harbor", "island",
    "jacket", "kettle", "lantern", "mirror", "needle", "orange", "pencil", "quarry", "rocket",
    "saddle", "timber",
];

fn first(n: usize) -> Vec<String> {
    TAKE[..n].iter().map(|word| word.to_string()).collect()
}

#[test]
fn p_eng_repeatshare_s1_the_share_is_0_7_and_catalogued_once() {
    assert_eq!(REPEAT_SHARE, 0.7);
    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.repeatShare")
        .expect("the share bound must be catalogued for Prepare, whose retake pass reads it");
    assert_eq!(
        row.from, "retakes::REPEAT_SHARE",
        "a row must name the constant its rule reads"
    );
    assert_eq!(row.spelled, "0.7");
    assert_eq!(params::family("P.eng.repeatShare"), params::Family::Eng);
    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.repeatShare")
            .count(),
        1,
        "P.eng.repeatShare catalogued more than once"
    );
}

/// S2: the bar is inclusive (`ceil(0.7 × 10) == 7`).
#[test]
fn p_eng_repeatshare_s2_seven_of_ten_meets_the_bar_exactly() {
    assert_eq!(retakes::repeated_tail_match(&first(10), &first(7)), Some(0));
    assert_eq!(
        retakes::repeated_tail_match(&first(10), &first(6)),
        None,
        "six of ten is under the bar"
    );
}

#[test]
fn p_eng_repeatshare_s3_four_of_five_passes_and_three_does_not() {
    assert_eq!(retakes::repeated_tail_match(&first(5), &first(4)), Some(0));
    assert_eq!(retakes::repeated_tail_match(&first(5), &first(3)), None);
}

/// S4: a three-word attempt must be found whole (`ceil(0.7 × 3) = 3`).
#[test]
fn p_eng_repeatshare_s4_short_tails_are_stricter_and_the_neighbours_stay_distinct() {
    assert_eq!(
        retakes::repeated_tail_match(&first(3), &first(2)),
        None,
        "two of three cannot reach 3"
    );
    assert_eq!(
        retakes::repeated_tail_match(&first(3), &first(3)),
        Some(0),
        "found whole, a three-word attempt clears its own bar"
    );
    let share_row = anywhere("P.eng.repeatShare");
    let skip_row = anywhere("P.eng.repeatSkip");
    assert_ne!(
        share_row.from, skip_row.from,
        "two bounds, two homes — neither borrows the other's constant"
    );
}
