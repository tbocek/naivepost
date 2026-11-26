//! §05-cut §6 parameters used: each number with a row has a rule that reads it (rate-seek gate, talking pad, the
//! band's batch window, the Suggest target), compared with what `params::cut()` claims. Clock-free.

use crate::common::params;
use naivepost::{cut, cut_play, suggest, ui::cut_tracks};

fn row(id: &str) -> String {
    params::cut()
        .into_iter()
        .find(|param| param.id == id)
        .unwrap_or_else(|| panic!("{id} has no row"))
        .spelled
}

fn cut_with(segs: Vec<cut::Seg>) -> cut::Cut {
    cut::Cut {
        segs,
        ..Default::default()
    }
}

fn seg(s: f64, e: f64) -> cut::Seg {
    cut::Seg {
        s,
        e,
        ..Default::default()
    }
}

/// `P.eng.talkPadSeconds`: speech within the pad of a hole closes it (the walk-back); silence lets it stand.
#[test]
fn sec_05_cut_6_parameters_used_s3_a_hole_counts_speech_up_to_the_pad_away() {
    let pad = suggest::TALK_PAD_SECONDS;
    assert_eq!(row("P.eng.talkPadSeconds"), "0.2");
    assert_eq!(pad, 0.2);
    let gap = (10.0, 12.0);
    assert!(suggest::hole_has_speech(gap, &[(10.5, 11.5)]));
    assert!(suggest::hole_has_speech(gap, &[(9.0, 10.0)]));
    // `spans_overlap` is strict, so the padded span has to reach into the hole for speech to count.
    assert!(suggest::hole_has_speech(gap, &[(8.0, 10.0 - pad / 2.0)]));
    assert!(suggest::hole_has_speech(gap, &[(12.0 + pad / 2.0, 13.0)]));
    assert!(!suggest::hole_has_speech(gap, &[(8.0, 10.0 - pad - 0.01)]));
    assert!(!suggest::hole_has_speech(gap, &[(12.0 + pad + 0.01, 14.0)]));
    assert!(!suggest::hole_has_speech(gap, &[]));
    let closed = suggest::close_holes(&[(0.0, 10.0), (12.0, 20.0)], &[(9.9, 10.0)], 3.0);
    assert_eq!(closed, vec![(0.0, 20.0)], "a talked-in hole closes");
    let kept_open = suggest::close_holes(&[(0.0, 10.0), (12.0, 20.0)], &[(9.5, 9.7)], 3.0);
    assert_eq!(
        kept_open,
        vec![(0.0, 10.0), (12.0, 20.0)],
        "a hole nobody talked in stays dropped"
    );
}

/// `preview.thumbBatch`, inventory §D's "decoded in a worker in batches of 6": the tape's worker takes that many.
#[test]
fn sec_05_cut_6_parameters_used_s4_the_band_decodes_six_frames_a_batch() {
    assert_eq!(row("preview.thumbBatch"), "6");
    assert_eq!(cut_tracks::THUMB_BATCH, 6);
}

/// `P.eng.preloadLeadSeconds` on the arm: the lead decides when a jump is worth opening; the held second, never
/// a clock, stops a jump being rebuilt every tick.
#[test]
fn sec_05_cut_6_parameters_used_s5_the_spare_arms_at_the_leads_cadence() {
    assert_eq!(row("P.eng.preloadLeadSeconds"), "3");
    assert!(cut_play::worth_arming(None, Some(12.0)));
    assert!(cut_play::worth_arming(Some(14.0), Some(22.0)));
    assert!(!cut_play::worth_arming(Some(12.0), Some(12.0)));
    assert!(!cut_play::worth_arming(None, None));
    // With no cut and no jump the 100 ms tick asks for nothing, so a plain preview spawns no process.
    let quiet = cut_with(vec![seg(0.0, 60.0)]);
    assert_eq!(cut_play::preload_ahead(&quiet.segs, 5.0), None);
    let jump = cut_with(vec![seg(0.0, 10.0), seg(11.5, 20.0)]);
    assert_eq!(cut_play::preload_ahead(&jump.segs, 9.0), Some(11.5));
    assert_eq!(cut_play::preload_ahead(&jump.segs, 5.0), None);
}

/// `P.policy.targetLengthSeconds`: the press hands its prompt the session's target from the project's policy.
#[test]
fn sec_05_cut_6_parameters_used_s6_the_press_asks_the_policy_for_its_target() {
    assert_eq!(row("P.policy.targetLengthSeconds"), "0 (none)");
    let policy = naivepost::project::Policy::default();
    assert_eq!(
        naivepost::ui::cut_suggest_model_run::target_length_seconds(&policy),
        0.0
    );
    let mut aimed = policy.clone();
    aimed.target_length_seconds.value = 600.0;
    assert_eq!(
        naivepost::ui::cut_suggest_model_run::target_length_seconds(&aimed),
        600.0
    );
    assert!(
        suggest::target_block(600.0).starts_with("KEEP between"),
        "the prompt carries the target: {}",
        suggest::target_block(600.0)
    );
    assert!(
        suggest::target_block(naivepost::ui::cut_suggest_model_run::target_length_seconds(
            &policy
        ))
        .contains("NO TARGET"),
        "a policy with no target says so"
    );
}

/// §6's list as a table: ids and values from the spec's sentence, the formula rows against §10's arithmetic.
#[test]
fn sec_05_cut_6_parameters_used_s7_every_id_6_names_has_a_row_with_6s_number() {
    let listed: Vec<String> = params::cut()
        .into_iter()
        .map(|p| p.id.to_string())
        .collect();
    let number_rows: [(&str, f64); 20] = [
        ("P.policy.minSceneSeconds", 1.0),
        ("P.eng.minPieceSeconds", 0.04),
        ("P.policy.snapToleranceSeconds", 5.0),
        ("P.eng.talkPadSeconds", 0.2),
        ("P.policy.deadAirMaxSeconds", 8.0),
        ("P.policy.deadAirKeepSeconds", 0.5),
        ("P.eng.seamMaxSeconds", 1.5),
        ("P.policy.reviewPadSeconds", 10.0),
        ("P.policy.reviewAfterSeconds", 5.0),
        ("P.policy.maxSpeedRate", 4.0),
        ("P.policy.insertDefaultSeconds", 4.0),
        ("preview.playTickMs", 100.0),
        ("P.eng.preloadLeadSeconds", 3.0),
        ("preview.cardFps", 8.0),
        ("layout.edgeGrabPx", 6.0),
        ("layout.snapPx", 8.0),
        ("layout.lineReachPx", 12.0),
        ("layout.rulerPx", 16.0),
        ("layout.selBandPx", 22.0),
        ("layout.effectRowPx", 26.0),
    ];
    for (id, want) in number_rows {
        assert!(
            listed.iter().any(|have| have == id),
            "{id} has no row at all"
        );
        let spelled = row(id);
        let got: f64 = spelled
            .trim_end_matches(" ms")
            .trim_end_matches(" (none)")
            .parse()
            .unwrap_or_else(|_| panic!("{id} spells {spelled}, not a number"));
        assert!(
            (got - want).abs() < 1e-9,
            "{id} reads {got}, §6 says {want}"
        );
    }
    assert_eq!(row("P.policy.targetLengthSeconds"), "0 (none)");
    assert_eq!(row("preview.thumbBatch"), "6");
    assert_eq!(row("layout.undoDepth"), "50");
    assert_eq!(row("layout.waveCacheMagic"), "AWV4");
    assert_eq!(row("layout.zoomAtOpen"), "4");
    assert_eq!(row("layout.zoomMaxPps"), "240");
    assert!(
        params::find("P.machine.captionBatch").is_some(),
        "captionBatch (5) has no row"
    );
    assert_eq!(params::find("P.machine.captionBatch").unwrap().spelled, "5");
    assert_eq!(cut_pass_min_segments(600.0), 4);
    assert_eq!(cut_pass_max_segments(600.0), 120);
    assert_eq!(
        row("P.machine.suggestMinSegments"),
        "min(1 + ⌊target/30⌋, 4)"
    );
    assert_eq!(row("P.machine.suggestMaxSegments"), "max(⌊target/5⌋, 40)");
    assert!(
        listed
            .iter()
            .filter(|id| id.starts_with("cut.colour."))
            .count()
            >= 8,
        "§6's colours are not all catalogued"
    );
}

fn cut_pass_min_segments(target: f64) -> usize {
    naivepost::tools::cutpass::min_segments(target)
}

fn cut_pass_max_segments(target: f64) -> usize {
    naivepost::tools::cutpass::max_segments(target)
}

/// A colour row is worth having only if the painter uses it: each tint is painted and read back as bytes,
/// against the `ui::cut_colours` constant composited over its ground.
#[test]
fn sec_05_cut_6_parameters_used_s8_the_catalogued_tints_are_the_ones_painted() {
    use naivepost::ui::cut_colours as colours;
    use naivepost::ui::cut_tracks as tracks;

    let pps = 8.0;
    // Every tint in one scene: a kept bar, a selection (green in, red out), an amber recording end, a rose speed.
    let scene = tracks::scene_of(
        &[cut::Seg {
            s: 2.0,
            e: 10.0,
            ..Default::default()
        }],
        &[cut::Fx {
            kind: "speed".into(),
            t: 3.0,
            dur: 4.0,
            rate: 2.0,
            ..Default::default()
        }],
        &[],
        &[naivepost::timeline::Recording {
            base: "take-a".into(),
            start: 0.0,
            end: 20.0,
        }],
        Some((4.0, 8.0)),
        None,
        1,
        &Default::default(),
        pps,
        0.0,
        0.0,
    );
    let height = tracks::band_height_px(&scene, tracks::THUMB_DEFAULT_PX).ceil() as i32;
    let width = 120i32;
    let mut surface =
        cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).expect("surface");
    {
        let cr = cairo::Context::new(&surface).expect("context");
        tracks::paint_at(
            &cr,
            &scene,
            width as f64,
            height as f64,
            tracks::THUMB_DEFAULT_PX,
        );
    }
    let data = surface.data().expect("read back").to_vec();
    let stride = surface.stride() as usize;
    let at = |x: i32, y: i32| -> (u8, u8, u8) {
        let base = y as usize * stride + x as usize * 4;
        (data[base + 2], data[base + 1], data[base])
    };
    // cairo composites over whatever was there: the band's ground, then the tint at its own alpha.
    let over = |tint: (f64, f64, f64), alpha: f64, ground: (f64, f64, f64)| {
        let mix = |c: f64, g: f64| (c * alpha + g * (1.0 - alpha)) * 255.0;
        (
            mix(tint.0, ground.0) as u8,
            mix(tint.1, ground.1) as u8,
            mix(tint.2, ground.2) as u8,
        )
    };
    let close = |got: (u8, u8, u8), want: (u8, u8, u8), what: &str| {
        let worst = [(got.0, want.0), (got.1, want.1), (got.2, want.2)]
            .iter()
            .map(|(got, want)| (*got as i32 - *want as i32).abs())
            .max()
            .unwrap_or(0);
        assert!(
            worst <= 3,
            "{what}: painted {got:?}, catalogue says {want:?}"
        );
    };
    let x_at = |t: f64| tracks::band_x(&scene, t).round() as i32;
    let y_selection = (naivepost::cut_trim::RULER_H + 6.0) as i32;
    // The kept bar at 9 s: in the 2..10 s scene, outside the 4..8 s selection, clear of its ✕ and grips.
    close(
        at(x_at(9.0), y_selection),
        over(colours::KEPT_TINT, 0.4, colours::BAND_GROUND),
        "the kept bar's green",
    );
    // The selection's ends paint a column each (§D's `selection.in`/`out`), read below the row's name plate.
    let y_pictures = (naivepost::cut_trim::RULER_H
        + naivepost::ui::cut_tracks::SELECTION_BAND_PX
        + naivepost::fx_lane::lane_height_px(naivepost::fx_lane::row_count(&scene.fx))
        + 20.0) as i32;
    // The effect lane is its own band (`layout.effectRowPx`) between the selection band and the first picture row.
    let y_effects = (naivepost::cut_trim::RULER_H
        + row("layout.selBandPx")
            .trim_end_matches(" px")
            .parse::<f64>()
            .unwrap()
        + 4.0) as i32;
    close(
        at(x_at(4.0) + 1, y_pictures),
        over(colours::MARK_IN_GREEN, 1.0, colours::FILM_GROUND),
        "the in mark's green",
    );
    close(
        at(x_at(8.0) + 1, y_pictures),
        over(colours::MARK_OUT_RED, 1.0, colours::FILM_GROUND),
        "the out mark's red",
    );
    close(
        at(x_at(5.0), y_effects),
        over(
            (0.92, 0.42, 0.6),
            naivepost::fx_lane::WASH_ALPHA,
            colours::GROUND,
        ),
        "the speed's rose wash",
    );
    // Away from every mark the picture row shows the recording's own ground.
    close(
        at(x_at(11.0), y_pictures),
        over(colours::FILM_GROUND, 1.0, colours::GROUND),
        "the recording's film ground, uninked",
    );
}
