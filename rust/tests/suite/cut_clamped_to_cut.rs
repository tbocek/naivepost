//! F3.12 Clamp to the cut as applied (`spec/06-effects.md`) against [`naivepost::cut_clamp`]: one pass over the
//! effect list once the timeline has stopped moving.

use crate::common;
use common::{fx, seg};
use naivepost::cut::{Cut, Fx, Seg};
use naivepost::cut_clamp as clamp;

/// A spliced insert of `dur` seconds — its own picture, and no footage for an effect to sit on.
fn card(dur: f64) -> Seg {
    Seg {
        s: 0.0,
        e: 0.0,
        ins: "project:assets/tier.svg".into(),
        dur,
        ..Default::default()
    }
}

fn fx_faded(kind: &str, t: f64, dur: f64, trans: f64, tout: f64) -> Fx {
    Fx {
        trans,
        tout,
        ..fx(kind, t, dur)
    }
}

fn cut_of(segs: &[Seg], effects: &[Fx]) -> Cut {
    Cut {
        segs: segs.to_vec(),
        fx: effects.to_vec(),
        ..Default::default()
    }
}

/// The one effect the pass kept; "it kept none" fails by name rather than as an index panic.
fn one(kept: &[Fx]) -> &Fx {
    assert_eq!(kept.len(), 1, "expected exactly one effect to survive");
    &kept[0]
}

/// S1: a band that fits inside a scene comes back unchanged, fades and all, or every save would show an edit.
#[test]
fn f3_12_s1_an_effect_inside_kept_footage_is_untouched() {
    assert_eq!(clamp::MIN_SURVIVING_SECONDS, 1.0); // P.eng.effectMinSurvivingSeconds

    let inside = fx_faded("zoom", 12.0, 4.0, 1.0, 0.5);
    let out = clamp::clamp_to_cut(&cut_of(&[seg(0.0, 30.0)], std::slice::from_ref(&inside)));
    assert_eq!(out.dropped, 0);
    assert_eq!(out.kept, vec![inside]);

    // A band ending exactly on a scene border is inside it.
    let border = fx("text", 6.0, 4.0);
    let out = clamp::clamp_to_cut(&cut_of(&[seg(0.0, 10.0), seg(20.0, 30.0)], &[border]));
    assert_eq!(out.dropped, 0);
    assert_eq!(one(&out.kept).t, 6.0);
    assert_eq!(one(&out.kept).dur, 4.0);
}

/// S1: a point effect needs footage under it; a scene's first and last second count as on it.
#[test]
fn f3_12_s2_a_point_effect_needs_footage_under_it() {
    let out = clamp::clamp_to_cut(&cut_of(&[seg(0.0, 10.0)], &[fx("label", 4.0, 0.0)]));
    assert_eq!(out.dropped, 0);
    assert_eq!(one(&out.kept).dur, 0.0);

    // In the hole between two scenes nothing plays at 15 s.
    let out = clamp::clamp_to_cut(&cut_of(
        &[seg(0.0, 10.0), seg(20.0, 30.0)],
        &[fx("label", 15.0, 0.0)],
    ));
    assert_eq!(out.dropped, 1);
    assert!(out.kept.is_empty());

    // A card brings its own picture: a moment marked on it is not the recording's.
    let out = clamp::clamp_to_cut(&cut_of(&[card(5.0)], &[fx("label", 2.0, 0.0)]));
    assert_eq!(out.dropped, 1);

    let out = clamp::clamp_to_cut(&cut_of(
        &[seg(10.0, 20.0)],
        &[fx("label", 10.0, 0.0), fx("label", 20.0, 0.0)],
    ));
    assert_eq!(out.dropped, 0);
    assert_eq!(out.kept.len(), 2);
}

#[test]
fn f3_12_s3_a_band_crosses_borders_and_stops_only_where_footage_is_gone() {
    let segs = [seg(0.0, 10.0), seg(10.0, 30.0)];
    let out = clamp::clamp_to_cut(&cut_of(&segs, &[fx("zoom", 7.0, 8.0)]));
    assert_eq!(out.dropped, 0);
    assert_eq!((one(&out.kept).t, one(&out.kept).dur), (7.0, 8.0));

    // A hole inside the band plays nothing, so the band keeps both sides of it.
    let holed = [seg(0.0, 10.0), seg(12.0, 30.0)];
    let out = clamp::clamp_to_cut(&cut_of(&holed, &[fx("text", 5.0, 10.0)]));
    assert_eq!((one(&out.kept).t, one(&out.kept).dur), (5.0, 10.0));

    let out = clamp::clamp_to_cut(&cut_of(&[seg(10.0, 30.0)], &[fx("zoom", 7.0, 8.0)]));
    assert_eq!((one(&out.kept).t, one(&out.kept).dur), (10.0, 5.0));

    let out = clamp::clamp_to_cut(&cut_of(&[seg(0.0, 10.0)], &[fx("volume", 6.0, 8.0)]));
    assert_eq!((one(&out.kept).t, one(&out.kept).dur), (6.0, 4.0));

    // A band over a card with footage beside it: the card is skipped, so the overlap that decides is with the footage.
    let out = clamp::clamp_to_cut(&cut_of(
        &[card(20.0), seg(0.0, 10.0)],
        &[fx("text", 8.0, 6.0)],
    ));
    assert_eq!((one(&out.kept).t, one(&out.kept).dur), (8.0, 2.0));

    let out = clamp::clamp_to_cut(&cut_of(&[card(30.0)], &[fx("text", 2.0, 6.0)]));
    assert_eq!(out.dropped, 1);
}

/// S3: a clamped band under P.eng.effectMinSurvivingSeconds is dropped; an untrimmed band is never judged by it.
#[test]
fn f3_12_s4_too_little_of_it_survives_and_it_goes() {
    // `>=`: exactly the floor survives.
    let out = clamp::clamp_to_cut(&cut_of(&[seg(0.0, 10.0)], &[fx("zoom", 9.0, 2.0)]));
    assert_eq!(out.dropped, 0);
    assert_eq!(one(&out.kept).dur, 1.0);

    // Nothing to trim, nothing to measure: a 0.5 s zoom whole inside footage stays as placed.
    let out = clamp::clamp_to_cut(&cut_of(&[seg(20.0, 30.0)], &[fx("zoom", 25.0, 0.5)]));
    assert_eq!(out.dropped, 0);
    assert_eq!((one(&out.kept).t, one(&out.kept).dur), (25.0, 0.5));

    // 0.5 s survives: under the floor, gone.
    let out = clamp::clamp_to_cut(&cut_of(&[seg(0.0, 10.0)], &[fx("zoom", 9.5, 2.0)]));
    assert_eq!(out.dropped, 1);
    assert!(out.kept.is_empty());

    // 19.5–23.5 comes back 20.0–23.5, never padded out past what was proposed.
    let out = clamp::clamp_to_cut(&cut_of(&[seg(20.0, 30.0)], &[fx("text", 19.5, 4.0)]));
    assert_eq!(out.dropped, 0);
    assert_eq!((one(&out.kept).t, one(&out.kept).dur), (20.0, 3.5));

    // 8.5–10.5 is trimmed at the scene's end to 1.5 s, over the floor.
    let out = clamp::clamp_to_cut(&cut_of(&[seg(0.0, 10.0)], &[fx("text", 8.5, 2.0)]));
    assert_eq!(out.dropped, 0);
    assert_eq!((one(&out.kept).t, one(&out.kept).dur), (8.5, 1.5));

    // Sharing no time with kept footage: gone rather than floated over the hole.
    let out = clamp::clamp_to_cut(&cut_of(
        &[seg(0.0, 10.0), seg(30.0, 40.0)],
        &[fx("svg", 22.0, 1.0)],
    ));
    assert_eq!(out.dropped, 1);
}

/// S4: a speed is re-clamped to stay playable over what is left; a stop is not (a still must not turn slow motion).
#[test]
fn f3_12_s5_a_speed_is_re_clamped_and_a_stop_is_not() {
    // 40 s of footage as a 2 s band: ×20 falls to dur / P.eng.minClipSeconds = 4; the band keeps its length.
    let fast = Fx {
        rate: 20.0,
        ..fx("speed", 8.0, 40.0)
    };
    let out = clamp::clamp_to_cut(&cut_of(&[seg(0.0, 10.0)], &[fast]));
    assert_eq!(out.dropped, 0);
    assert_eq!(one(&out.kept).dur, 2.0);
    assert_eq!(one(&out.kept).rate, 4.0);

    let ok = Fx {
        rate: 2.0,
        ..fx("speed", 1.0, 3.0)
    };
    let out = clamp::clamp_to_cut(&cut_of(&[seg(0.0, 10.0)], &[ok]));
    assert_eq!(one(&out.kept).rate, 2.0);
    assert_eq!(one(&out.kept).dur, 3.0);

    // A stop reaching past the footage keeps rate 0 and is only trimmed — no ramp appears on a still.
    let stop = Fx {
        rate: 0.0,
        ..fx("stop", 6.0, 8.0)
    };
    let out = clamp::clamp_to_cut(&cut_of(&[seg(0.0, 10.0)], &[stop]));
    assert_eq!(out.dropped, 0);
    assert_eq!(one(&out.kept).rate, 0.0);
    assert_eq!(one(&out.kept).dur, 4.0);

    // The floor still decides a stop: under a second of survivor goes.
    let stop = Fx {
        rate: 0.0,
        ..fx("stop", 9.5, 1.2)
    };
    let out = clamp::clamp_to_cut(&cut_of(&[seg(0.0, 10.0)], &[stop]));
    assert_eq!(out.dropped, 1);
}

#[test]
fn f3_12_s6_the_fades_shrink_with_the_band() {
    // 8 s band with a 2 s fade either side, trimmed to half: each fade becomes 1 s.
    let out = clamp::clamp_to_cut(&cut_of(
        &[seg(0.0, 10.0)],
        &[fx_faded("text", 6.0, 8.0, 2.0, 2.0)],
    ));
    assert_eq!(
        (
            one(&out.kept).dur,
            one(&out.kept).trans,
            one(&out.kept).tout
        ),
        (4.0, 1.0, 1.0)
    );

    // Uneven fades keep their ratio: a third of the band left turns 3 s in and 1 s out into 1 s and 1/3 s.
    let out = clamp::clamp_to_cut(&cut_of(
        &[seg(0.0, 10.0)],
        &[fx_faded("svg", 6.0, 9.0, 3.0, 1.0)],
    ));
    assert_eq!(one(&out.kept).dur, 4.0);
    assert!((one(&out.kept).trans - 4.0 / 3.0).abs() < 1e-9);
    assert!((one(&out.kept).tout - 4.0 / 9.0).abs() < 1e-9);

    // Fades that no longer fit are shared out in proportion (§06-effects §7): 5 s over a 2 s band is 1.6 and 0.4.
    let out = clamp::clamp_to_cut(&cut_of(
        &[seg(0.0, 10.0)],
        &[fx_faded("volume", 8.0, 4.0, 4.0, 1.0)],
    ));
    assert_eq!(
        (
            one(&out.kept).dur,
            one(&out.kept).trans,
            one(&out.kept).tout
        ),
        (2.0, 1.6, 0.4)
    );

    // A band the pass does not trim keeps its fades whole — shrinking is about the piece the cut took away.
    let out = clamp::clamp_to_cut(&cut_of(
        &[seg(0.0, 30.0)],
        &[fx_faded("zoom", 5.0, 4.0, 1.0, 1.0)],
    ));
    assert_eq!((one(&out.kept).trans, one(&out.kept).tout), (1.0, 1.0));
}

/// S5: only the count reaches the log, and only when something went; the separator is an em dash (U+2014).
#[test]
fn f3_12_s7_only_the_count_of_drops_reaches_the_log() {
    let line = clamp::log_line(3);
    assert_eq!(
        line,
        ">>> 3 effect(s) pointed at footage the final cut does not keep \u{2014} dropped"
    );
    assert!(
        !line.contains("--"),
        "the log uses an em dash, not two hyphens"
    );
    assert_eq!(
        clamp::log_line(1),
        ">>> 1 effect(s) pointed at footage the final cut does not keep \u{2014} dropped"
    );

    // The count is of effects, not of scenes or of trims: three of five go here.
    let segs = [seg(0.0, 10.0), seg(20.0, 30.0)];
    let effects = [
        fx("zoom", 2.0, 4.0),   // inside the first scene: stays
        fx("text", 15.0, 3.0),  // in the hole: goes
        fx("volume", 8.0, 6.0), // trimmed to the first scene's last 2 s: stays
        fx("label", 15.0, 0.0), // a point in the hole: goes
        fx("svg", 29.5, 3.0),   // 0.5 s of survivor: goes
    ];
    let out = clamp::clamp_to_cut(&cut_of(&segs, &effects));
    assert_eq!(out.dropped, 3);
    assert_eq!(clamp::log_line(out.dropped), line);

    // Nothing dropped: no line is written at all, so a clean run stays quiet.
    let out = clamp::clamp_to_cut(&cut_of(&segs, &[fx("zoom", 2.0, 4.0)]));
    assert_eq!(out.dropped, 0);
}

#[test]
fn f3_12_s8_a_second_pass_over_the_answer_changes_nothing() {
    let segs = [seg(0.0, 10.0), seg(14.0, 30.0)];
    let effects = [
        fx_faded("zoom", 7.0, 9.0, 2.0, 1.0),
        Fx {
            rate: 8.0,
            ..fx("speed", 1.0, 30.0)
        },
        fx("label", 20.0, 0.0),
    ];
    let once = clamp::clamp_to_cut(&cut_of(&segs, &effects));
    assert_eq!(once.dropped, 0);

    let twice = clamp::clamp_to_cut(&cut_of(&segs, &once.kept));
    assert_eq!(twice.dropped, 0);
    assert_eq!(twice.kept, once.kept);
}

#[test]
fn f3_12_s9_a_label_is_trimmed_and_an_unknown_kind_is_left_alone() {
    let marked = Fx {
        text: "results".into(),
        ..fx("label", 8.0, 6.0)
    };
    let out = clamp::clamp_to_cut(&cut_of(&[seg(0.0, 12.0)], &[marked]));
    assert_eq!(out.dropped, 0);
    assert_eq!((one(&out.kept).t, one(&out.kept).dur), (8.0, 4.0));
    assert_eq!(one(&out.kept).text, "results");

    // The same label entirely over an insert has no footage to mark and goes.
    let out = clamp::clamp_to_cut(&cut_of(
        &[seg(0.0, 10.0), card(6.0)],
        &[fx("label", 2.0, 4.0)],
    ));
    assert_eq!(out.dropped, 0); // that band is inside the footage beside the card

    let out = clamp::clamp_to_cut(&cut_of(&[card(30.0)], &[fx("label", 2.0, 4.0)]));
    assert_eq!(out.dropped, 1);

    // An unknown kind: kept as proposed rather than dropped for having no trim rule.
    let odd = fx("marker", 8.0, 6.0);
    let out = clamp::clamp_to_cut(&cut_of(&[seg(0.0, 10.0)], std::slice::from_ref(&odd)));
    assert_eq!(out.dropped, 0);
    assert_eq!(one(&out.kept), &odd);
}
