//! §10-parameters · P.eng.blurSigma ("0.02·height, min 4"): the blur of the oversized backdrop behind a frame
//! whose aspect does not match; it scales with height, and the floor keeps a small frame's edge blurred.

use crate::common::params;
use naivepost::produce_render as render;
use naivepost::project::Produce;

use crate::common;
use common::all_rows;

/// Across all five lists: `params::find` searches only `prepare()`, which cannot see a §08 row.
fn row_for(id: &str) -> params::Param {
    all_rows()
        .into_iter()
        .find(|param| param.id == id)
        .unwrap_or_else(|| panic!("{id} is not catalogued"))
}

fn clip_at(frame: (i32, i32)) -> render::Clip {
    render::Clip {
        no: 1,
        seg_s: 0.0,
        on_screen: 10.0,
        rate: 1.0,
        frame,
        ..Default::default()
    }
}

/// The video filter chain for one frame size, the blurred backdrop on or off.
fn chain_for(frame: (i32, i32), blurred: bool) -> Vec<String> {
    let settings = Produce {
        blurred_edges: blurred,
        ..Produce::default()
    };
    render::video_chain(&clip_at(frame), &settings, None)
}

#[test]
fn p_eng_blursigma_s1_the_value_and_its_single_home() {
    assert_eq!(render::BLUR_SIGMA_FRACTION, 0.02);
    assert_eq!(render::BLUR_SIGMA_MIN, 4.0);

    let row = row_for("P.eng.blurSigma");
    assert_eq!(
        row.from, "produce_render::blur_sigma",
        "a row must name the function that owns the rule, not one of the two numbers alone"
    );
    // spec/10-parameters.md's characters (· is U+00B7), built from both constants.
    assert_eq!(row.spelled, "0.02\u{b7}height, min 4");

    assert_eq!(
        params::family("P.eng.blurSigma"),
        params::Family::Eng,
        "§10 files it among the engineering constants"
    );

    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.blurSigma")
            .count(),
        1,
        "one row per id across the catalogue"
    );
}

#[test]
fn p_eng_blursigma_s2_the_fraction_scales_with_height_and_ceil_is_applied() {
    assert_eq!(render::blur_sigma(1080), 22, "21.6 -> 22, not 21");
    assert_ne!(
        render::blur_sigma(1080),
        21,
        "truncation would land here; the rule rounds up"
    );
    assert_eq!(render::blur_sigma(720), 15, "14.4 -> 15, not 14");
    assert_eq!(render::blur_sigma(2160), 44, "43.2 -> 44, not 43");

    // Linearity where neither the floor nor the rounding interferes (500 and 1000 give whole pixels).
    assert_eq!(render::blur_sigma(500), 10);
    assert_eq!(render::blur_sigma(1000), 20);
    assert_eq!(render::blur_sigma(2 * 500), render::blur_sigma(500) * 2);
    assert_eq!(render::blur_sigma(2 * 1080), render::blur_sigma(1080) * 2);
}

#[test]
fn p_eng_blursigma_s3_the_floor_binds_below_200px_and_stops_there() {
    assert_eq!(render::blur_sigma(200), 4, "0.02*200 = 4.0 == the floor");
    assert_eq!(render::blur_sigma(199), 4, "would be 3.98");
    assert_eq!(render::blur_sigma(100), 4, "would be 2.0");
    assert_eq!(render::blur_sigma(10), 4, "would be 0.2");

    let smallest_small = (1..=200).map(render::blur_sigma).min().unwrap();
    assert_eq!(smallest_small, render::BLUR_SIGMA_MIN as i32);

    for height in (200..=4320i32).step_by(7) {
        assert!(
            f64::from(render::blur_sigma(height)) >= render::BLUR_SIGMA_MIN,
            "{height}: {} fell under the floor",
            render::blur_sigma(height)
        );
    }
    // 0.02 * 201 = 4.02 rounds up to 5: 201 is the first height the fraction wins.
    assert_eq!(
        render::blur_sigma(201),
        5,
        "4.02 -> 5: the fraction now exceeds the floor"
    );
    assert!(render::blur_sigma(201) > render::blur_sigma(200));
}

#[test]
fn p_eng_blursigma_s4_the_chain_carries_exactly_the_derived_sigma() {
    let blurred = chain_for((1920, 1080), true);
    let want = format!("gblur=sigma={}", render::blur_sigma(1080));
    assert_eq!(want, "gblur=sigma=22", "the rule's own answer at 1080p");
    assert!(
        blurred.iter().any(|filter| filter.contains(&want)),
        "the chain must carry {want}, got {blurred:?}"
    );

    // Split: one copy stays sharp, the other covers the frame (increase + centred crop) and is blurred.
    assert!(
        blurred.iter().any(|f| f == "split=2[bdb][bdf]"),
        "{blurred:?}"
    );
    let bg = blurred
        .iter()
        .find(|f| f.contains("gblur="))
        .expect("the blurred branch must push a background filter");
    assert!(
        bg.starts_with("[bdb]scale="),
        "the smeared copy is the background: {bg}"
    );
    assert!(bg.contains("force_original_aspect_ratio=increase"), "{bg}");
    assert!(bg.contains("crop=1920:1080"), "{bg}");
    assert!(
        blurred
            .iter()
            .any(|f| f == "[bdf]scale=1920:1080:force_original_aspect_ratio=decrease[bdf]"),
        "the sharp copy is fitted into the frame: {blurred:?}"
    );
    // `overlay` lays its second input over its first: the backdrop first, the sharp copy over it.
    assert!(
        blurred
            .iter()
            .any(|f| f == "[bdb][bdf]overlay=(W-w)/2:(H-h)/2"),
        "the sharp copy is centred over the smeared backdrop: {blurred:?}"
    );
    assert_eq!(
        blurred.iter().filter(|f| f.contains("gblur")).count(),
        1,
        "only the backdrop is blurred: {blurred:?}"
    );

    let plain = chain_for((1920, 1080), false);
    assert!(
        plain.iter().all(|filter| !filter.contains("gblur")),
        "blurred_edges off means no blur at all: {plain:?}"
    );
    let small_plain = chain_for((320, 180), false);
    assert!(
        small_plain.iter().all(|filter| !filter.contains("gblur")),
        "{small_plain:?}"
    );
    // A small frame with it on gets the floored sigma: the chain goes through the rule at every size.
    let small_blurred = chain_for((320, 180), true);
    assert!(
        small_blurred.iter().any(|f| f.contains("gblur=sigma=4")),
        "a 180px-high frame takes the floor of 4: {small_blurred:?}"
    );
}

#[test]
fn p_eng_blursigma_s5_a_proportion_of_height_not_another_kinds_002() {
    // `fx_zoom::HF_MIN` is also 0.02, but a zoom's smallest height factor, not pixels.
    assert_eq!(naivepost::fx_zoom::HF_MIN, 0.02);
    assert_eq!(
        render::BLUR_SIGMA_FRACTION,
        naivepost::fx_zoom::HF_MIN,
        "equal by coincidence of magnitude, not by shared meaning"
    );
    assert_ne!(
        stringify!(render::BLUR_SIGMA_FRACTION),
        stringify!(naivepost::fx_zoom::HF_MIN),
        "two homes, one each"
    );
    // HF_MIN has no §10 row, so the check is that the blur's row does not point at it.
    let blur_row = row_for("P.eng.blurSigma");
    assert!(blur_row.from.contains("blur_sigma"), "{}", blur_row.from);
    assert!(!blur_row.from.contains("HF_MIN"), "{}", blur_row.from);
    assert!(!blur_row.from.contains("fx_zoom"), "{}", blur_row.from);
    assert!(
        all_rows()
            .iter()
            .all(|param| !param.from.contains("fx_zoom::HF_MIN")),
        "HF_MIN is §A.1's number with no §10 row pointing at it"
    );

    let limiter = row_for("P.eng.clipLimiter");
    let loudness = row_for("P.eng.loudness");
    assert_eq!(limiter.from, "produce_render::LIMITER");
    assert_eq!(loudness.from, "produce_render::LOUDNORM");
    let froms = [blur_row.from, limiter.from, loudness.from];
    for (i, a) in froms.iter().enumerate() {
        for (j, b) in froms.iter().enumerate() {
            if i != j {
                assert_ne!(a, b, "pairwise distinct homes: {froms:?}");
            }
        }
    }

    // Unrelated, noted: `ZOOM_GRID_FPS` is zoompan's sampling grid and `ZOOM_DEPTH_CAP` a magnification ceiling.
    assert_eq!(naivepost::render_fx::ZOOM_GRID_FPS, 30.0);
    assert_eq!(naivepost::render_fx::ZOOM_DEPTH_CAP, 10.0);
    assert_ne!(
        naivepost::render_fx::ZOOM_GRID_FPS,
        render::BLUR_SIGMA_FRACTION
    );
}

#[test]
fn p_eng_blursigma_s6_the_row_spells_the_fraction_and_the_floor_together() {
    let row = row_for("P.eng.blurSigma");
    let derived = format!(
        "{}\u{b7}height, min {}",
        render::BLUR_SIGMA_FRACTION,
        render::BLUR_SIGMA_MIN as i64
    );
    assert_eq!(
        row.spelled, derived,
        "both constants land in the row's spelling"
    );
    assert!(row.spelled.contains("0.02"), "{}", row.spelled);
    assert!(row.spelled.contains("min 4"), "{}", row.spelled);
    assert_eq!(render::blur_sigma(10), render::BLUR_SIGMA_MIN as i32);
    assert_eq!(row.from, "produce_render::blur_sigma");
}
