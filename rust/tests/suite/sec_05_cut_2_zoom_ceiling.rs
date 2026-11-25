//! §05-cut §2: the two zoom numbers that are not a fit, "zoom 4 px/s at open … ceiling 240 px/s", as numbers
//! on the doors the toolbar's zoom buttons press.

use naivepost::cut_screen::{self, ZOOM_AT_OPEN, ZOOM_MAX, ZOOM_STEP};

/// The wheel's factor base, so a test that deepens by "a lot" says how much.
fn deep() -> f64 {
    ZOOM_STEP.powi(6)
}

#[test]
fn sec_05_cut_2_model_summary_full_schema_in_01_project_and_filesmd_3_s3_the_open_zoom_is_four_px_per_second(
) {
    assert_eq!(
        ZOOM_AT_OPEN, 4.0,
        "the strip opens at four pixels to the second"
    );

    // An empty session answers the opening zoom rather than 0 or infinity: a zero zoom divides by itself.
    assert_eq!(
        fit(0.0, 1200.0),
        ZOOM_AT_OPEN,
        "nothing filmed opens at 4, not at 0"
    );
    assert_eq!(
        fit(-5.0, 1200.0),
        ZOOM_AT_OPEN,
        "and a negative length is the same nothing"
    );
    assert_eq!(
        fit(300.0, 0.0),
        ZOOM_AT_OPEN,
        "a view of no pixels is not an infinite zoom"
    );
    assert_eq!(fit(300.0, -1.0), ZOOM_AT_OPEN, "nor is a negative one");

    assert_eq!(
        fit(300.0, 1200.0),
        4.0,
        "a five-minute tape fits 1200 px at exactly the opening zoom"
    );
    assert_ne!(
        fit(3600.0, 1200.0),
        ZOOM_AT_OPEN,
        "an hour does not: the fit moved off the constant"
    );
}

#[test]
fn sec_05_cut_2_model_summary_full_schema_in_01_project_and_filesmd_3_s4_the_ceiling_is_240_px_per_second_and_no_door_passes_it(
) {
    assert_eq!(ZOOM_MAX, 240.0, "the deepest zoom the spec names");

    let one_step_up = cut_screen::zoom_up(200.0, 1.0);
    assert_eq!(
        one_step_up, ZOOM_MAX,
        "200 × {} would be 250; the ceiling holds it at 240",
        ZOOM_STEP
    );
    let mut pps = one_step_up;
    for _ in 0..8 {
        pps = cut_screen::zoom_up(pps, 1.0);
        assert_eq!(pps, ZOOM_MAX, "pressing + past the ceiling never passes it");
    }
    assert_eq!(
        cut_screen::zoom_up(500.0, 1.0),
        ZOOM_MAX,
        "a stored zoom above the ceiling is clamped, not kept"
    );

    // The wheel's around-the-cursor door clamps identically, and its scroll-back stays on screen.
    let (next, origin) = cut_screen::zoom_around(120.0, deep(), 800.0, 100.0, 1.0);
    assert_eq!(
        next, ZOOM_MAX,
        "the wheel cannot deepen past the ceiling either"
    );
    assert!(
        origin >= 0.0,
        "and the scroll back never goes negative: {origin}"
    );

    assert_eq!(
        cut_screen::zoom_down(600.0, 1.0),
        ZOOM_MAX,
        "− from above the ceiling stops at it"
    );
    assert_eq!(
        cut_screen::zoom_down(ZOOM_MAX, 1.0),
        ZOOM_MAX / ZOOM_STEP,
        "and then steps normally"
    );

    assert_eq!(
        ZOOM_STEP, 1.25,
        "one rung is ×1.25, the buttons' factor and the wheel's base"
    );
}

fn fit(filmed_seconds: f64, view_px: f64) -> f64 {
    cut_screen::fit_pps(filmed_seconds, view_px)
}
