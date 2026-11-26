//! §06-effects#6-parameters-used: every number §6 lists is read where it takes effect, so retuning its owner
//! moves the lane, the encoded clips, the `volume=` gain and the reply cap.

use crate::common::params;
use naivepost::{
    cut::Fx, cut_effects_pass as effects_pass, cut_speed, fx_lane, fx_record, render_fx,
};

use crate::common;
use common::anywhere;

fn speed(t: f64, dur: f64, rate: f64, ramp: f64) -> Fx {
    Fx {
        kind: "speed".into(),
        t,
        dur,
        rate,
        trans: ramp,
        tout: ramp,
        ..Default::default()
    }
}

fn volume(t: f64, dur: f64, gain: f64) -> Fx {
    Fx {
        kind: "volume".into(),
        t,
        dur,
        gain,
        ..Default::default()
    }
}

/// §6's "lane height 26": the catalogue names the lane-drawer as owner, not a copy in the timeline module.
#[test]
fn sec_06_effects_6_parameters_used_s1_lane_height_has_one_owner() {
    let row = anywhere("layout.effectRowPx");
    assert_eq!(
        row.from, "fx_lane::lane_height_px",
        "the row must name the function the lane sizes itself with, not a constant beside it"
    );
    assert_eq!(fx_lane::lane_height_px(1), 26.0);
    assert_eq!(
        fx_lane::lane_height_px(3),
        78.0,
        "rows multiply the one number"
    );
    // An empty lane still costs a row (§2).
    assert_eq!(fx_lane::lane_height_px(0), 26.0);
}

/// `P.machine.maxProposedEffects`: at the cap the answer stands; one past is refused and said like a failed ask.
#[test]
fn sec_06_effects_6_parameters_used_s4_the_cap_is_compared_against_a_reply() {
    let cap = effects_pass::MAX_PROPOSED_EFFECTS;
    let at_cap: Vec<Fx> = (0..cap)
        .map(|i| Fx {
            kind: "zoom".into(),
            t: i as f64,
            dur: 2.0,
            ..Default::default()
        })
        .collect();
    assert_eq!(effects_pass::proposed_effect_count(&at_cap), cap);
    assert!(effects_pass::effect_cap_allows(
        effects_pass::proposed_effect_count(&at_cap)
    ));
    let over = {
        let mut more = at_cap.clone();
        more.push(Fx {
            kind: "zoom".into(),
            t: cap as f64,
            dur: 2.0,
            ..Default::default()
        });
        more
    };
    assert!(!effects_pass::effect_cap_allows(
        effects_pass::proposed_effect_count(&over)
    ));
    let verdict = effects_pass::effect_cap_allows_reply(&over);
    assert!(
        !verdict.allowed,
        "a reply past the cap must be refused, not placed"
    );
    assert!(
        verdict.reason.contains("maxProposedEffects") || verdict.reason.contains("cap"),
        "the refusal says which bound it hit: {:?}",
        verdict.reason
    );
    let ok = effects_pass::effect_cap_allows_reply(&at_cap);
    assert!(ok.allowed, "exactly the cap is allowed: {ok:?}");
}

#[test]
fn sec_06_effects_6_parameters_used_s5_each_row_names_the_module_that_reads_it() {
    let reads: &[(&str, &str)] = &[
        ("P.eng.minClipSeconds", "tools::cutpass::MIN_CLIP_SECONDS"),
        ("P.policy.speedGapSeconds", "cut_speed_pass::GAP_SECONDS"),
        ("P.machine.captionBatch", "cut_captions::BATCH"),
        (
            "P.policy.captionMinSeconds",
            "tools::clips::CAPTION_MIN_SECONDS",
        ),
        (
            "P.eng.effectMinSurvivingSeconds",
            "cut_clamp::MIN_SURVIVING_SECONDS",
        ),
        ("P.eng.minRate", "cut_speed::MIN_RATE"),
        ("P.eng.maxRate", "cut_speed::MAX_RATE"),
        ("P.eng.rampStepSeconds", "cut_speed::RAMP_STEP_SECONDS"),
        ("P.eng.maxGain", "fx_record::gain_ceiling"),
        ("layout.effectRowPx", "fx_lane::lane_height_px"),
        ("layout.snapPx", "cut_select::SNAP_PX"),
        ("effects.snapPx", "fx_text::SNAP_PX"),
        ("effects.previewRasterPx", "fx_svg::PREVIEW_RASTER_PX"),
        ("card.bakeFps", "cut_cards::BAKE_FPS"),
        (
            "effects.markedBandMinSeconds",
            "cut_speed::MIN_MARKED_SECONDS",
        ),
    ];
    for (id, from) in reads {
        let row = anywhere(id);
        assert_eq!(
            row.from, *from,
            "{id} must be catalogued from the rule that reads it"
        );
    }
    assert_eq!(anywhere("card.bakeFps").spelled, "25");
    assert_eq!(anywhere("effects.previewRasterPx").spelled, "512");
    assert_eq!(anywhere("P.eng.maxGain").spelled, "10");
    assert_eq!(anywhere("layout.effectRowPx").spelled, "26");
    assert_eq!(anywhere("P.machine.captionBatch").spelled, "5");
    assert_eq!(naivepost::fx_zoom::MIN_SECONDS, 0.4);
    assert_eq!(naivepost::fx_text::MIN_SECONDS, 0.3);
    assert_eq!(naivepost::fx_label::MIN_SECONDS, 0.4);
    assert_eq!(naivepost::fx_volume::MIN_SECONDS, 0.1);
    assert_eq!(cut_speed::MIN_MARKED_SECONDS, 0.2);
    assert_eq!(naivepost::fx_svg::PREVIEW_RASTER_PX, 512.0);
    assert_eq!(params::effects().len().cmp(&0), std::cmp::Ordering::Greater);
}

/// `produce_exec::plan` calls `cut_speed_split::sped_segs` first, so these four numbers decide clips and rates.
#[test]
fn sec_06_effects_6_parameters_used_s6_the_speed_bounds_reach_the_clip_list_the_encoder_gets() {
    use naivepost::cut_speed_split as split;
    let seg = naivepost::cut::Seg {
        s: 0.0,
        e: 40.0,
        ..Default::default()
    };

    // (a) Past P.eng.maxRate: `steps_of` clamps before any stair is counted, so no piece carries it to `setpts`.
    let wild = split::sped_segs(std::slice::from_ref(&seg), &[speed(0.0, 20.0, 500.0, 0.0)]);
    assert!(!wild.is_empty(), "a sped scene still yields clips");
    for piece in &wild {
        if piece.rate > 0.0 {
            assert!(
                (cut_speed::MIN_RATE..=cut_speed::MAX_RATE).contains(&piece.rate),
                "piece rate {} escaped P.eng.minRate..=maxRate",
                piece.rate
            );
        }
    }
    assert!(
        wild.iter()
            .any(|p| p.rate > 0.0 && p.rate <= cut_speed::MAX_RATE),
        "the sped pieces carry a clamped rate: {:?}",
        wild.iter().map(|p| p.rate).collect::<Vec<_>>()
    );

    // (b) P.eng.rampStepSeconds: every stair holds that long, so a long ramp makes more clips than no ramp.
    let ramped = split::sped_segs(std::slice::from_ref(&seg), &[speed(0.0, 30.0, 8.0, 9.0)]);
    let flat = split::sped_segs(std::slice::from_ref(&seg), &[speed(0.0, 30.0, 8.0, 0.0)]);
    assert!(
        ramped.len() > flat.len(),
        "a ramped speed cuts more clips than a flat one: {} vs {}",
        ramped.len(),
        flat.len()
    );
    for piece in &ramped {
        let seconds =
            (piece.e - piece.s) / cut_speed::applied_rate(piece.rate).max(cut_speed::MIN_RATE);
        assert!(
            seconds + 1e-9 >= cut_speed::RAMP_STEP_SECONDS || piece.rate == 0.0,
            "a stair shorter than P.eng.rampStepSeconds reached the clip list: {piece:?}"
        );
    }

    // (c) P.eng.minClipSeconds: a sliver thinner than the floor at a scene border is not encoded.
    assert_eq!(naivepost::tools::cutpass::MIN_CLIP_SECONDS, 0.5);
    let sliver = split::sped_segs(
        std::slice::from_ref(&naivepost::cut::Seg {
            s: 0.0,
            e: 10.0,
            ..Default::default()
        }),
        &[speed(9.8, 0.1, 4.0, 0.0)],
    );
    for piece in &sliver {
        let on_screen =
            (piece.e - piece.s) / cut_speed::applied_rate(piece.rate).max(cut_speed::MIN_RATE);
        assert!(
            on_screen + 1e-9 >= naivepost::tools::cutpass::MIN_CLIP_SECONDS,
            "a piece under P.eng.minClipSeconds survived the split: {piece:?} ({on_screen} s)"
        );
    }
    let untouched = split::sped_segs(std::slice::from_ref(&seg), &[]);
    assert_eq!(untouched.len(), 1, "no speed effect, no split");
    assert_eq!(untouched[0].rate, 0.0, "unstamped means plain footage");
}

/// §6's maxGain (10): `for_clip`'s audio chain is spliced straight into the encode, so the ceiling must be in it.
#[test]
fn sec_06_effects_6_parameters_used_s7_max_gain_reaches_the_encode_filter() {
    let scratch = std::env::temp_dir().join(format!("np-06e6-gain-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let fx = vec![volume(0.0, 4.0, 99.0)];
    let clip = naivepost::produce_render::Clip {
        no: 1,
        seg_s: 0.0,
        on_screen: 4.0,
        rate: 1.0,
        frame: (1920, 1080),
        src: (1920, 1080),
        fx: fx.clone(),
        scratch: scratch.clone(),
        ..Default::default()
    };
    let built = naivepost::produce_fx_chain::for_clip(&clip, &fx, clip.src, &scratch);
    let audio = built.audio.join(",");
    assert!(
        audio.contains("volume="),
        "the clip's audio chain carries the volume filter: {audio}"
    );
    assert!(
        audio.contains(&format!("{:.4}", fx_record::gain_ceiling())),
        "the gain ffmpeg is asked for is the ceiling: {audio}"
    );
    assert!(
        !audio.contains("98.0000"),
        "an ask over the ceiling must not reach the filter: {audio}"
    );
    // Silence stays silence: 0 is 0, not a clamp's floor.
    let quiet_fx = vec![volume(0.0, 4.0, 0.0)];
    let quiet_clip = naivepost::produce_render::Clip {
        fx: quiet_fx.clone(),
        ..clip.clone()
    };
    let quiet = naivepost::produce_fx_chain::for_clip(&quiet_clip, &quiet_fx, clip.src, &scratch);
    let cues = render_fx::all_gain_cues(&quiet_fx, 0.0, 1.0, 4.0);
    assert_eq!(cues.len(), 1, "a hush is still a cue");
    assert_eq!(
        cues[0].gain, 0.0,
        "P.eng.maxGain clamps the top, never the bottom"
    );
    assert!(
        !quiet.audio.is_empty(),
        "the hush reaches the audio chain too"
    );
    let _ = std::fs::remove_dir_all(&scratch);
}
