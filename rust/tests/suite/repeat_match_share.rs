// §10-parameters · P.eng.repeatShare — the share of the attempt's words that has to turn up again for a repeat
// (0.7; prototype go/retake.go), asked of the matcher the retake pass trims a mark with
// (`retakes::repeated_tail_match`). It is applied as `ceil(share × words)`, so a word never counts in halves and a
// short attempt clears a stricter bar than the stated 0.7.

use crate::common::params;
use naivepost::retakes::{self, REPEAT_SHARE};

use crate::common;
use common::{all_rows, anywhere};

/// Twenty words no two of which the matcher could take for each other (no shared 3-byte start, never one edit
/// apart), so only what a fixture lines up can match.
const TAKE: [&str; 20] = [
    "apple", "bridge", "candle", "dolphin", "engine", "forest", "guitar", "harbor", "island",
    "jacket", "kettle", "lantern", "mirror", "needle", "orange", "pencil", "quarry", "rocket",
    "saddle", "timber",
];

fn first(n: usize) -> Vec<String> {
    TAKE[..n].iter().map(|word| word.to_string()).collect()
}

/// S1: `P.eng.repeatShare` = 0.7, held by `retakes::REPEAT_SHARE`, catalogued once.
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

/// S2: seven of ten sits on the bar, and the bar is inclusive (`ceil(0.7 × 10) == 7`); six of ten is under it.
#[test]
fn p_eng_repeatshare_s2_seven_of_ten_meets_the_bar_exactly() {
    assert_eq!(retakes::repeated_tail_match(&first(10), &first(7)), Some(0));
    assert_eq!(
        retakes::repeated_tail_match(&first(10), &first(6)),
        None,
        "six of ten is under the bar"
    );
}

/// S3: a five-word attempt needs `ceil(0.7 × 5) = 4`: four pass, three do not.
#[test]
fn p_eng_repeatshare_s3_four_of_five_passes_and_three_does_not() {
    assert_eq!(retakes::repeated_tail_match(&first(5), &first(4)), Some(0));
    assert_eq!(retakes::repeated_tail_match(&first(5), &first(3)), None);
}

/// S4: a three-word attempt must be found whole (`ceil(0.7 × 3) = 3`), and the share and the skip keep homes of
/// their own.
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
