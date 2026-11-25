//! F3.6 Volume by hand — 06-effects F3.6 S1–S5 with inventory/effects §A.6: no geometry, so every check is a string
//! or a number; floats go through a tolerance as `0.2` and `0.1` are not exact in binary.

use naivepost::cut::Fx;
use naivepost::cut_hear;
use naivepost::cut_speed;
use naivepost::fx_record::{self};
use naivepost::fx_volume::{self, Pressed};
use naivepost::fx_zoom;
use naivepost::tools;

use crate::common;
use common::assert_close;

/// `gain` is what the file stores: a linear multiplier, not the form's percent.
fn vol(gain: f64, t: f64, dur: f64, fade: f64) -> Fx {
    Fx {
        kind: "volume".into(),
        t,
        dur,
        gain,
        trans: fade,
        tout: fade,
        ..Default::default()
    }
}

/// The form as Apply would receive it.
fn form(percent: f64, dur: f64, trans: f64, tout: f64) -> fx_volume::Form {
    fx_volume::Form {
        t: 12.0,
        percent,
        dur,
        trans,
        tout,
        curve: fx_zoom::CURVE_CHOICES[0].to_string(),
    }
}

/// S1: the marked band wins, then the red line, then the refusal; under [`cut_speed::MIN_MARKED_SECONDS`] a band
/// is a click that slipped and the line answers.
#[test]
fn f3_6_s1_a_band_or_a_line_and_neither_refuses() {
    let band = fx_volume::press(Some((30.0, 47.5)), None);
    assert_eq!(band, Pressed::Stretched { t: 30.0, dur: 17.5 });

    assert_eq!(fx_volume::press(Some((47.5, 30.0)), None), band);

    // The floor itself counts as a band; `30.2 - 30.0` would be a hair under it.
    let (from, to) = (30.0, 30.0 + cut_speed::MIN_MARKED_SECONDS);
    assert_eq!(
        fx_volume::press(Some((from, to)), None),
        Pressed::Stretched {
            t: from,
            dur: to - from
        }
    );

    assert_eq!(
        fx_volume::press(Some((30.0, 30.1)), Some(12.0)),
        Pressed::LoudAtLine
    );
    assert_eq!(fx_volume::press(Some((30.0, 30.1)), None), Pressed::Refused);

    assert_eq!(fx_volume::press(None, Some(12.0)), Pressed::LoudAtLine);
    assert_eq!(
        fx_volume::press(None, Some(0.0)),
        Pressed::LoudAtLine,
        "the first second is a line like any other"
    );

    // Neither — this button's own sentence, not speed's with the noun swapped.
    assert_eq!(fx_volume::press(None, None), Pressed::Refused);
    assert_eq!(
        fx_volume::NO_SECONDS,
        "click a track or mark a stretch first \u{2014} volume needs seconds to work on"
    );
    assert_ne!(
        fx_volume::NO_SECONDS,
        cut_speed::NO_SECONDS,
        "a volume asks in a volume's words"
    );
}

/// S1/S2: before the form is touched, twice as loud over two seconds with quarter-second ramps, and no shape.
#[test]
fn f3_6_s2_the_first_record_is_twice_as_loud_with_quarter_second_ramps() {
    // P.policy.effectDefaultSeconds ("stop/speed/volume/label 2"); §10 has no row for the gain: `effects.defaultGain`.
    assert_close("a line gives two seconds", fx_volume::LINE_SECONDS, 2.0);
    assert_close(
        "P.policy.effectDefaultFades: volume 0.25",
        fx_volume::FADE_SECONDS,
        0.25,
    );
    // §A.6 "defaults gain 2"
    assert_close("effects.defaultGain", fx_volume::DEFAULT_GAIN, 2.0);

    let band = fx_volume::initial(Pressed::Stretched { t: 30.0, dur: 17.5 })
        .expect("a band places something");
    assert_eq!(band.kind, "volume");
    assert_close("the band's own start", band.t, 30.0);
    assert_close("the band's own length", band.dur, 17.5);
    assert_close("twice as loud", band.gain, 2.0);
    assert_close("a ramp in", band.trans, 0.25);
    assert_close("a ramp out", band.tout, 0.25);

    // `initial` cannot know the playhead; `initial_at_line` is the same rule with the line supplied.
    let at = fx_volume::initial_at_line(12.0);
    assert_eq!(at.kind, "volume");
    assert_close("at the line", at.t, 12.0);
    assert_close("P.policy.effectDefaultSeconds", at.dur, 2.0);
    assert_close("twice as loud", at.gain, 2.0);
    assert_close("ramps", at.trans, 0.25);
    assert_close("both ways", at.tout, 0.25);

    // §A.6's "No box, no drag"; a volume rides the whole bed.
    assert_eq!((at.cx, at.cy, at.hf, at.wf), (None, None, None, None));
    assert!(fx_record::rides_whole_bed(&at));
    // No curve chosen, so no `ease` key is written (§06#1: old files stay byte-identical).
    assert_eq!(at.ease, fx_record::LINEAR_EASE);

    assert_eq!(fx_volume::initial(Pressed::Refused), None);
}

/// S3: the title's two seconds, the five fields in §A.6's order, and the help saying why 1000 is the top and nought
/// is allowed.
#[test]
fn f3_6_s3_the_form() {
    // mm_ss pads, so the title reads `Volume 00:12 – 00:16`.
    assert_eq!(
        fx_volume::form_title(12.0, 4.0),
        format!(
            "Volume {} \u{2013} {}",
            tools::mm_ss(12.0),
            tools::mm_ss(16.0)
        )
    );
    assert_eq!(
        fx_volume::form_title(12.0, 4.0),
        "Volume 00:12 \u{2013} 00:16"
    );

    assert_eq!(
        fx_volume::FORM_FIELDS,
        [
            "Volume %",
            "Length (s)",
            "Fade in (s)",
            "Fade out (s)",
            "Curve"
        ]
    );

    // The tooltip's 1000 is playbin's ceiling, read through max_percent() as a const cannot call gain_ceiling().
    assert_close(
        "Volume % tops out at 1000",
        fx_volume::max_percent(),
        1000.0,
    );
    assert_close(
        "and that is the ceiling times 100",
        fx_volume::max_percent(),
        fx_record::gain_ceiling() * 100.0,
    );
    assert!(
        fx_volume::VOLUME_HELP_FULL.contains("up to 1000"),
        "the ceiling is stated where the field is filled in"
    );

    assert_eq!(
        fx_volume::VOLUME_HELP_FULL,
        "how loud these seconds are played, against how they were recorded. 100 is untouched, 50 half as loud, 0 \
         silent, and up to 1000 for a passage recorded too quietly to hear \u{2014} though a passage lifted that far \
         brings its hiss up with it"
    );

    assert_eq!(
        fx_volume::FADE_IN_HELP,
        "0 is the hard step, which on a big change is audible as a click"
    );
    assert_eq!(
        fx_volume::FADE_OUT_HELP,
        "how long it takes to come back to the recorded loudness at the end, on the same terms"
    );

    // The curve list is §A.1's, owned by zoom and borrowed at [`fx_zoom::curve_stored`].
    assert_eq!(fx_zoom::CURVE_CHOICES, ["Linear"]);
}

/// S3: the round trip is exact at every value the tooltip names, and out of range it clamps instead of refusing.
#[test]
fn f3_6_s3b_the_percent_and_the_gain_are_one_number() {
    // (percent, gain): 100 is untouched, 1000 is playbin's ceiling; 0.5 and 5.0 are exact in binary.
    let table = [
        (0.0, 0.0),
        (50.0, 0.5),
        (100.0, 1.0),
        (200.0, 2.0),
        (1000.0, 10.0),
    ];
    for (percent, gain) in table {
        assert_close(
            &format!("{percent} % as a gain"),
            fx_volume::gain_of_percent(percent),
            gain,
        );
        assert_close(
            &format!("{gain} as a percent"),
            fx_volume::percent_of(gain),
            percent,
        );
        assert_close(
            &format!("{percent} % typed, stored and read back"),
            fx_volume::percent_of(fx_volume::gain_of_percent(percent)),
            percent,
        );
        assert_close(
            &format!("{gain} stored, shown and retyped"),
            fx_volume::gain_of_percent(fx_volume::percent_of(gain)),
            gain,
        );
    }

    // 1500 % means "as loud as this goes": clamped at both ends, at the ceiling cut_hear works in.
    assert_close("nought is silence", fx_volume::gain_of_percent(-50.0), 0.0);
    assert_close(
        "the top of the field",
        fx_volume::gain_of_percent(1500.0),
        fx_record::gain_ceiling(),
    );
    assert_close(
        "a stored gain above the ceiling still reads 1000",
        fx_volume::percent_of(100.0),
        1000.0,
    );
    let loud = vol(2.0, 12.0, 4.0, 0.25);
    assert_eq!(fx_volume::percent_label(&loud), "200%");
}

/// S3/S4: the record the form writes back, and nothing else on it.
#[test]
fn f3_6_s4_the_floor_and_the_ceiling() {
    // effects.volumeMinSeconds: 0.1 is not exact in binary, so the accepted case is built from the constant.
    assert_close("effects.volumeMinSeconds", fx_volume::MIN_SECONDS, 0.1);
    assert!(fx_volume::apply(&form(200.0, fx_volume::MIN_SECONDS, 0.25, 0.25)).is_ok());
    assert_eq!(
        fx_volume::apply(&form(200.0, 0.09, 0.25, 0.25)),
        Err(
            "a volume change of 0.09 s is shorter than the shortest one this form takes (0.1) s"
                .to_string()
        )
    );

    // Typed over the top it clamps at the ceiling rather than writing a gain cut_hear would clamp again.
    assert_close(
        "500 % is five times",
        fx_volume::apply(&form(500.0, 4.0, 0.25, 0.25))
            .unwrap()
            .gain,
        5.0,
    );
    assert_close(
        "1500 % is as loud as this goes",
        fx_volume::apply(&form(1500.0, 4.0, 0.25, 0.25))
            .unwrap()
            .gain,
        cut_hear::MAX_GAIN,
    );

    // Two quarter-second ramps over half a second do not fit: §A.2's sharing gives (0.25, 0.25).
    let shared = fx_volume::apply(&form(200.0, 0.5, 1.0, 1.0)).unwrap();
    assert_eq!((shared.trans, shared.tout), (0.25, 0.25));
    assert_eq!(
        (shared.trans, shared.tout),
        cut_speed::clamp_fades(1.0, 1.0, 0.5),
        "one clamp for every form"
    );

    // §A.1's storage: Linear writes no `ease` key, a name this build does not know is kept verbatim.
    assert_eq!(
        fx_volume::apply(&form(200.0, 4.0, 0.25, 0.25))
            .unwrap()
            .ease,
        fx_record::LINEAR_EASE
    );
    assert_eq!(
        fx_volume::apply(&form(200.0, 4.0, 0.25, 0.25))
            .unwrap()
            .ease,
        ""
    );
    let glide = fx_volume::Form {
        curve: "Glide".into(),
        ..form(200.0, 4.0, 0.25, 0.25)
    };
    assert_eq!(fx_volume::apply(&glide).unwrap().ease, "Glide");

    // No words (§1's table marks `text` "–"), no file, no camera row.
    let fx = fx_volume::apply(&form(200.0, 4.0, 0.25, 0.25)).unwrap();
    assert_eq!((fx.text.as_str(), fx.src.as_str()), ("", ""));
    assert_eq!((fx.cx, fx.cy, fx.hf, fx.wf), (None, None, None, None));
    assert_eq!(fx.snd, "");
    assert_eq!(fx.cam, 0);
    assert_eq!(
        (fx.t, fx.dur),
        (12.0, 4.0),
        "the form's own seconds pass through"
    );
}

/// S5 + §A.6's `label the percentage`: what the page says afterwards, in the unit the form asked in.
#[test]
fn f3_6_s5b_the_status_says_the_picture_is_untouched() {
    let loud = vol(2.0, 12.0, 4.0, 0.25);

    // §A.6's readings: nought is silence, under 100 % quieter, from 100 % up louder.
    assert_eq!(fx_volume::verb(2.0), "louder");
    assert_eq!(fx_volume::verb(1.0), "louder");
    assert_eq!(fx_volume::verb(0.5), "quieter");
    assert_eq!(fx_volume::verb(0.0), "silent");

    assert_eq!(fx_volume::percent_label(&loud), "200%");
    assert_eq!(fx_volume::percent_label(&vol(0.5, 12.0, 4.0, 0.25)), "50%");
    assert_eq!(fx_volume::percent_label(&vol(0.0, 12.0, 4.0, 0.25)), "0%");

    let label = fx_volume::label(&loud);
    assert_eq!(label, "00:12 louder at 200% for 4.0s");
    for part in ["louder", "200%", "4.0s"] {
        assert!(label.contains(part), "{label} is missing {part}");
    }

    // Whole, with §F3.6's em dash and no `↶ Undo takes it back` tail (speed's §A.3 wording).
    assert_eq!(
        fx_volume::placed_status(&loud),
        format!("{label} \u{2014} the picture is untouched")
    );
    assert_eq!(
        fx_volume::placed_status(&loud),
        "00:12 louder at 200% for 4.0s \u{2014} the picture is untouched"
    );
    assert!(
        !fx_volume::placed_status(&loud).contains("Undo"),
        "that suffix is §A.3's, not §F3.6's"
    );

    // The lane and the status line are the same string, so one cannot promise a loudness the other denies.
    assert!(fx_volume::placed_status(&vol(0.0, 12.0, 4.0, 0.25)).contains("silent at 0%"));
    assert!(fx_volume::placed_status(&vol(0.5, 12.0, 4.0, 0.25)).contains("quieter at 50%"));
}
