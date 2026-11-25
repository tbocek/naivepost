// F3.1 Zoom by hand — 06-effects F3.1, S1–S6: the arm, the drag, the defaults and the form, each pinned against
// the function that answers it, strings compared whole.

use naivepost::cut::{Cut, Fx};
use naivepost::cut_screen;
use naivepost::fx_zoom as zoom;
use naivepost::tools;

/// The picture this tree's screenshots are made of.
const SOURCE: (f64, f64) = (1920.0, 1080.0);

fn zoom_at(t: f64, stay: bool) -> Fx {
    Fx {
        kind: "zoom".into(),
        t,
        dur: 3.0,
        stay,
        ..Default::default()
    }
}

/// F3.1 S3 — `glide 1 s in and out · 3 s, or the marked stretch · stay when an aspect is set and no staying zoom
/// exists yet (then no glides)`.
#[test]
fn f3_1_s3_defaults() {
    // P.policy.effectDefaultFades (zoom 1) and P.policy.effectDefaultSeconds (zoom/text/svg 3).
    assert_eq!(zoom::GLIDE_SECONDS, 1.0);
    assert_eq!(zoom::DEFAULT_SECONDS, 3.0);

    // An empty aspect is the source's own shape: no shape chosen.
    assert!(!zoom::aspect_is_set(&Cut::default()));
    assert!(zoom::aspect_is_set(&Cut {
        aspect: "9:16".into(),
        ..Default::default()
    }));
    // cut_screen prints "16:9" for an unset aspect; a cut holding it still counts as unshaped.
    assert_ne!(cut_screen::ASPECT_DEFAULT, "");
    let fallback = Cut {
        aspect: String::new(),
        ..Default::default()
    };
    assert!(
        !zoom::aspect_is_set(&fallback),
        "the readout would print {} for this",
        cut_screen::ASPECT_DEFAULT
    );

    let pulled = [
        zoom_at(10.0, false),
        Fx {
            kind: "text".into(),
            t: 12.0,
            stay: true,
            ..Default::default()
        },
    ];
    assert!(!zoom::a_staying_zoom_exists(&pulled));
    assert!(zoom::a_staying_zoom_exists(&[
        zoom_at(10.0, false),
        zoom_at(40.0, true)
    ]));
    assert!(!zoom::a_staying_zoom_exists(&[]));

    assert!(zoom::stays_by_default(true, false));
    assert!(
        !zoom::stays_by_default(true, true),
        "one reframing is enough"
    );
    assert!(
        !zoom::stays_by_default(false, false),
        "no shape chosen, so no reason to reframe"
    );
    assert!(!zoom::stays_by_default(false, true));

    // Glides in and out, unless it stays, which has no way back.
    assert_eq!(zoom::fades(false), (1.0, 1.0));
    assert_eq!(zoom::fades(true), (0.0, 0.0));

    assert_eq!(zoom::place(None, 30.0), (30.0, 3.0));
    assert_eq!(zoom::place(Some((81.0, 91.5)), 30.0), (81.0, 10.5));

    let placed = zoom::new_zoom((0.25, 0.4, 0.6), 30.0, 3.0, false, 1);
    assert_eq!(
        (placed.kind.as_str(), placed.t, placed.dur),
        ("zoom", 30.0, 3.0)
    );
    assert_eq!((placed.trans, placed.tout), (1.0, 1.0));
    assert_eq!(
        (placed.cx, placed.cy, placed.hf),
        (Some(0.25), Some(0.4), Some(0.6))
    );
    assert_eq!(placed.cam, 1);
    assert!(!placed.stay);
    // §06#1: a zoom has no width field; a new one eases in and out, a record with no `ease` key is Linear.
    assert_eq!(placed.wf, None);
    assert_eq!(placed.ease, zoom::EASE_IN_OUT);
    let staying = zoom::new_zoom((0.5, 0.5, 1.0), 30.0, 2.0, true, 0);
    assert!((staying.trans + staying.tout) == 0.0);
    // A wild box is clamped on the way in; `new_zoom` takes (cx, cy, hf), §06#1's order.
    let wild = zoom::new_zoom((9.0, -9.0, 40.0), 30.0, 2.0, false, 0);
    assert_eq!(
        (wild.cx, wild.cy, wild.hf),
        (Some(3.0), Some(-2.0), Some(12.0))
    );
}

#[test]
fn f3_1_s3b_a_finished_drag_is_already_valid() {
    assert_eq!(
        zoom::DEFAULT_SECONDS,
        3.0,
        "the form opens on what S3 defaulted"
    );
    assert!(
        !zoom::a_staying_zoom_exists(&[]),
        "and on no staying zoom yet"
    );

    let box_ = zoom::free_rectangle((480.0, 270.0), (1200.0, 810.0)).expect("a real drag");
    let centre = zoom::to_fractions(box_, SOURCE.0, SOURCE.1);
    let (at, dur) = zoom::place(None, 81.0);
    let effect = zoom::new_zoom(centre, at, dur, zoom::stays_by_default(false, false), 0);
    assert_eq!((effect.t, effect.dur), (81.0, 3.0));
    assert!(
        effect.hf.unwrap() > 0.0 && effect.hf.unwrap() < 1.0,
        "a box inside the frame: {:?}",
        effect.hf
    );
    let after = [effect.clone()];
    assert!(!zoom::a_staying_zoom_exists(&after));
    assert!(zoom::a_staying_zoom_exists(&[effect, zoom_at(90.0, true)]));
}

/// F3.1 S4 — the form: title, five fields in the image's order, greyed fade-out, curve, help, footer, Apply.
#[test]
fn f3_1_s4_the_form() {
    assert_eq!(
        zoom::form_title(81.0),
        format!("Zoom at {}", tools::mm_ss(81.0))
    );
    assert_eq!(
        zoom::form_title(0.0),
        format!("Zoom at {}", tools::mm_ss(0.0))
    );

    assert_eq!(
        zoom::FORM_FIELDS,
        [
            "Length (s)",
            "At the end",
            "Fade in (s)",
            "Fade out (s)",
            "Curve"
        ]
    );
    // A radio pair with the chosen ending first, never a checkbox that could show both.
    assert_eq!(
        zoom::end_choices(false),
        [zoom::PULL_BACK, zoom::STAY_ON_IT]
    );
    assert_eq!(zoom::end_choices(true), [zoom::STAY_ON_IT, zoom::PULL_BACK]);
    assert_eq!(
        (zoom::PULL_BACK, zoom::STAY_ON_IT),
        ("Pull back", "Stay on it")
    );

    assert!(zoom::fade_out_greyed(true));
    assert!(!zoom::fade_out_greyed(false));
    assert_eq!(
        zoom::NO_WAY_BACK,
        "A camera that stays has no way back, so no fade out."
    );

    assert_eq!(zoom::CURVE_CHOICES, ["Linear"]);
    assert_eq!(
        zoom::curve_stored("Linear"),
        naivepost::fx_record::LINEAR_EASE
    );
    assert_eq!(zoom::curve_stored("Linear"), "");
    // A shape from a newer build is kept rather than flattened to linear.
    assert_eq!(zoom::curve_stored("easeInOut"), "easeInOut");

    assert_eq!(
        zoom::LENGTH_HELP,
        "how long the camera move lasts altogether, fades included"
    );
    assert_eq!(
        zoom::PULL_BACK_HELP,
        "A passing close-up: the picture closes in, holds for its seconds and opens back out on its own, \
         leaving the rest of the video framed as it was."
    );
    assert_eq!(
        zoom::STAY_ON_IT_HELP,
        "A reframing: from here on the finished video shows this region. This is how a vertical short is made \
         out of widescreen footage \u{2014} say where the action is, and say it again when it moves."
    );
    assert_eq!(
        zoom::FADE_IN_HELP,
        "how long the camera takes to arrive: 0 cuts straight to the region, 1 glides over a second"
    );
    assert_eq!(
        zoom::FADE_OUT_HELP,
        "how long it takes to come back off the region again: 0 cuts straight back"
    );
    assert_eq!(
        zoom::CURVE_HELP,
        "the shape both fades travel in. Ease in-out starts gently, is quickest in the middle and settles; Linear goes at one speed"
    );
    // The footer is read off spec/img/06-zoom.png; §A.1 does not spell it.
    assert_eq!(
        naivepost::fx_band::KEPT_AS_YOU_TYPE,
        "Kept as you type \u{2014} \u{21b6} Undo takes the whole edit back."
    );

    // 0.4 s is a camera move, anything shorter is a twitch.
    assert_eq!(zoom::MIN_SECONDS, 0.4);
    let short = zoom::Form {
        at: 81.0,
        dur: 0.39,
        stay: false,
        trans: 1.0,
        tout: 1.0,
        curve: "Linear".into(),
        cx: 0.5,
        cy: 0.5,
        hf: 0.6,
        row: 0,
    };
    let refused = zoom::apply(&short).expect_err("under the floor is refused");
    assert!(
        refused.contains("0.4"),
        "the refusal names the bound: {refused}"
    );
    assert!(refused.contains("0.39"), "and what was typed: {refused}");

    let at_floor = zoom::Form {
        dur: 0.4,
        ..short.clone()
    };
    let kept = zoom::apply(&at_floor).expect("exactly the floor is a move");
    assert_eq!(kept.dur, 0.4);
    let staying = zoom::Form {
        stay: true,
        trans: 1.0,
        tout: 1.0,
        dur: 3.0,
        ..short.clone()
    };
    let held = zoom::apply(&staying).expect("a staying zoom is fine at 3 s");
    assert_eq!((held.trans, held.tout), (0.0, 0.0));
    assert!(held.stay);

    // Fades overrunning the length share it in proportion.
    let roomy = zoom::Form {
        dur: 2.0,
        trans: 1.0,
        tout: 1.0,
        ..short.clone()
    };
    let moved = zoom::apply(&roomy).expect("two seconds hold two one-second glides");
    assert_eq!((moved.trans, moved.tout), (1.0, 1.0));
    let tight = zoom::Form {
        dur: 1.0,
        trans: 1.0,
        tout: 1.0,
        ..short.clone()
    };
    let shared = zoom::apply(&tight).expect("a move whose fades overrun still applies");
    assert_eq!((shared.trans, shared.tout), (0.5, 0.5));
    let wrong = zoom::Form {
        dur: 4.0,
        trans: -1.0,
        tout: 2.0,
        ..short.clone()
    };
    let fixed = zoom::apply(&wrong).expect("a negative fade is not a refusal");
    assert_eq!((fixed.trans, fixed.tout), (0.0, 2.0));

    // §A.1's clampFades: after every Apply the two fades fit inside the length.
    for form in [at_floor.clone(), staying, roomy.clone(), tight, wrong] {
        let effect = zoom::apply(&form).expect("these all clear the floor");
        assert!(
            effect.trans + effect.tout <= form.dur + 1e-9,
            "{:?}",
            (effect.trans, effect.tout, form.dur)
        );
    }

    let placed = zoom::apply(&roomy).expect("a good form");
    assert_eq!(
        (placed.kind.as_str(), placed.t, placed.cam),
        ("zoom", 81.0, 0)
    );
    assert_eq!(placed.ease, "", "Linear writes no key");
}

#[test]
fn f3_1_s5_the_status() {
    let stamp = tools::mm_ss(81.0);
    assert_eq!(
        zoom::placed_status(81.0, false),
        format!("zoom at {stamp} \u{2014} \u{21b6} Undo takes it back")
    );
    assert_eq!(
        zoom::placed_status(81.0, true),
        format!("zoom at {stamp} \u{2014} the video shows this region from here on; \u{21b6} Undo takes it back")
    );
    // The subject is shared with the re-frame sentence and the plate.
    assert_eq!(zoom::label(81.0), format!("zoom at {stamp}"));
    assert!(zoom::placed_status(81.0, false).starts_with(&zoom::label(81.0)));

    assert_eq!(
        zoom::zoom_plate(81.0, 3.0, 1.0, 1.0),
        format!("zoom at {} for 3.0s (1.0s in, 1.0s out)", stamp)
    );
    assert_eq!(
        zoom::zoom_plate(81.0, 2.0, 0.0, 0.0),
        format!("zoom at {} for 2.0s (0.0s in, 0.0s out)", stamp)
    );
}

/// F3.1 after S5: a press on the settled preview takes the zoom in force or draws a new box, only when nothing is
/// armed or held, the preview is paused and the camera has settled.
#[test]
fn f3_1_s6_re_framing() {
    assert_eq!(
        zoom::preview_press(true, true, true, Some(2)),
        Some(zoom::PressPreview::TakesZoom(2))
    );
    assert_eq!(
        zoom::preview_press(true, true, true, None),
        Some(zoom::PressPreview::DrawsNew)
    );

    assert_eq!(
        zoom::preview_press(false, true, true, Some(0)),
        None,
        "something armed or held"
    );
    assert_eq!(
        zoom::preview_press(true, false, true, Some(0)),
        None,
        "playing"
    );
    assert_eq!(
        zoom::preview_press(true, true, false, Some(0)),
        None,
        "the camera is mid-glide"
    );
    assert_eq!(
        zoom::preview_press(false, false, false, None),
        None,
        "and all three at once"
    );

    let stamp = tools::mm_ss(81.0);
    assert_eq!(
        zoom::re_frame_status(81.0),
        format!("zoom at {stamp} re-framed \u{2014} \u{21b6} Undo takes it back")
    );
    assert!(zoom::re_frame_status(81.0).starts_with(&zoom::label(81.0)));
}

/// F3.1 S3 — the form a finished drag opens already carries the defaults: nothing in it is blank.
#[test]
fn f3_1_s3c_form_from_drag_carries_the_defaults() {
    let box_ = zoom::Rect {
        x: 480.0,
        y: 270.0,
        w: 960.0,
        h: 540.0,
    };
    let none_marked = Cut::default();

    let plain = zoom::form_from_drag(
        box_,
        SOURCE.0,
        SOURCE.1,
        81.0,
        None,
        &none_marked.fx,
        false,
        0,
    );
    // P.policy.effectDefaultSeconds (zoom/text/svg 3)
    assert_eq!(plain.dur, zoom::DEFAULT_SECONDS);
    assert_eq!(plain.dur, 3.0);
    // P.policy.effectDefaultFades (zoom 1)
    assert_eq!((plain.trans, plain.tout), (1.0, 1.0));
    assert!(!plain.stay, "no shape chosen means nothing to reframe into");
    assert_eq!(plain.at, 81.0);
    assert_eq!(
        plain.curve,
        zoom::ZOOM_CURVES[0],
        "a new zoom eases in and out (2026-11-20)"
    );
    assert!((plain.cx - 0.5).abs() < 1e-9, "{}", plain.cx);
    assert!((plain.cy - 0.5).abs() < 1e-9, "{}", plain.cy);
    assert!((plain.hf - 0.5).abs() < 1e-9, "{}", plain.hf);
    assert_eq!(plain.row, 0, "the row the box was drawn on (§06#1's `cam`)");

    let marked = zoom::form_from_drag(
        box_,
        SOURCE.0,
        SOURCE.1,
        81.0,
        Some((8.0, 18.0)),
        &none_marked.fx,
        false,
        2,
    );
    assert_eq!(marked.dur, 10.0, "a 10 s marked stretch, not 3 s");
    assert_eq!(marked.at, 81.0, "it still happens at the line the arm held");
    assert_eq!(marked.row, 2);

    let shaped = Cut {
        aspect: "9:16".to_string(),
        ..Default::default()
    };
    let first_into_shape =
        zoom::form_from_drag(box_, SOURCE.0, SOURCE.1, 81.0, None, &shaped.fx, true, 0);
    assert!(
        first_into_shape.stay,
        "the first zoom into a shaped video reframes it"
    );
    assert_eq!(
        (first_into_shape.trans, first_into_shape.tout),
        (0.0, 0.0),
        "then no glides"
    );

    // A staying zoom already exists: the next one passes instead of stacking reframings.
    let already_settled = vec![zoom_at(12.0, true)];
    let later = zoom::form_from_drag(
        box_,
        SOURCE.0,
        SOURCE.1,
        81.0,
        None,
        &already_settled,
        true,
        0,
    );
    assert!(
        !later.stay,
        "one reframing is enough; this one is a passing close-up"
    );
    assert_eq!(
        (later.trans, later.tout),
        (1.0, 1.0),
        "and it glides both ways again"
    );

    // A box dragged past the picture still arrives inside it, its height at most the picture's.
    let enormous = zoom::Rect {
        x: 0.0,
        y: 0.0,
        w: SOURCE.0 * 20.0,
        h: SOURCE.1 * 20.0,
    };
    let clamped = zoom::form_from_drag(
        enormous,
        SOURCE.0,
        SOURCE.1,
        81.0,
        None,
        &none_marked.fx,
        false,
        0,
    );
    assert_eq!(clamped.hf, 1.0, "hf held to the whole picture's height");
    assert_eq!(
        (clamped.cx, clamped.cy),
        (0.5, 0.5),
        "a whole-picture box can only stand centred"
    );
}

/// F3.1 S4: the heading names the second; unlike [`zoom::label`], the subject of a status sentence, it is a title.
#[test]
fn f3_1_s4b_the_form_title_names_the_second() {
    assert_eq!(zoom::form_title(81.5), "Zoom at 01:21");
    assert_eq!(zoom::form_title(0.0), "Zoom at 00:00");
    assert_eq!(zoom::form_title(3599.0), "Zoom at 59:59");
    assert_ne!(zoom::form_title(81.5), zoom::label(81.5));
    assert_eq!(zoom::label(81.5), format!("zoom at {}", tools::mm_ss(81.5)));
}
