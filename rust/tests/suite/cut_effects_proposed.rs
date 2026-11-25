//! F3.11 Decorations proposed by the model (`spec/06-effects.md`), S1–S5: everything the model does not decide, from
//! the brief's notes to the defaults, the gains and the log lines. Clips are ten seconds so the floats stay exact.

use crate::common::params;
use naivepost::cut::Fx;
use naivepost::cut_captions;
use naivepost::cut_effects_pass::{self as pass, Answer, Call};
use naivepost::cut_speed;
use naivepost::fx_record;
use naivepost::tools::clips::Clips;

use crate::common;
use common::{assert_close, row};

/// Five clips of ten seconds at their session seconds, so every expected number is exact.
fn five_clips() -> Clips {
    Clips::new(&[
        (1, 0.0, 10.0),
        (2, 10.0, 10.0),
        (3, 20.0, 10.0),
        (4, 30.0, 10.0),
        (5, 40.0, 10.0),
    ])
}

fn call(clip: u32, kind: &str, start: f64, end: f64, gain: Option<f64>) -> Call {
    Call {
        clip,
        kind: kind.to_string(),
        start,
        end,
        gain,
        ..Default::default()
    }
}

fn only(reply: &pass::Reply) -> Fx {
    assert_eq!(reply.effects.len(), 1, "{:?}", reply.effects);
    reply.effects[0].clone()
}

/// S1: one message for the whole cut; each clip's line says whether a caption holds it at 1 or a rate moves it.
#[test]
fn f3_11_s1_one_call_told_the_captions_and_speeds() {
    let mut clips = five_clips();
    clips.add_caption(1, 1.0, 3.0, "first line");
    clips.add_caption(1, 4.0, 6.0, "second line");
    let speeds = [(2u32, 2.0f64), (3, 1.5), (4, 1.0), (5, 0.0)];

    let text = pass::brief_with(&clips, &speeds, &[], &[]);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], cut_captions::CLIPS_HEADER, "{text}");
    // The rate note drops a whole rate's decimals ("2x", not "2.0x") but keeps a fraction's.
    assert_eq!(lines[1], "CLIP 1: 10.0 s long, 2 caption(s) -- runs at 1");
    assert_eq!(lines[2], "CLIP 2: 10.0 s long, plays at 2x");
    assert_eq!(lines[3], "CLIP 3: 10.0 s long, plays at 1.5x");
    // A rate of 1 or 0 says nothing about the picture.
    assert_eq!(lines[4], "CLIP 4: 10.0 s long");
    assert_eq!(lines[5], "CLIP 5: 10.0 s long");

    // Both notes on one line, captions first.
    let mut both = five_clips();
    both.add_caption(2, 1.0, 3.0, "words");
    let noted = pass::brief_with(&both, &[(2, 4.0)], &[], &[]);
    assert!(
        noted.contains("CLIP 2: 10.0 s long, 1 caption(s) -- runs at 1, plays at 4x"),
        "{noted}"
    );

    // §10 gives these two no `P.` row (60 % and 0.3 are §F3.11's own), so a bare prefix and no family.
    let height = row("effects.proposedZoomHeight");
    assert_eq!(height.spelled, "0.6");
    assert_eq!(height.from, "cut_effects_pass::ZOOM_HEIGHT");
    let fade = row("effects.proposedStopFadeSeconds");
    assert_eq!(fade.spelled, "0.3");
    assert_eq!(fade.from, "cut_effects_pass::STOP_FADE_CAP_SECONDS");
    assert_eq!(
        params::family("effects.proposedZoomHeight"),
        params::Family::Other
    );
    assert_eq!(
        params::family("effects.proposedStopFadeSeconds"),
        params::Family::Other
    );
}

/// S2: one invented clip number rejects the whole reply (F3.9's rule; F3.10 refuses only the one call).
#[test]
fn f3_11_s2_a_clip_outside_the_list_loses_the_reply() {
    let clips = five_clips();
    let mixed = vec![
        call(3, "zoom", 1.0, 4.0, None),
        call(9, "stop", 1.0, 3.0, None),
    ];
    let reply = pass::place(&clips, &mixed);
    assert_eq!(
        reply.fault,
        Some("clip 9 is not one of the clips given (1 to 5)".to_string()),
        "{:?}",
        reply.fault
    );
    assert!(!reply.fault.is_none());
    assert!(reply.effects.is_empty(), "{:?}", reply.effects);

    // F3.9, F3.10 and this flow name the range through one formatter.
    assert_eq!(reply.fault, cut_captions::clip_outside(9, 1, 5));

    // Order does not matter: membership is checked over the whole reply before any tool call is made.
    let reversed = vec![
        call(9, "stop", 1.0, 3.0, None),
        call(3, "zoom", 1.0, 4.0, None),
    ];
    let second = pass::place(&clips, &reversed);
    assert!(second.fault.is_some(), "{:?}", second.fault);
    assert!(second.effects.is_empty());
    assert!(second.answers.is_empty(), "{:?}", second.answers);

    // Inside at both ends of a cut numbered from 1, and two rounds then no more.
    assert!(pass::place(&clips, &[call(1, "zoom", 1.0, 4.0, None)])
        .fault
        .is_none());
    assert!(pass::place(&clips, &[call(5, "zoom", 1.0, 4.0, None)])
        .fault
        .is_none());
    assert!(
        cut_captions::retries(1),
        "one attempt made, so one retry owed"
    );
    assert!(
        !cut_captions::retries(2),
        "two attempts made: never a third"
    );
}

/// S3: an unusable line is skipped with the tool's own sentence; the rest of the reply lands.
#[test]
fn f3_11_s3_an_unknown_kind_or_an_empty_span_is_skipped() {
    let clips = five_clips();

    // `text` is a caption, F3.9's to place; each refusal names what was sent.
    for kind in ["blur", "text", "", "ZOOM"] {
        let reply = pass::place(
            &clips,
            &[
                call(1, kind, 1.0, 4.0, None),
                call(2, "zoom", 1.0, 3.0, None),
            ],
        );
        assert!(
            reply.fault.is_none(),
            "{kind} must not fault the whole reply: {:?}",
            reply.fault
        );
        let Answer::Refused(reason) = &reply.answers[0] else {
            panic!("{kind:?} was not skipped: {:?}", reply.answers[0]);
        };
        assert!(
            reason.contains("not an effect this pass places"),
            "{reason}"
        );
        assert_eq!(reply.effects.len(), 1, "{kind}: {:?}", reply.effects);
        assert_close(
            "the survivor is clip 2's zoom",
            reply.effects[0].t,
            10.0 + 1.0,
        );
    }

    // A span empty after clamping: end == start, or reversed (an effect has no direction).
    for (start, end) in [(4.0, 4.0), (6.0, 2.0)] {
        let reply = pass::place(&clips, &[call(1, "zoom", start, end, None)]);
        assert!(reply.fault.is_none());
        assert!(
            reply.effects.is_empty(),
            "{start}..{end}: {:?}",
            reply.effects
        );
        let Answer::Refused(reason) = &reply.answers[0] else {
            panic!("{start}..{end} was not skipped: {:?}", reply.answers[0]);
        };
        assert!(reason.contains("the span is empty"), "{reason}");
    }

    // Past the clip's end is clamped: clip 2 sits at 10.0, so 6.0..30.0 lands as 16.0 for 4.0 s.
    let clamped = pass::place(&clips, &[call(2, "zoom", 6.0, 30.0, None)]);
    let fx = only(&clamped);
    assert_close("clamped to the clip's start offset", fx.t, 10.0 + 6.0);
    assert_close("and to its end", fx.dur, 4.0);
}

/// S4: the app's defaults for how each kind looks and fades, none of them the tool's own report.
#[test]
fn f3_11_s4_the_apps_defaults_per_kind() {
    // A 6 s zoom: centred at 60 %, gliding min(1, 6/3) = 1 s each way (P.policy.effectDefaultFades' "zoom 1").
    let zoom = pass::defaults_styled(
        "zoom",
        0.0,
        (0.0, 6.0),
        None,
        &naivepost::cut_effects_pass::ZoomStyle::default(),
    );
    assert_eq!(zoom.kind, "zoom");
    assert_eq!((zoom.cx, zoom.cy), (Some(0.5), Some(0.5)));
    assert_eq!(zoom.hf, Some(0.6));
    assert_close("the glide cap", zoom.trans, 1.0);
    assert_close("both edges", zoom.tout, 1.0);
    // And d/3 wins below the cap: 1.5 / 3 = 0.5, exact in binary.
    let brief_zoom = pass::defaults_styled(
        "zoom",
        0.0,
        (0.0, 1.5),
        None,
        &naivepost::cut_effects_pass::ZoomStyle::default(),
    );
    assert_close(
        "a short zoom glides for half a second",
        brief_zoom.trans,
        0.5,
    );
    assert_eq!(pass::glide(6.0), 1.0);
    assert_eq!(pass::glide(1.5), 0.5);

    // A stop is a rate-0 speed faded min(0.3, d/4); this 0.3 is §F3.11's, not §F3.3's hand-placed "stop 0.5".
    let stop = pass::defaults_styled(
        "stop",
        0.0,
        (0.0, 8.0),
        None,
        &naivepost::cut_effects_pass::ZoomStyle::default(),
    );
    assert_eq!(stop.kind, "speed");
    assert_close("a stop is a rate of nought", stop.rate, 0.0);
    assert!(fx_record::is_stop(&stop), "{stop:?}");
    assert_close("faded to §F3.11's cap", stop.trans, 0.3);
    assert_close("both edges", stop.tout, 0.3);
    // d/4 wins below the cap: 0.8 / 4 = 0.2, exact.
    let short_stop = pass::defaults_styled(
        "stop",
        0.0,
        (0.0, 0.8),
        None,
        &naivepost::cut_effects_pass::ZoomStyle::default(),
    );
    assert_close("a short stop fades less", short_stop.trans, 0.2);
    // "stop 2 s" is the length a stop is asked for; an empty span is skipped, never padded to it.
    assert_close(
        "P.policy.effectDefaultSeconds",
        cut_speed::STOP_SECONDS,
        2.0,
    );

    // A 4 s volume ramps min(1, 4/4) = 1.0 each way, F3.10's cap read from that pass's constant.
    let volume = pass::defaults_styled(
        "volume",
        0.0,
        (0.0, 4.0),
        Some(0.5),
        &naivepost::cut_effects_pass::ZoomStyle::default(),
    );
    assert_eq!(volume.kind, "volume");
    assert_close("the gain as sent", volume.gain, 0.5);
    assert_close("a second of ramp", volume.trans, 1.0);
    assert_close("both ways", volume.tout, 1.0);
    let half = pass::defaults_styled(
        "volume",
        0.0,
        (0.0, 2.0),
        Some(0.5),
        &naivepost::cut_effects_pass::ZoomStyle::default(),
    );
    assert_close(
        "2 s of passage ramps for a quarter of itself",
        half.trans,
        0.5,
    );

    // No words, no file (§1's table); the box belongs to a zoom alone.
    assert_eq!((zoom.text.as_str(), zoom.src.as_str()), ("", ""));
    assert_eq!((volume.cx, volume.hf), (None, None));
}

/// S5: `!!! effects: no usable answer -- the cut stands without them`, with an ASCII `--`, and the other two lines.
#[test]
fn f3_11_s6_the_three_lines_and_the_two_round_budget() {
    assert_eq!(
        pass::no_answer(),
        "!!! effects: no usable answer -- the cut stands without them"
    );
    let line = pass::no_answer();
    assert!(line.contains("--"), "{line}: this line's break is ASCII --");
    assert!(
        !line.contains('\u{2014}'),
        "{line}: an em dash belongs to §F3.10's lines, not this one"
    );

    assert_eq!(pass::placed(3), ">>> effects: 3 decoration(s)");
    assert_eq!(
        pass::placed(0),
        ">>> effects: 0 decoration(s)",
        "a plain cut is still an answer"
    );
    assert_eq!(pass::rejected("x"), ">>> effects rejected: x");

    // A reply naming an ungiven clip twice: one fault line, then the giving-up line (`retries` counts attempts made).
    let clips = five_clips();
    let hopeless = [call(9, "zoom", 1.0, 4.0, None)];
    let mut log: Vec<String> = Vec::new();
    let effects: Vec<Fx>;
    let mut runs = 0u32;
    loop {
        runs += 1;
        let reply = pass::place(&clips, &hopeless);
        assert_eq!(
            reply.fault,
            Some("clip 9 is not one of the clips given (1 to 5)".to_string())
        );
        assert!(reply.effects.is_empty(), "an unusable reply places nothing");
        if cut_captions::retries(runs) {
            log.push(pass::rejected(reply.fault.as_deref().unwrap()));
            continue;
        }
        log.push(pass::no_answer());
        effects = reply.effects;
        break;
    }
    assert_eq!(runs, 2, "two rounds and no more");
    assert_eq!(
        log,
        vec![
            pass::rejected("clip 9 is not one of the clips given (1 to 5)"),
            pass::no_answer()
        ]
    );
    assert!(
        effects.is_empty(),
        "no decoration survived the pass: {effects:?}"
    );
}
