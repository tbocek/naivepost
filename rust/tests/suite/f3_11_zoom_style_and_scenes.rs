// F3.11 (2026-11-20, the person: "does this zoom also work with my models? … I like this style") — a proposed zoom
// carries the User Context's style, lands on its own scene's camera, stays close into a cut, and the brief tells the
// model whose shot each clip is and what is said over it, with the User Context at its top.

use naivepost::clip_pass_ask;
use naivepost::cut::{Fx, Seg};
use naivepost::cut_effects_pass::{self as pass, Call, ZoomStyle};
use naivepost::textfmt::SessionLine;
use naivepost::tools::clips::Clips;
use naivepost::who::Person;

fn scene(s: f64, e: f64, cam: i32) -> Seg {
    Seg {
        s,
        e,
        cam,
        split: true,
        ..Default::default()
    }
}

#[test]
fn f3_11_a_zoom_takes_its_style_from_the_answer() {
    let styled = pass::defaults_styled(
        "zoom",
        100.0,
        (5.0, 45.0),
        None,
        &ZoomStyle {
            closer: Some(1.3),
            glide: Some(2.0),
            keep_top: true,
        },
    );
    let hf = styled.hf.unwrap();
    assert!(
        (hf - 1.0 / 1.3).abs() < 1e-9,
        "1.3 closer shows 1/1.3 of the picture: {hf}"
    );
    assert!(
        (styled.cy.unwrap() - hf / 2.0).abs() < 1e-9,
        "keep top: the window hangs from the top edge"
    );
    assert_eq!(styled.cx, Some(0.5));
    assert_eq!(
        (styled.trans, styled.tout),
        (2.0, 2.0),
        "the glide asked, both ways"
    );
    assert_eq!((styled.t, styled.dur), (105.0, 40.0));
    // Read off the answer as the model writes it.
    let call = naivepost::effects_ask::call_of_args(&serde_json::json!({
        "clip": 3, "kind": "zoom", "start": 5, "end": 45, "closer": 1.3, "glide": 2, "keep": "top"
    }))
    .expect("a zoom");
    assert_eq!(
        ZoomStyle::of(&call),
        ZoomStyle {
            closer: Some(1.3),
            glide: Some(2.0),
            keep_top: true
        }
    );
    // Left out: the app's own default, as before.
    let plain = pass::defaults_styled(
        "zoom",
        100.0,
        (5.0, 11.0),
        None,
        &naivepost::cut_effects_pass::ZoomStyle::default(),
    );
    assert_eq!(
        (plain.cx, plain.cy, plain.hf),
        (Some(0.5), Some(0.5), Some(pass::ZOOM_HEIGHT))
    );
    assert_eq!(plain.trans, pass::glide(6.0));
    // Past the range, held to it; a glide past half the zoom, held to half.
    let deep = pass::defaults_styled(
        "zoom",
        0.0,
        (0.0, 3.0),
        None,
        &ZoomStyle::of(&Call {
            kind: "zoom".into(),
            closer: Some(9.0),
            glide: Some(5.0),
            ..Default::default()
        }),
    );
    assert!((deep.hf.unwrap() - 1.0 / pass::CLOSER_RANGE.1).abs() < 1e-9);
    assert_eq!(deep.trans, 1.5);
}

#[test]
fn f3_11_a_zoom_lands_on_its_scenes_camera_and_stays_close_into_the_cut() {
    let segs = vec![
        scene(0.0, 30.0, 0),
        scene(30.0, 60.0, 1),
        scene(60.0, 90.0, 0),
        scene(90.0, 120.0, 0), // the same camera carries on
    ];
    let zoom = |t: f64, dur: f64| Fx {
        kind: "zoom".into(),
        t,
        dur,
        trans: 2.0,
        tout: 2.0,
        cam: 0,
        ..Default::default()
    };
    let mut effects = vec![
        zoom(10.0, 20.0),
        zoom(35.0, 25.0),
        zoom(65.0, 25.0),
        zoom(95.0, 10.0),
    ];
    pass::fit_to_scenes(&mut effects, &segs);
    assert_eq!(effects[0].cam, 0);
    assert_eq!(
        effects[0].tout, 0.0,
        "to its scene's end, where the picture cuts to the other camera: no glide out"
    );
    assert_eq!(
        effects[1].cam, 1,
        "a zoom in the second camera's scene is that camera's, or it is never drawn"
    );
    assert_eq!(effects[1].tout, 0.0);
    assert_eq!(
        effects[2].tout, 2.0,
        "the same camera carries on: the glide stays, or the cut would jump"
    );
    assert_eq!(
        effects[3].tout, 2.0,
        "ending inside its scene: the glide stays"
    );
}

#[test]
fn f3_11_each_clip_says_whose_shot_it_is_and_what_is_said() {
    let batch = Clips::new(&[(1, 0.0, 30.0), (2, 30.0, 30.0)]);
    let segs = vec![scene(0.0, 30.0, 0), scene(30.0, 60.0, 1)];
    let cameras = vec!["cam1.deblurred".to_string(), "cam2".to_string()];
    let people = vec![
        Person {
            speaker: "SPEAKER_01".into(),
            name: "Carl Mikael Björn".into(),
            camera: "cam1".into(),
            ..Default::default()
        },
        Person {
            speaker: "SPEAKER_00".into(),
            name: "Thomas Bocek".into(),
            camera: "cam2".into(),
            ..Default::default()
        },
    ];
    let line = |start: f64, end: f64, source: &str, who: &str, text: &str| SessionLine {
        start,
        end,
        source: source.into(),
        who: who.into(),
        text: text.into(),
    };
    let said = vec![
        line(
            2.0,
            9.0,
            "cam1",
            "SPEAKER_01",
            "Yeah, you can reach out to me anytime, I am available for that and more.",
        ),
        line(
            2.0,
            9.0,
            "cam2",
            "SPEAKER_01",
            "yeah you can reach out to me anytime i am available for that and more",
        ),
        line(0.0, 30.0, "cam1", "EVENT", "Calm; a man in a suit"),
        line(31.0, 33.0, "cam2", "SPEAKER_00", "Cool, thanks."),
    ];
    let notes = pass::clip_notes(&batch, &segs, &cameras, &people, &said);
    let of = |n: u32| {
        notes
            .iter()
            .find(|(clip, _)| *clip == n)
            .map(|(_, lines)| lines.clone())
            .unwrap()
    };
    assert_eq!(
        of(1),
        vec![
            "  SHOWN: camera 1 (cam1.deblurred) \u{2014} Carl Mikael Björn".to_string(),
            "  [+2.0s] Carl Mikael Björn: Yeah, you can reach out to me anytime, I am \u{2026}".to_string(),
        ],
        "who is on screen, then each line ONCE (two cameras' spellings), by name, its opening words"
    );
    assert_eq!(of(2)[0], "  SHOWN: camera 2 (cam2) \u{2014} Thomas Bocek");
    assert_eq!(of(2)[1], "  [+1.0s] Thomas Bocek: Cool, thanks.");
    let user =
        naivepost::effects_ask::user_message_with(&batch, &[], &["1".into(), "2".into()], &notes);
    assert!(
        user.contains("CLIP 1: 30.0 s long\n  SHOWN: camera 1"),
        "the notes stand under their clip: {user}"
    );
    // The User Context goes ahead of the brief (the system's rule announces it and ends in a colon).
    let asked = clip_pass_ask::with_context("Zooms: 1.3 closer.", &user);
    assert!(asked.starts_with("Zooms: 1.3 closer.\n\n"), "{asked}");
    assert_eq!(
        clip_pass_ask::with_context("  ", &user),
        user,
        "no context, the brief alone"
    );
}
