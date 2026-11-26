//! F2.5 Hush and mix (spec/05-cut.md), what the preview hears, against `naivepost::cut_hear`; and §05-cut#8 bullet 2,
//! what the preview says about its sound.

use naivepost::cut::{Fx, Seg};
use naivepost::cut_hear as hear;
use naivepost::preview;

fn scene(s: f64, e: f64) -> Seg {
    Seg {
        s,
        e,
        ..Default::default()
    }
}

/// S1: the scene under the line decides; a second the cut removed, or another scene's end excludes, answers nothing.
#[test]
fn f2_5_s1_the_scene_under_the_line_is_what_decides() {
    let segs = [scene(0.0, 30.0), scene(40.0, 70.0)];
    assert_eq!(
        hear::scene_at(&segs, 12.0),
        Some(0),
        "the first scene covers its own seconds"
    );
    assert_eq!(
        hear::scene_at(&segs, 55.0),
        Some(1),
        "and the second its own"
    );
    assert_eq!(
        hear::scene_at(&segs, 34.0),
        None,
        "a removed second decides nothing"
    );
    assert_eq!(
        hear::scene_at(&segs, 30.0),
        None,
        "a scene's end is exclusive"
    );
}

#[test]
fn f2_5_s2_the_footages_own_sound_is_muted_by_property() {
    assert!(
        hear::footage_sound_heard(&scene(0.0, 30.0)),
        "heard unless the scene says otherwise"
    );
    let silent = Seg {
        mute: true,
        ..scene(0.0, 30.0)
    };
    assert!(!hear::footage_sound_heard(&silent), "its own tick mutes it");

    // The same flag on an insert is its "play it SILENT" tick (F2.7): the question is identical.
    let card = Seg {
        ins: "sting.mp4".into(),
        ..Default::default()
    };
    assert!(
        hear::footage_sound_heard(&card),
        "a sting's sound plays unless it was muted"
    );
    assert!(
        !hear::footage_sound_heard(&Seg {
            ins: "sting.mp4".into(),
            mute: true,
            ..Default::default()
        }),
        "and not when it was"
    );
}

#[test]
fn f2_5_s5_no_volume_effect_leaves_the_sound_alone() {
    assert_eq!(
        hear::gain_under(&[], 5.0),
        1.0,
        "no effect over it, no change to it"
    );

    let zoom = Fx {
        kind: "zoom".into(),
        t: 0.0,
        dur: 10.0,
        gain: 0.2,
        ..Default::default()
    };
    assert_eq!(
        hear::gain_under(&[zoom], 5.0),
        1.0,
        "a zoom says nothing about loudness"
    );

    let quiet = Fx {
        kind: "volume".into(),
        t: 10.0,
        dur: 10.0,
        gain: 0.5,
        ..Default::default()
    };
    assert_eq!(
        hear::gain_under(std::slice::from_ref(&quiet), 15.0),
        0.5,
        "half as loud across its seconds"
    );
    assert_eq!(
        hear::gain_under(std::slice::from_ref(&quiet), 9.9),
        1.0,
        "and untouched before them"
    );
    assert_eq!(
        hear::gain_under(&[quiet], 20.0),
        1.0,
        "or after them: its end is exclusive"
    );
}

#[test]
fn f2_5_s5_two_volume_effects_multiply_and_fade() {
    let half = Fx {
        kind: "volume".into(),
        t: 0.0,
        dur: 10.0,
        gain: 0.5,
        ..Default::default()
    };
    let double = Fx {
        kind: "volume".into(),
        t: 0.0,
        dur: 10.0,
        gain: 2.0,
        ..Default::default()
    };
    assert_eq!(
        hear::gain_under(&[half, double], 5.0),
        1.0,
        "×0.5 and ×2 over one another is the recorded level"
    );

    let fade = Fx {
        kind: "volume".into(),
        t: 0.0,
        dur: 10.0,
        gain: 0.5,
        trans: 2.0,
        ..Default::default()
    };
    assert_eq!(
        hear::gain_under(std::slice::from_ref(&fade), 0.5),
        0.875,
        "a quarter in to the ramp: ×0.5 is ×0.875 there"
    );
    assert_eq!(
        hear::gain_under(std::slice::from_ref(&fade), 2.0),
        0.5,
        "the ramp is over, the gain holds"
    );
    assert_eq!(
        hear::gain_under(&[fade], 10.5),
        1.0,
        "and it is gone past the effect"
    );

    // P.eng.maxGain caps what the property will take.
    assert_eq!(hear::MAX_GAIN, 10.0);
    let loud = Fx {
        kind: "volume".into(),
        t: 0.0,
        dur: 10.0,
        gain: 100.0,
        ..Default::default()
    };
    assert_eq!(
        hear::gain_under(&[loud], 5.0),
        hear::MAX_GAIN,
        "held to what the volume property accepts"
    );

    let row = crate::common::params::find("P.eng.maxGain").expect("the ceiling is catalogued");
    assert_eq!(row.spelled, "10", "§10 spells it as a whole number");
    assert_eq!(
        row.from, "fx_record::gain_ceiling",
        "the ceiling's one owner is the record rule both the preview and the render ask"
    );
}

/// S5: the rate follows the speed effect under the line, 1 with none, and a stop is not a rate.
#[test]
fn f2_5_s5_the_rate_follows_the_speed_effect_under_the_line() {
    assert_eq!(
        hear::rate_under(&[], 5.0),
        1.0,
        "no speed effect, the session's own clock"
    );

    let fast = Fx {
        kind: "speed".into(),
        t: 10.0,
        dur: 10.0,
        rate: 2.0,
        ..Default::default()
    };
    assert_eq!(
        hear::rate_under(std::slice::from_ref(&fast), 15.0),
        2.0,
        "a slowed or sped stretch is slow or fast to watch"
    );
    assert_eq!(
        hear::rate_under(std::slice::from_ref(&fast), 9.0),
        1.0,
        "outside its seconds nothing changes"
    );

    // A stop is an overlay in the preview: the footage under the still runs on at full speed.
    let stop = Fx {
        kind: "stop".into(),
        t: 10.0,
        dur: 5.0,
        ..Default::default()
    };
    assert_eq!(
        hear::rate_under(&[stop], 12.0),
        1.0,
        "a freeze has no observable rate"
    );

    // Two speeds over one second: the preview takes the first; the render's averaging is F5's.
    let slow = Fx {
        kind: "speed".into(),
        t: 10.0,
        dur: 10.0,
        rate: 0.5,
        ..Default::default()
    };
    assert_eq!(
        hear::rate_under(&[fast, slow], 15.0),
        2.0,
        "the first covering speed answers"
    );
}

/// S6: one preview volume shared by every preview, changing nothing rendered.
#[test]
fn f2_5_s6_one_preview_volume_shared_by_every_preview() {
    let mut volume = hear::PreviewVolume::new();
    assert_eq!(
        volume.value(),
        1.0,
        "full travel until somebody says otherwise"
    );

    volume.set_percent(40.0);
    assert_eq!(
        volume.value(),
        0.4,
        "the slider is 0..100, the property 0..1"
    );
    assert_eq!(
        volume.percent(),
        40.0,
        "and every other slider mirrors this number back"
    );

    volume.set_percent(-5.0);
    assert_eq!(
        volume.value(),
        0.0,
        "below nought is silence, not a negative gain"
    );
    volume.set_percent(137.0);
    assert_eq!(volume.value(), 1.0, "past full travel is full travel");

    assert_eq!(
        hear::VOLUME_TIP,
        "preview volume — the players only; nothing that is rendered, and the same setting wherever it is shown",
        "spec/inventory/cut.md's wording: the players only, never the render"
    );
}

#[test]
fn f2_5_s6_the_slider_and_the_cut_multiplied_and_capped() {
    assert_eq!(
        hear::mix_gain(0.5, 0.5),
        0.25,
        "half the room under half the cut"
    );
    assert_eq!(
        hear::mix_gain(1.0, 100.0),
        hear::MAX_GAIN,
        "the ceiling, however loud the ask"
    );
    assert_eq!(
        hear::mix_gain(-1.0, 2.0),
        0.0,
        "a slider below nought stays silence, not a phase flip"
    );
}

/// §05-cut#8: each change of the footage's own mute logs one line naming the reason, verbatim.
#[test]
fn sec_05_cut_8_details_confirmed_against_the_code_verification_pass_s2_each_change_logs_one_line()
{
    assert_eq!(
        preview::sound_change(false, true, preview::MuteReason::NotHeard),
        Some(">>> preview: the footage's own sound is heard again".to_string())
    );
    assert_eq!(
        preview::sound_change(true, false, preview::MuteReason::OverPicture),
        Some(">>> preview: the footage's own sound is muted -- a card or a stop stands over the picture".to_string())
    );
    assert_eq!(
        preview::sound_change(true, false, preview::MuteReason::NotHeard),
        Some(">>> preview: the footage's own sound is muted -- the scene under the line does not hear it".to_string())
    );
    // The reason a card gives outranks the scene's own hush when both hold — it is the one visible on the band.
    let over = preview::MuteReason::OverPicture;
    assert!(preview::sound_change(true, false, over)
        .expect("a mute is a change")
        .contains("a card or a stop"));

    // One line per change: a caller ticking every 100 ms logs nothing while nothing changes.
    assert_eq!(
        preview::sound_change(true, true, preview::MuteReason::NotHeard),
        None
    );
    assert_eq!(preview::sound_change(false, false, over), None);
    let mut logged = 0;
    let mut heard = true;
    for _ in 0..8 {
        if let Some(line) = preview::sound_change(heard, false, over) {
            assert!(line.starts_with(">>> preview:"));
            logged += 1;
            heard = false;
        }
    }
    assert_eq!(logged, 1, "one change, one line");
}

/// §05-cut#8: gain and mute go to an app-owned element; the stream volume is reset to full once, at build.
#[test]
fn sec_05_cut_8_details_confirmed_against_the_code_verification_pass_s2_the_gain_is_app_owned() {
    assert!(
        preview::volume_is_app_owned(),
        "the element the slider moves belongs to this app"
    );
    // Written once: a per-play write would leave this session's loudness on the sound server for other programs.
    assert_eq!(
        preview::reset_stream_volume(false),
        Some(preview::STREAM_VOLUME)
    );
    assert_eq!(preview::STREAM_VOLUME, 1.0);
    let mut reset_done = false;
    let mut writes = 0;
    for _ in 0..5 {
        if let Some(full) = preview::reset_stream_volume(reset_done) {
            assert_eq!(full, preview::STREAM_VOLUME);
            reset_done = true;
            writes += 1;
        }
    }
    assert_eq!(writes, 1, "reset to full once at build, not per play");
}

/// §05-cut#8: a failing pipeline logs, points the status at it, and a mix lane names the recording that dropped.
#[test]
fn sec_05_cut_8_details_confirmed_against_the_code_verification_pass_s2_a_failing_pipeline_names_itself(
) {
    assert_eq!(
        preview::playback_failure("Cut", "no sink for audio/x-raw"),
        "!!! Cut: playback failed \u{2014} no sink for audio/x-raw"
    );
    assert_eq!(
        preview::playback_status("Cut"),
        "Cut would not play \u{2014} see log"
    );
    assert_eq!(
        preview::playback_failure("Prepare", "GStreamer said: not negotiated"),
        "!!! Prepare: playback failed \u{2014} GStreamer said: not negotiated"
    );
}
