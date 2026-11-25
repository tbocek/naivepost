//! §06-effects §9 where recordings overlap: one test per row of its table and per MUST-agree bullet.

use naivepost::cut::{Fx, Seg};
use naivepost::cut_effects_pass::{self as pass, Call};
use naivepost::cut_hear;
use naivepost::effect_details;
use naivepost::effect_overlap as overlap;
use naivepost::fx_lane;
use naivepost::fx_record::{self};
use naivepost::render_fx;
use naivepost::tools::clips::Clips;

fn scene(row: i32, s: f64, e: f64) -> Seg {
    Seg {
        s,
        e,
        cam: row,
        ..Default::default()
    }
}

/// A spliced insert: its own picture, no footage for an effect to sit on.
fn card() -> Seg {
    Seg {
        s: 0.0,
        e: 0.0,
        ins: "project:assets/tier.svg".into(),
        dur: 5.0,
        ..Default::default()
    }
}

fn kind(kind: &str, t: f64, dur: f64) -> Fx {
    Fx {
        kind: kind.into(),
        t,
        dur,
        ..Default::default()
    }
}

fn zoom(t: f64, dur: f64, cam: i32) -> Fx {
    Fx {
        cam,
        ..kind("zoom", t, dur)
    }
}

fn speed(t: f64, dur: f64, rate: f64, snd: &str) -> Fx {
    Fx {
        rate,
        snd: snd.into(),
        ..kind("speed", t, dur)
    }
}

#[test]
fn sec_06_effects_7_rules_s_lens_switch_ends_a_zoom_and_says_so() {
    let framed = zoom(2.0, 8.0, 1);
    let crossed = [scene(1, 0.0, 10.0), scene(0, 10.0, 20.0)];
    assert_eq!(
        overlap::trim_at_lens_switch(&framed, &crossed),
        Some((8.0, 0))
    );
    assert_eq!(
        overlap::lens_switch(framed.t, framed.cam),
        format!(
            "the zoom at {} was framed on camera 1 \u{2014} it no longer applies here",
            cut_hear::scene_clock(framed.t)
        )
    );

    let single = [scene(1, 0.0, 30.0)];
    assert_eq!(
        overlap::trim_at_lens_switch(&zoom(2.0, 8.0, 1), &single),
        None
    );

    // A crossing band that would be left under P.eng.effectMinSurvivingSeconds keeps its length.
    let tight = [scene(1, 0.0, 10.0), scene(0, 10.0, 20.0)];
    assert_eq!(
        overlap::trim_at_lens_switch(&zoom(9.5, 4.0, 1), &tight),
        None,
        "0.5 s of surviving zoom is under the floor"
    );
}

#[test]
fn sec_06_effects_9_where_recordings_overlap_s2_a_lens_switch_under_a_zoom_is_said_and_the_zoom_stops(
) {
    assert_eq!(cut_hear::scene_clock(65.0), "1:05");
    let said = overlap::lens_switch(65.0, 2);
    assert_eq!(
        said,
        format!(
            "the zoom at {} was framed on camera 2 \u{2014} it no longer applies here",
            cut_hear::scene_clock(65.0)
        )
    );
    // §9 writes the sentence with an em dash.
    assert!(said.contains('\u{2014}'), "{said}");

    let framed = zoom(0.0, 5.0, 1);
    assert!(
        overlap::zoom_stops_at_the_cut(&framed, 1, 0),
        "a cut to another row ends the band"
    );
    assert!(
        !overlap::zoom_stops_at_the_cut(&framed, 1, 1),
        "the same row is not a lens switch"
    );
    // Text is composed after the camera, so it has no camera to lose.
    assert!(!overlap::zoom_stops_at_the_cut(
        &kind("text", 0.0, 5.0),
        1,
        0
    ));
}

#[test]
fn sec_06_effects_9_where_recordings_overlap_s3_a_stop_at_a_dropped_second_is_refused_where_it_is_placed(
) {
    assert_eq!(overlap::place_stop(5.0, &[scene(0, 0.0, 10.0)]), Ok(()));

    // A card brings its own picture: no recording frame to freeze on it.
    let refused = overlap::place_stop(2.0, &[card()]);
    assert!(refused.is_err());
    let reason = refused.unwrap_err();
    assert!(reason.contains(&cut_hear::scene_clock(2.0)), "{reason}");
    assert!(reason.contains("nothing can be held on it"), "{reason}");

    let dropped = overlap::place_stop(15.0, &[scene(0, 0.0, 10.0), scene(0, 20.0, 30.0)]);
    assert!(dropped.is_err());
    assert!(dropped.unwrap_err().contains(&cut_hear::scene_clock(15.0)));

    // The second camera is fine: a stop's frame comes from the lens of the scene holding t.
    assert_eq!(overlap::place_stop(5.0, &[scene(1, 0.0, 10.0)]), Ok(()));

    // A stop is a speed whose rate is 0 (§06 §1 has no stop kind).
    let stopped = speed(5.0, 2.0, 0.0, "");
    assert!(fx_record::is_stop(&stopped));
}

#[test]
fn sec_06_effects_9_where_recordings_overlap_s4_pitch_is_previewed_as_the_render_plays_it() {
    assert!(
        overlap::preview_plays_pitch_as_render(""),
        "the default answer is sound sped with the picture"
    );
    assert!(overlap::preview_plays_pitch_as_render("pitch"));

    // `mute` is the other way round: the render joins the preview.
    assert!(!overlap::preview_plays_pitch_as_render("mute"));
    // One expression over the bed, not one hush per camera.
    assert_eq!(
        render_fx::mute_expr(&[(2.0, 4.0)]),
        "volume=0:enable='between(t\\,2\\,4)'"
    );
    assert!(fx_lane::mute_silences_the_preview("mute"));

    for snd in ["", "pitch", "mute"] {
        assert_eq!(overlap::says_render_only(snd), None, "{snd}");
    }
}

#[test]
fn sec_06_effects_9_where_recordings_overlap_s5_own_and_scene_say_the_render_only() {
    for snd in ["own", "scene"] {
        assert_eq!(
            overlap::says_render_only(snd),
            Some("sound at 1\u{d7} in the render only"),
            "{snd}"
        );
    }

    for snd in ["", "pitch", "mute"] {
        assert!(fx_lane::previewable_sound(snd), "{snd} is playable");
    }
    for snd in ["own", "scene"] {
        assert!(!fx_lane::previewable_sound(snd), "{snd} needs two clocks");
    }

    assert_eq!(fx_lane::SOUND_DIP_SECONDS, 0.15); // P.eng.soundDipSeconds
    assert_eq!(
        effect_details::dip_each_side(),
        fx_lane::SOUND_DIP_SECONDS / 2.0
    );
}

#[test]
fn sec_06_effects_9_where_recordings_overlap_s6_a_mute_or_a_stop_silences_the_whole_bed() {
    // Two spans, one enable expression: the whole bed, every lane at once.
    let expr = render_fx::mute_expr(&[(2.0, 4.0), (7.0, 9.0)]);
    assert_eq!(
        expr,
        "volume=0:enable='between(t\\,2\\,4)+between(t\\,7\\,9)'"
    );
    let single = render_fx::mute_expr(&[(2.0, 4.0)]);
    assert_eq!(
        expr,
        single.replace(
            "between(t\\,2\\,4)",
            "between(t\\,2\\,4)+between(t\\,7\\,9)"
        )
    );

    assert!(fx_lane::mute_silences_the_preview("mute"));
    assert!(!fx_lane::mute_silences_the_preview(""));
}

#[test]
fn sec_06_effects_9_where_recordings_overlap_s9_preview_and_render_agree_on_the_camera_and_on_the_frame(
) {
    // A form open shows the lens, not the watched row.
    assert_eq!(overlap::preview_camera(true, Some(2), 0), 0);
    assert_eq!(
        overlap::preview_camera(false, Some(2), 0),
        2,
        "with no form open the click stands"
    );
    assert_eq!(
        overlap::preview_camera(false, None, 0),
        0,
        "and nothing watched yet is the lens"
    );

    // Aspect "source" is the first footage clip's shape, never the camera playing.
    let (first, playing) = ((1920, 1080), (1080, 1920));
    assert_eq!(
        render_fx::frame_box("source", first.0, first.1),
        (1920, 1080)
    );
    assert_ne!(
        render_fx::frame_box("source", playing.0, playing.1),
        (1920, 1080)
    );
}

#[test]
fn sec_06_effects_9_where_recordings_overlap_s10_the_model_passes_know_no_cameras_or_lanes() {
    assert_eq!(overlap::SUGGESTED_ROW, 0);
    let (cx, cy, height) = overlap::suggested_zoom_is_centred();
    assert_eq!((cx, cy), (0.5, 0.5));
    assert_eq!(
        height,
        pass::ZOOM_HEIGHT,
        "the height is the placement pass's own number"
    );
    assert_eq!(pass::ZOOM_HEIGHT, 0.6); // effects.proposedZoomHeight

    // No row named lands on the first; a volume with no lane is a gain on the whole bed.
    let clips = Clips::new(&[(1, 0.0, 10.0), (2, 10.0, 10.0)]);
    let suggested_zoom = pass::place(
        &clips,
        &[Call {
            clip: 1,
            kind: "zoom".into(),
            start: 1.0,
            end: 4.0,
            gain: None,
            ..Default::default()
        }],
    );
    let zoomed = &suggested_zoom.effects[0];
    assert_eq!(zoomed.cam, overlap::SUGGESTED_ROW);
    assert_eq!(
        (zoomed.cx, zoomed.cy, zoomed.hf),
        (Some(0.5), Some(0.5), Some(pass::ZOOM_HEIGHT))
    );

    let suggested_volume = pass::place(
        &clips,
        &[Call {
            clip: 1,
            kind: "volume".into(),
            start: 1.0,
            end: 4.0,
            gain: Some(0.5),
            ..Default::default()
        }],
    );
    let gained = &suggested_volume.effects[0];
    assert_eq!(gained.cam, overlap::SUGGESTED_ROW);
    assert!(fx_record::rides_whole_bed(gained));
}
