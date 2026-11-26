// §06-effects §6 "Parameters used": every id §6 names has a row built from the constant its rule reads, or is
// asserted absent because no rule reads it; an id §05 names too keeps its single row there.

use crate::common::params;
use naivepost::cut_hear;
use naivepost::cut_speed;
use naivepost::cut_speed_pass;
use naivepost::tools::clips;
use naivepost::tools::cutpass;
use naivepost::{cut_cards, cut_clamp};
use naivepost::{fx_band, fx_svg, fx_text, fx_volume, fx_zoom};

fn effect_rows() -> Vec<params::Param> {
    params::effects()
}

fn effect_ids() -> Vec<String> {
    effect_rows()
        .into_iter()
        .map(|row| row.id.to_string())
        .collect()
}

/// The single row for `id` across §06's, §05's and Prepare's lists (where §10's `P.` ids are filed).
fn anywhere(id: &str) -> params::Param {
    let mut found = params::prepare()
        .into_iter()
        .chain(params::cut())
        .chain(params::effects())
        .filter(|row| row.id == id)
        .collect::<Vec<_>>();
    assert_eq!(found.len(), 1, "{id} catalogued {} times", found.len());
    found.pop().unwrap()
}

fn row(id: &str) -> params::Param {
    effect_rows()
        .into_iter()
        .find(|param| param.id == id)
        .unwrap_or_else(|| panic!("{id} is in §06 §6's list and so must be catalogued"))
}

/// Compared as a number: `params::num` trims the trailing zero, so a string compare would pin a spelling.
fn number(id: &str) -> f64 {
    row(id)
        .spelled
        .parse()
        .unwrap_or_else(|_| panic!("{id} spells a number"))
}

fn number_anywhere(id: &str) -> f64 {
    anywhere(id)
        .spelled
        .parse()
        .unwrap_or_else(|_| panic!("{id} spells a number"))
}

#[test]
fn sec_06_effects_6_parameters_used_s1_the_speed_and_volume_clamps_are_catalogued_with_their_values(
) {
    assert_eq!(number("P.eng.minRate"), 0.05);
    assert_eq!(number("P.eng.maxRate"), 100.0);
    assert_eq!(number("P.eng.minClipSeconds"), 0.5);
    assert_eq!(number("P.eng.rampStepSeconds"), 0.6);

    assert_eq!(row("P.eng.minRate").from, "cut_speed::MIN_RATE");
    assert_eq!(row("P.eng.maxRate").from, "cut_speed::MAX_RATE");
    assert_eq!(
        row("P.eng.minClipSeconds").from,
        "tools::cutpass::MIN_CLIP_SECONDS"
    );
    assert_eq!(
        row("P.eng.rampStepSeconds").from,
        "cut_speed::RAMP_STEP_SECONDS"
    );

    assert_eq!(number("P.eng.minRate"), cut_speed::MIN_RATE);
    assert_eq!(number("P.eng.maxRate"), cut_speed::MAX_RATE);
    assert_eq!(number("P.eng.minClipSeconds"), cutpass::MIN_CLIP_SECONDS);
    assert_eq!(
        number("P.eng.rampStepSeconds"),
        cut_speed::RAMP_STEP_SECONDS
    );
}

#[test]
fn sec_06_effects_6_parameters_used_s2_the_bounds_shared_with_the_cut_page_are_catalogued_once() {
    assert_eq!(number_anywhere("P.eng.maxGain"), 10.0);
    assert_eq!(
        number_anywhere("P.policy.speedGapSeconds"),
        cut_speed_pass::GAP_SECONDS
    );
    assert_eq!(number_anywhere("P.machine.captionBatch"), 5.0);
    assert_eq!(
        number_anywhere("P.policy.captionMinSeconds"),
        clips::CAPTION_MIN_SECONDS
    );
    assert_eq!(
        number_anywhere("P.eng.effectMinSurvivingSeconds"),
        cut_clamp::MIN_SURVIVING_SECONDS
    );

    assert_eq!(anywhere("P.eng.maxGain").from, "fx_record::gain_ceiling");
    assert_eq!(
        cut_hear::MAX_GAIN,
        10.0,
        "playbin's own ceiling is what §6 writes as maxGain (10)"
    );

    let listed = effect_ids();
    for shared in [
        "P.eng.maxGain",
        "P.policy.speedGapSeconds",
        "P.machine.captionBatch",
        "P.policy.captionMinSeconds",
        "P.eng.effectMinSurvivingSeconds",
    ] {
        assert!(
            !listed.iter().any(|id| id == shared),
            "{shared} is catalogued for the Cut page already; a second row would be two homes for one bound"
        );
    }
}

#[test]
fn sec_06_effects_6_parameters_used_s3_the_family_defaults_are_spelled_as_section_10_spells_them() {
    let lengths = row("P.policy.effectDefaultSeconds");
    assert_eq!(
        lengths.spelled,
        "zoom/text/svg 3; stop/speed/volume/label 2"
    );
    assert_eq!(fx_volume::LINE_SECONDS, 2.0);

    let fades = row("P.policy.effectDefaultFades");
    assert_eq!(fades.spelled, "zoom 1; text/svg 0.3; volume 0.25; stop 0.5");
    assert_eq!(fx_zoom::GLIDE_SECONDS, 1.0);
    assert_eq!(fx_volume::FADE_SECONDS, 0.25);
    assert_eq!(cut_speed::STOP_FADE_SECONDS, 0.5);

    assert_eq!(
        number_anywhere("effects.defaultGain"),
        fx_volume::DEFAULT_GAIN
    );
    assert_eq!(
        number_anywhere("effects.defaultRate"),
        cut_speed::DEFAULT_RATE
    );

    // One constant answering two ids: §10's row and §F3.11's own name for the same height fraction.
    let suggested = row("P.policy.suggestedZoomHeight");
    let proposed = anywhere("effects.proposedZoomHeight");
    assert_eq!(suggested.spelled, "0.6");
    assert_eq!(proposed.spelled, suggested.spelled);
    assert!(
        suggested.from.ends_with("cut_effects_pass::ZOOM_HEIGHT"),
        "{}",
        suggested.from
    );
    assert!(
        proposed.from.ends_with("cut_effects_pass::ZOOM_HEIGHT"),
        "{}",
        proposed.from
    );
}

#[test]
fn sec_06_effects_6_parameters_used_s4_the_forms_typed_floors_are_the_numbers_apply_holds_to() {
    assert_eq!(number("effects.zoomFloorSeconds"), fx_zoom::MIN_SECONDS);
    assert_eq!(number("effects.textMinSeconds"), fx_text::MIN_SECONDS);
    assert_eq!(
        number_anywhere("effects.volumeMinSeconds"),
        fx_volume::MIN_SECONDS
    );
    assert_eq!(
        number("effects.markedBandMinSeconds"),
        cut_speed::MIN_MARKED_SECONDS
    );

    // The stop's 0.5 gets no row of its own: §10 says minClipSeconds is "also the speed clamp floor".
    assert_eq!(number("P.eng.minClipSeconds"), 0.5);
    let listed = effect_ids();
    assert!(
        !listed.iter().any(|id| id.contains("stopMin")),
        "a stop's floor is P.eng.minClipSeconds and must not be catalogued twice"
    );
}

/// A number nothing reads has no module to live in, so its absence is asserted.
#[test]
fn sec_06_effects_6_parameters_used_s5_the_drawing_numbers_are_here_and_the_unowned_items_are_not()
{
    assert_eq!(number_anywhere("layout.effectRowPx"), 26.0);
    // "snap 8/10 px" is two rules: the lane's 8 px onto a word edge, the preview's 10 px for a text box.
    assert_eq!(number_anywhere("layout.snapPx"), 8.0);
    assert_eq!(number("effects.snapPx"), fx_text::SNAP_PX);
    assert_eq!(
        number_anywhere("effects.previewRasterPx"),
        fx_svg::PREVIEW_RASTER_PX
    );

    assert_eq!(number_anywhere("card.bakeFps"), 25.0);
    assert_eq!(
        anywhere("card.canvas").spelled,
        format!("{}×{}", cut_cards::CANVAS.0, cut_cards::CANVAS.1)
    );

    let listed: Vec<String> = params::prepare()
        .into_iter()
        .chain(params::cut())
        .chain(params::effects())
        .map(|param| param.id.to_string())
        .collect();

    // The label form's floor has a constant (`fx_label::MIN_SECONDS`) but no `P.` row on purpose: nothing tunes it.
    for absent in ["labelMin", "labelFloor"] {
        assert!(
            !listed.iter().any(|id| id.contains(absent)),
            "{absent} would catalogue a floor §10 deliberately leaves uncatalogued"
        );
    }
    // The decorations density is catalogued, though its value is prompt wording rather than a number.
    let density = anywhere("P.policy.decorationDensity");
    assert_eq!(
        listed
            .iter()
            .filter(|id| *id == "P.policy.decorationDensity")
            .count(),
        1,
        "the density is §10's row and must appear exactly once"
    );
    assert_eq!(density.from, "cut_effects_pass::DENSITY_GUIDE");
    assert!(
        density.spelled.contains("three or four"),
        "{}",
        density.spelled
    );
    assert!(
        density.spelled.contains("five minutes"),
        "{}",
        density.spelled
    );
    assert!(naivepost::cut_effects_pass::DENSITY_GUIDE.contains("three or four"));
    assert!(naivepost::cut_effects_pass::DENSITY_GUIDE.contains("five minutes"));
    assert_eq!(
        naivepost::cut_effects_pass::DENSITY_PER_FIVE_MINUTES,
        (3, 4)
    );
    // §I's killMin 32, fxMinBand 30 and fxGrab 9 have no constant; matched case-sensitively on whole names.
    assert_eq!(number_anywhere("effects.killMinPx"), fx_band::KILL_MIN_PX);
    for absent in ["bandMin", "grabReach"] {
        assert!(
            !listed.iter().any(|id| id.contains(absent)),
            "{absent} has no constant reading it and so must not be catalogued"
        );
    }
}

#[test]
fn sec_06_effects_6_parameters_used_s6_every_row_names_where_its_value_lives() {
    let listed = effect_ids();
    for id in &listed {
        assert_eq!(
            listed.iter().filter(|other| *other == id).count(),
            1,
            "{id} catalogued twice"
        );
    }
    for param in effect_rows() {
        assert!(!param.from.is_empty(), "{} names no constant", param.id);
        assert!(
            param.from.contains("::"),
            "{}: {} is not module::CONST",
            param.id,
            param.from
        );
        assert!(!param.spelled.is_empty(), "{} spells nothing", param.id);
    }

    // Unrowed numbers answer to no family.
    assert_eq!(params::family("P.eng.minRate"), params::Family::Eng);
    assert_eq!(
        params::family("P.policy.effectDefaultSeconds"),
        params::Family::Policy
    );
    assert_eq!(
        params::family("effects.zoomFloorSeconds"),
        params::Family::Other
    );
    assert_eq!(params::family("layout.gripPx"), params::Family::Other);

    // §6's order: the clamps, the defaults and suggested height, the floors, then the drawing numbers.
    let at = |id: &str| listed.iter().position(|row| row == id).unwrap();
    let order = [
        "P.eng.minRate",
        "P.eng.maxRate",
        "P.eng.minClipSeconds",
        "P.eng.rampStepSeconds",
        "P.policy.effectDefaultSeconds",
        "P.policy.effectDefaultFades",
        "P.policy.suggestedZoomHeight",
        "effects.zoomFloorSeconds",
        "effects.textMinSeconds",
        "effects.markedBandMinSeconds",
        "layout.gripPx",
        "effects.snapPx",
        "effects.textAdvance",
        "effects.textMaxLines",
        "effects.edgeRadius",
    ];
    for pair in order.windows(2) {
        assert!(
            at(pair[0]) < at(pair[1]),
            "{} should come before {}",
            pair[0],
            pair[1]
        );
    }
}
