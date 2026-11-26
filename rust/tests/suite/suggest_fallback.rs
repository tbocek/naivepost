//! P.eng.suggestFallbackSegments (10-parameters): the progress denominator for a suggest reply whose segments
//! have no readable end, read by [`naivepost::cut_suggest`].

use crate::common::params::{self, Family};
use naivepost::cut_suggest::{self as suggest};

/// The fraction N moments out of the fallback denominator reads as.
fn expected(moments: usize) -> f64 {
    moments as f64 / suggest::SUGGEST_FALLBACK_SEGMENTS as f64
}

#[test]
fn p_eng_suggestfallbacksegments_s1_twenty_and_an_engineering_value() {
    assert_eq!(suggest::SUGGEST_FALLBACK_SEGMENTS, 20);
    assert_eq!(
        params::family("P.eng.suggestFallbackSegments"),
        Family::Eng,
        "an engineering constant, not a per-project policy"
    );
}

#[test]
fn p_eng_suggestfallbacksegments_s2_the_denominator_is_what_divides() {
    // Computed from the constant, so moving 20 moves the expectation.
    assert_eq!(suggest::fallback_fraction(10), expected(10));
    assert_eq!(suggest::fallback_fraction(10), 0.5);
    assert_eq!(
        suggest::fallback_fraction(suggest::SUGGEST_FALLBACK_SEGMENTS),
        1.0
    );
    assert_eq!(suggest::fallback_fraction(5), expected(5));
}

#[test]
fn p_eng_suggestfallbacksegments_s3_never_reads_zero() {
    // suggest.progressFloorSeconds, the same floor the placed progress uses.
    assert_eq!(
        suggest::fallback_fraction(0),
        suggest::PROGRESS_FLOOR_SECONDS
    );
    assert!(
        suggest::fallback_fraction(0) > 0.0,
        "a bar at 0 looks like no run at all"
    );
    let raw = expected(0);
    assert!(raw < suggest::PROGRESS_FLOOR_SECONDS);
    assert!(suggest::fallback_fraction(1) >= suggest::PROGRESS_FLOOR_SECONDS);
}

#[test]
fn p_eng_suggestfallbacksegments_s4_a_full_bar_not_five() {
    assert_eq!(
        suggest::fallback_fraction(suggest::SUGGEST_FALLBACK_SEGMENTS),
        1.0
    );
    assert_eq!(suggest::fallback_fraction(100), 1.0);
    assert_eq!(
        suggest::fallback_fraction(usize::MAX / 2),
        1.0,
        "no overflow past the ceiling either"
    );
    for moments in 0..=40usize {
        let fraction = suggest::fallback_fraction(moments);
        assert!(
            (suggest::PROGRESS_FLOOR_SECONDS..=1.0).contains(&fraction),
            "{moments} moments gave {fraction}"
        );
    }
}

#[test]
fn p_eng_suggestfallbacksegments_s5_position_wins_over_the_count() {
    assert_eq!(suggest::progress_fraction(1, 60.0, 300.0), 60.0 / 300.0);
    assert_eq!(suggest::progress_fraction(99, 150.0, 300.0), 0.5);
    assert_eq!(
        suggest::progress_fraction(10, 0.0, 0.0),
        suggest::fallback_fraction(10)
    );
    assert_eq!(
        suggest::progress_fraction(5, 0.0, 300.0),
        suggest::fallback_fraction(5),
        "a span with nowhere reached is still no position"
    );
    assert_eq!(
        suggest::progress_fraction(3, 120.0, 0.0),
        suggest::fallback_fraction(3),
        "a zero-length session gives no fraction of anything"
    );
    assert_eq!(
        suggest::progress_fraction(0, 0.0, 0.0),
        suggest::PROGRESS_FLOOR_SECONDS
    );
}

#[test]
fn p_eng_suggestfallbacksegments_s6_no_row_lives_with_the_rule_instead() {
    const ID: &str = "P.eng.suggestFallbackSegments";
    // find answers Prepare's rows; scan all five sections.
    assert!(params::find(ID).is_none());
    for section in [
        params::prepare(),
        params::cut(),
        params::effects(),
        crate::common::params_narrate::rows(),
        params::produce(),
    ] {
        assert_eq!(
            section.iter().filter(|row| row.id == ID).count(),
            0,
            "{ID} would have a row; §05#6 names no fallback denominator and \
             cut_parameters_used.rs pins that list"
        );
    }
    // The value lives with the rule that reads it, like P.machine.seamRetries and P.policy.narratorSlots.
    assert_eq!(suggest::SUGGEST_FALLBACK_SEGMENTS, 20);
    assert!(params::cut()
        .iter()
        .any(|row| row.id == "P.eng.preloadLeadSeconds"));
}
