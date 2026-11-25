// §05-cut#6-parameters-used — §6's ids checked against crate::common::params::cut(): each has a row built from the
// constant its rule reads, or is asserted absent because no rule reads it yet.

use crate::common::params;
use naivepost::cut;
use naivepost::tools::cutpass;
use naivepost::ui::cut_colours;
use naivepost::wave;

fn rows() -> Vec<params::Param> {
    params::cut()
}

fn ids() -> Vec<String> {
    rows().into_iter().map(|row| row.id.to_string()).collect()
}

fn row(id: &str) -> params::Param {
    rows()
        .into_iter()
        .find(|param| param.id == id)
        .unwrap_or_else(|| panic!("{id} is in §6's list and so must be catalogued"))
}

/// `params::num` trims the trailing zero, so comparing strings would pin a spelling neither side chose.
fn number(id: &str) -> f64 {
    row(id)
        .spelled
        .parse()
        .unwrap_or_else(|_| panic!("{id} spells a number"))
}

/// The four bounds a hand meets on the band, each holding §6's value and naming its constant.
#[test]
fn sec_05_cut_6_parameters_used_s1_what_bounds_an_edit_is_catalogued_with_its_value() {
    assert_eq!(number("P.policy.minSceneSeconds"), 1.0);
    assert_eq!(number("P.eng.minPieceSeconds"), 0.04);
    assert_eq!(number("P.policy.snapToleranceSeconds"), 5.0);
    assert_eq!(number("P.policy.reviewPadSeconds"), 10.0);

    assert_eq!(
        row("P.policy.minSceneSeconds").from,
        "cut_select::MIN_SCENE_SECONDS"
    );
    assert_eq!(row("P.eng.minPieceSeconds").from, "cut_select::MIN_SECONDS");
    assert_eq!(
        row("P.policy.snapToleranceSeconds").from,
        "tools::cutpass::SNAP_TOLERANCE_SECONDS"
    );
    assert_eq!(
        row("P.policy.reviewPadSeconds").from,
        "cut_review::REVIEW_PAD_SECONDS"
    );

    // §6's `targetLengthSeconds (0 = none)` in §10's own spelling.
    assert_eq!(row("P.policy.targetLengthSeconds").spelled, "0 (none)");
}

/// Formula rows carry §10's text and name the function; the values are checked against those functions.
#[test]
fn sec_05_cut_6_parameters_used_s2_the_target_arithmetic_rows_spell_the_formulas() {
    assert_eq!(
        row("P.machine.suggestMinSegments").spelled,
        "min(1 + \u{230a}target/30\u{230b}, 4)",
        "§10's own text"
    );
    assert_eq!(
        row("P.machine.suggestMaxSegments").spelled,
        "max(\u{230a}target/5\u{230b}, 40)"
    );
    assert_eq!(
        row("P.machine.footageWindow").spelled,
        "target \u{00d7} [0.6, 1.2] (\u{2264} shortTargetSeconds) else [0.6, 1.5]; ceiling \u{00d7} maxSpeedRate"
    );
    assert_eq!(
        row("P.machine.suggestMinSegments").from,
        "tools::cutpass::min_segments"
    );
    assert_eq!(
        row("P.machine.suggestMaxSegments").from,
        "tools::cutpass::max_segments"
    );
    assert_eq!(
        row("P.machine.footageWindow").from,
        "tools::cutpass::footage_window"
    );

    assert_eq!(cutpass::min_segments(30.0), 2);
    assert_eq!(cutpass::max_segments(30.0), 40);
    assert_eq!(cutpass::footage_window(30.0), (18.0, 144.0));
    assert_eq!(
        cutpass::footage_window(120.0),
        (72.0, 720.0),
        "the ceiling is × maxSpeedRate"
    );

    assert_eq!(number("P.policy.shortTargetSeconds"), 60.0);
    // P.policy.maxSpeedRate
    assert_eq!(cutpass::MAX_RATE, 4.0);
    assert_eq!(number("P.policy.maxSpeedRate"), cutpass::MAX_RATE);

    // P.policy.targetLengthSeconds = 0 (none): no target collapses the window.
    assert_eq!(cutpass::footage_window(0.0), (0.0, 0.0));

    assert_eq!(number("P.policy.deadAirMaxSeconds"), 8.0);
    assert_eq!(number("P.policy.deadAirKeepSeconds"), 0.5);
    assert_eq!(number("P.eng.seamMaxSeconds"), 1.5);

    // P.policy.insertDefaultSeconds
    assert_eq!(naivepost::cut_insert::DEFAULT_SECONDS, 4.0);
    assert_eq!(
        number("P.policy.insertDefaultSeconds"),
        naivepost::cut_insert::DEFAULT_SECONDS
    );
}

/// §6 heads these `P.preview`, which §10 has no family for (inventory/cut.md §D), so the rows take a bare prefix.
#[test]
fn sec_05_cut_6_parameters_used_s3_the_preview_numbers_are_catalogued_without_inventing_a_family() {
    assert_eq!(row("preview.playTickMs").spelled, "100 ms");
    assert_eq!(row("preview.playTickMs").from, "preview::TICK_MS");
    assert_eq!(number("preview.cardFps"), 8.0);
    assert_eq!(row("preview.cardFps").from, "cut_insert::PREVIEW_FPS");

    let invented: Vec<String> = ids()
        .into_iter()
        .filter(|id| id.starts_with("P.preview."))
        .collect();
    assert!(
        invented.is_empty(),
        "§10 has no P.preview family: {invented:?}"
    );
}

#[test]
fn sec_05_cut_6_parameters_used_s4_the_engineering_group_is_the_constants_the_page_draws_with() {
    // Three of §6's four pixel reaches; the fourth (§I's 10 px hit radius) is absent, see s5.
    assert_eq!(number("layout.edgeGrabPx"), 6.0);
    assert_eq!(number("layout.snapPx"), 8.0);
    assert_eq!(number("layout.lineReachPx"), 12.0);

    let bands: Vec<(String, f64)> = ["layout.rulerPx", "layout.selBandPx", "layout.effectRowPx"]
        .iter()
        .map(|id| (id.to_string(), number(id)))
        .collect();
    assert_eq!(
        bands,
        vec![
            ("layout.rulerPx".to_string(), 16.0),
            ("layout.selBandPx".to_string(), 22.0),
            ("layout.effectRowPx".to_string(), 26.0),
        ]
    );

    assert_eq!(number("layout.zoomAtOpen"), 4.0);
    assert_eq!(number("layout.zoomMaxPps"), 240.0);
    assert_eq!(number("layout.zoomStep"), 1.25);

    // The cache's magic: a file not starting with these four bytes is decoded again rather than trusted.
    assert_eq!(row("layout.undoDepth").spelled, "50");
    assert_eq!(row("layout.undoDepth").spelled, cut::UNDO_DEPTH.to_string());
    assert_eq!(row("layout.waveCacheMagic").spelled, "AWV4");
    assert_eq!(
        row("layout.waveCacheMagic").spelled,
        std::str::from_utf8(wave::MAGIC).unwrap()
    );

    // §6's colour list: each row answers with the tuple the painter uses (inventory/cut.md §D).
    assert_eq!(row("cut.colour.keptTint").spelled, "0.2 0.8 0.3");
    assert_eq!(cut_colours::KEPT_TINT_ALPHA, 0.3);
    for (id, rgb) in [
        ("cut.colour.keptTint", cut_colours::KEPT_TINT),
        ("cut.colour.selectionBlue", cut_colours::SELECTION_BLUE),
        ("cut.colour.insertViolet", cut_colours::INSERT_VIOLET),
        ("cut.colour.markInGreen", cut_colours::MARK_IN_GREEN),
        ("cut.colour.markOutRed", cut_colours::MARK_OUT_RED),
        ("cut.colour.edgeAmber", cut_colours::EDGE_AMBER),
        ("cut.colour.gutterGround", cut_colours::GUTTER_GROUND),
        ("cut.colour.gutterEdge", cut_colours::GUTTER_EDGE),
        (
            "cut.colour.speedTint",
            naivepost::fx_lane::bar_colour(naivepost::cut::EffectKind::Speed, false),
        ),
        ("cut.colour.playhead", cut_colours::PLAYHEAD_RGB),
    ] {
        assert_eq!(
            row(id).spelled,
            crate::common::params::spell_tint(rgb),
            "{id} is not the tint being painted"
        );
    }
}

/// What is still deferred, and `P.eng.talkPadSeconds` / `preview.thumbBatch`, which now have rows.
#[test]
fn sec_05_cut_6_parameters_used_s5_what_is_deferred_is_absent_and_said_so() {
    let listed = ids();
    assert!(
        listed.iter().any(|id| id.contains("talkPad")),
        "talkPad lost its rule again"
    );
    assert!(
        listed.iter().any(|id| id.contains("thumbBatch")),
        "thumbBatch lost its rule again"
    );
    assert_eq!(number("P.eng.talkPadSeconds"), 0.2);
    assert_eq!(number("preview.thumbBatch"), 6.0);

    // §6's `10 px` hit reach: §I gives it as a radius on two widgets, no constant owns it.
    assert!(
        !listed.iter().any(|id| id.contains("hit")),
        "no rule owns the 10 px hit radius"
    );
    // Every colour row names the `ui::cut_colours` constant the painters read.
    let colours: Vec<String> = listed
        .iter()
        .filter(|id| id.starts_with("cut.colour."))
        .cloned()
        .collect();
    assert!(
        colours.len() >= 8,
        "§6's colour list needs a row per tint the page paints, found {}",
        colours.len()
    );
    for param in rows() {
        if !param.id.starts_with("cut.colour.") {
            continue;
        }
        assert!(
            param.from.starts_with("ui::cut_colours::") || param.from == "fx_lane::bar_colour",
            "{} does not name the colour constant the painter reads",
            param.id
        );
    }
}

/// No id twice, every row naming where its value lives, and each prefix answering to §10's family.
#[test]
fn sec_05_cut_6_parameters_used_s6_every_row_names_where_its_value_lives() {
    let listed = ids();
    for id in &listed {
        assert_eq!(
            listed.iter().filter(|other| *other == id).count(),
            1,
            "{id} catalogued twice"
        );
    }
    for param in rows() {
        assert!(!param.from.is_empty(), "{} names no constant", param.id);
        assert!(
            param.from.contains("::"),
            "{}: {} is not module::CONST",
            param.id,
            param.from
        );
        assert!(!param.spelled.is_empty(), "{} spells nothing", param.id);
    }

    // §6's preview and layout rows claim no `P.` prefix.
    assert_eq!(
        params::family("P.policy.minSceneSeconds"),
        params::Family::Policy
    );
    assert_eq!(
        params::family("P.machine.footageWindow"),
        params::Family::Machine
    );
    assert_eq!(params::family("P.eng.minPieceSeconds"), params::Family::Eng);
    assert_eq!(params::family("preview.playTickMs"), params::Family::Other);
    assert_eq!(params::family("layout.undoDepth"), params::Family::Other);

    // §6's own order: the edit bounds first, the cache format ending the engineering group, then the colours.
    assert_eq!(listed.first().unwrap(), "P.policy.minSceneSeconds");
    assert_eq!(
        listed.last().unwrap(),
        "cut.colour.playhead",
        "the colour rows go last, after the engineering group"
    );
    let at = |id: &str| listed.iter().position(|row| row == id).unwrap();
    assert!(at("P.policy.reviewPadSeconds") < at("P.machine.footageWindow"));
    assert!(at("preview.playTickMs") < at("layout.edgeGrabPx"));
    assert!(at("layout.edgeGrabPx") < at("layout.waveCacheMagic"));
    assert!(at("layout.waveCacheMagic") < at("cut.colour.keptTint"));
}
