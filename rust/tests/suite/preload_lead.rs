//! P.eng.preloadLeadSeconds (§10, value 3, tolerance 0.01 s): how far ahead [`naivepost::preview`] opens the
//! next clip, so a jump is a swap of the player's spare pipeline rather than a reload.

use crate::common::params::{self, Family};
use naivepost::preview;

use crate::common;

const RUNS: &[(f64, f64)] = &[(0.0, 10.0), (12.0, 20.0)];

#[test]
fn p_eng_preloadleadseconds_s1_three_seconds_a_hundredth_of_slack() {
    common::pin_private_cwd();
    assert_eq!(preview::PRELOAD_LEAD_SECONDS, 3.0);
    assert_eq!(preview::PRELOAD_TOLERANCE_SECONDS, 0.01);
    assert_eq!(params::family("P.eng.preloadLeadSeconds"), Family::Eng);
}

#[test]
fn p_eng_preloadleadseconds_s2_inside_the_lead_it_opens() {
    common::pin_private_cwd();
    assert_eq!(preview::preload_target(RUNS, 9.0), Some(12.0));
    // Inclusive, and measured to the jump (the run's end at 10).
    let lead = preview::PRELOAD_LEAD_SECONDS;
    assert_eq!(preview::preload_target(RUNS, 10.0 - lead), Some(12.0));
    assert_eq!(10.0 - (10.0 - lead), lead);
    // Measured to the jump, not the target: a hole longer than the lead still gets its spare.
    let long_hole: &[(f64, f64)] = &[(0.0, 10.0), (16.0, 20.0)];
    assert_eq!(preview::preload_target(long_hole, 8.0), Some(16.0));
    assert_eq!(preview::preload_target(long_hole, 6.0), None);
}

#[test]
fn p_eng_preloadleadseconds_s3_past_the_lead_it_waits() {
    common::pin_private_cwd();
    // Four seconds to the jump (the run ends at 10): too far.
    assert_eq!(preview::preload_target(RUNS, 6.0), None);
    assert_eq!(
        preview::preload_target(RUNS, 6.9),
        None,
        "3.1 s before the jump is not yet worth opening"
    );
    // Offsets built from the constant, so the boundary is exact rather than a float rounding.
    let lead = preview::PRELOAD_LEAD_SECONDS;
    assert_eq!(preview::preload_target(RUNS, 10.0 - lead), Some(12.0));
    assert_eq!(preview::preload_target(RUNS, 10.0 - (lead + 0.1)), None);
    assert_eq!(
        preview::preload_target(RUNS, 10.5),
        Some(12.0),
        "in the removed stretch the jump is now, so the next start is handed over at once"
    );
    assert_eq!(preview::next_jump_ahead(RUNS, 21.0), None);
    assert_eq!(preview::preload_target(RUNS, 21.0), None);
}

#[test]
fn p_eng_preloadleadseconds_s4_the_tolerance_marks_now() {
    common::pin_private_cwd();
    let t = 10.0;
    let tol = preview::PRELOAD_TOLERANCE_SECONDS;
    // A start inside the tolerance is the second we are already in — not a jump to prepare for.
    let inside = t + tol / 2.0;
    assert_eq!(preview::next_jump_ahead(&[(inside, 30.0)], t), None);
    let beyond = t + tol * 2.0;
    assert_eq!(preview::next_jump_ahead(&[(beyond, 30.0)], t), Some(beyond));
    // Exactly at the tolerance is still "now".
    assert_eq!(preview::next_jump_ahead(&[(t + tol, 30.0)], t), None);
    assert!(preview::next_jump_ahead(&[(beyond, 30.0)], t).is_some());
}

#[test]
fn p_eng_preloadleadseconds_s6_catalogued_once_in_the_cut_page() {
    common::pin_private_cwd();
    const ID: &str = "P.eng.preloadLeadSeconds";
    let rows = params::cut();
    let matching: Vec<&params::Param> = rows.iter().filter(|row| row.id == ID).collect();
    assert_eq!(
        matching.len(),
        1,
        "{ID} catalogued {} times in cut()",
        matching.len()
    );
    let row = matching[0];
    assert_eq!(row.spelled, preview::PRELOAD_LEAD_SECONDS.to_string());
    assert!(row.from.contains("PRELOAD_LEAD_SECONDS"), "{}", row.from);
    for other in [
        params::prepare(),
        params::effects(),
        crate::common::params_narrate::rows(),
        params::produce(),
    ] {
        assert_eq!(
            other.iter().filter(|row| row.id == ID).count(),
            0,
            "{ID} would have a second home"
        );
    }
}
