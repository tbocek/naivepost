// F3.13 Audio shift by hand — the rules without a window: the stepper's steps, its time text read and written,
// what stretch of its camera a shift covers and which one wins, the record on disk (and the older reaches read in
// the new spellings), the clamp, and the render's audio arguments (the sound MOVED: read from file second x − d,
// silent only before the file's first second), with one real ffmpeg render proving it.

use naivepost::cut::{Cut, EffectKind, Fx, Seg};
use naivepost::fx_audio_shift::{self as shift, Form};
use naivepost::ms_stepper::{
    banded_down, banded_up, format_ms, magnitude_of, parse_ms, scroll_steps,
};
use naivepost::produce_render as render;

// --- the stepper ------------------------------------------------------------------------------------------------

#[test]
fn f3_13_steps_move_the_leading_digit() {
    assert_eq!(magnitude_of(1), 1);
    assert_eq!(magnitude_of(45), 10);
    assert_eq!(magnitude_of(999), 100);
    assert_eq!(magnitude_of(1000), 1000);
    // Up through the bands: 1 ms steps under 10, 10 ms to 90, 100 ms under a second, whole seconds after.
    let mut up = vec![0];
    for _ in 0..22 {
        up.push(banded_up(*up.last().unwrap()));
    }
    assert_eq!(
        up,
        vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 200, 300, 400]
    );
    // Off-band values round onto the band in the direction pressed; a boundary crossed is landed on.
    assert_eq!(banded_up(95), 100);
    assert_eq!(banded_up(120), 200);
    assert_eq!(banded_down(100), 90);
    assert_eq!(banded_down(10), 9);
    assert_eq!(banded_down(125), 100);
    assert_eq!(banded_down(1000), 900);
    assert_eq!(banded_up(1000), 2000);
}

#[test]
fn f3_13_steps_mirror_through_nought() {
    assert_eq!(banded_down(0), -1);
    assert_eq!(banded_down(-1), -2);
    assert_eq!(banded_down(-9), -10);
    assert_eq!(banded_down(-90), -100);
    assert_eq!(banded_up(-100), -90);
    assert_eq!(banded_up(-10), -9);
    assert_eq!(banded_up(-1), 0);
    for value in [-4000, -250, -37, -1, 0, 1, 37, 250, 4000] {
        assert_eq!(banded_up(-value), -banded_down(value), "mirror at {value}");
    }
}

#[test]
fn f3_13_time_is_shown_in_ms_under_a_tenth_else_in_seconds() {
    assert_eq!(format_ms(0), "0ms");
    assert_eq!(format_ms(20), "20ms");
    assert_eq!(format_ms(-99), "-99ms");
    assert_eq!(format_ms(100), "0.1s");
    assert_eq!(format_ms(120), "0.12s");
    assert_eq!(format_ms(-250), "-0.25s");
    assert_eq!(format_ms(1000), "1s");
    assert_eq!(format_ms(2500), "2.5s");
    assert_eq!(format_ms(1234), "1.234s");
}

#[test]
fn f3_13_typed_time_reads_back() {
    assert_eq!(parse_ms("20ms"), Some(20));
    assert_eq!(parse_ms(" 0.2s "), Some(200));
    assert_eq!(parse_ms("200"), Some(200));
    assert_eq!(parse_ms("0,5s"), Some(500));
    assert_eq!(parse_ms("-0.12s"), Some(-120));
    assert_eq!(parse_ms("\u{2212}40ms"), Some(-40));
    assert_eq!(parse_ms("+3 ms"), Some(3));
    assert_eq!(parse_ms("1.5S"), Some(1500));
    for junk in ["", "-", "1.", ".5", "abc", "1e3", "12x", "1.2.3", "ms"] {
        assert_eq!(parse_ms(junk), None, "{junk:?} is not a time");
    }
    // What is shown reads back as what it was.
    for ms in [-5000, -250, -99, -1, 0, 7, 99, 100, 120, 4321] {
        assert_eq!(parse_ms(&format_ms(ms)), Some(ms));
    }
}

#[test]
fn f3_13_the_wheel_adds_fractions_up_to_whole_steps() {
    assert_eq!(scroll_steps(0.0, -1.0), (1, 0.0));
    assert_eq!(scroll_steps(0.0, 2.0), (-2, 0.0));
    let (steps, left) = scroll_steps(0.0, -0.4);
    assert_eq!(steps, 0);
    let (steps, left) = scroll_steps(left, -0.7);
    assert_eq!(steps, 1);
    assert!((left + 0.1).abs() < 1e-9);
}

// --- which scenes ------------------------------------------------------------------------------------------------

fn scene(s: f64, e: f64, cam: i32) -> Seg {
    Seg {
        s,
        e,
        cam,
        ..Default::default()
    }
}

/// Camera 0 at 0–10 and 30–40, camera 1 at 10–20 and 40–50, a gap 20–30, a card at 50.
fn segs() -> Vec<Seg> {
    vec![
        scene(0.0, 10.0, 0),
        scene(10.0, 20.0, 1),
        scene(30.0, 40.0, 0),
        scene(40.0, 50.0, 1),
        Seg {
            s: 50.0,
            e: 50.0,
            dur: 3.0,
            ins: "assets/card.svg".into(),
            cam: 1,
            ..Default::default()
        },
    ]
}

/// A record as a file may hold it.
fn shift_fx(t: f64, cam: i32, delay: f64, reach: &str) -> Fx {
    Fx {
        kind: shift::KIND.into(),
        t,
        dur: 1.0,
        cam,
        delay,
        reach: reach.into(),
        ..Default::default()
    }
}

/// A shift as the form places it: camera `cam`, at `at`, over `reach`.
fn placed(segs: &[Seg], cam: i32, at: f64, reach: &str, delay_ms: i64) -> Fx {
    shift::apply(
        &Form {
            t: at,
            cam,
            delay_ms,
            reach: reach.into(),
            moves: String::new(),
        },
        segs,
    )
    .expect("placed")
}

#[test]
fn f3_13_this_scene_is_the_scene_at_the_marker_or_the_next_of_its_camera() {
    let segs = segs();
    assert_eq!(
        shift::target_scene(&segs, 1, 12.0),
        Some(1),
        "inside a scene of the camera"
    );
    assert_eq!(
        shift::target_scene(&segs, 1, 10.0),
        Some(1),
        "at its first second"
    );
    assert_eq!(
        shift::target_scene(&segs, 1, 25.0),
        Some(3),
        "in the gap: the next one"
    );
    assert_eq!(
        shift::target_scene(&segs, 1, 5.0),
        Some(1),
        "inside ANOTHER camera's scene: the next scene of this camera"
    );
    assert_eq!(
        shift::target_scene(&segs, 0, 45.0),
        None,
        "nothing of camera 0 after 45"
    );
    assert_eq!(
        shift::target_scene(&segs, 1, 50.0),
        None,
        "a card is no camera's scene"
    );
}

#[test]
fn f3_13_the_three_reaches_cover_a_stretch_from_the_marker() {
    let segs = segs();
    // Camera 1 shows 10–20 and 40–50; the marker at 15 lies in the first of them.
    let stretch = |t: f64, reach: &str| shift::stretch(&placed(&segs, 1, t, reach, 120), &segs);
    assert_eq!(
        stretch(15.0, shift::REACH_ON),
        Some((15.0, f64::INFINITY)),
        "from here on"
    );
    assert_eq!(
        stretch(15.0, shift::REACH_SCENE),
        Some((10.0, 20.0)),
        "the whole scene"
    );
    assert_eq!(
        stretch(15.0, shift::REACH_REST),
        Some((15.0, 20.0)),
        "the rest of it"
    );
    assert_eq!(
        stretch(25.0, shift::REACH_SCENE),
        Some((40.0, 50.0)),
        "between scenes: the next one"
    );
    assert_eq!(
        stretch(25.0, shift::REACH_REST),
        Some((25.0, 50.0)),
        "from the marker to its end"
    );
    let at = |fx: &Fx, x: f64| shift::delay_at(&segs, std::slice::from_ref(fx), 1, x);
    let on = placed(&segs, 1, 15.0, shift::REACH_ON, 120);
    assert_eq!(
        [
            at(&on, 14.9),
            at(&on, 15.0),
            at(&on, 25.0),
            at(&on, 45.0),
            at(&on, 900.0)
        ],
        [0.0, 0.12, 0.12, 0.12, 0.12],
        "every second of the camera from the marker on, gaps included"
    );
    let rest = placed(&segs, 1, 15.0, shift::REACH_REST, 120);
    assert_eq!(
        [
            at(&rest, 12.0),
            at(&rest, 15.0),
            at(&rest, 19.9),
            at(&rest, 20.0)
        ],
        [0.0, 0.12, 0.12, 0.0]
    );
    let scene = placed(&segs, 1, 15.0, shift::REACH_SCENE, 120);
    assert_eq!(
        [
            at(&scene, 9.9),
            at(&scene, 10.0),
            at(&scene, 19.9),
            at(&scene, 40.0)
        ],
        [0.0, 0.12, 0.12, 0.0]
    );
    assert_eq!(
        shift::delay_at(&segs, &[on], 0, 30.0),
        0.0,
        "another camera untouched"
    );
    // The record is a point: a short record at the form's start, drawn as the kind's badge.
    let fx = placed(&segs, 1, 15.0, shift::REACH_ON, 120);
    assert_eq!((fx.t, fx.dur), (15.0, shift::MARK_SECONDS));
}

#[test]
fn f3_13_the_shortest_stretch_wins_and_of_equals_the_later_record() {
    let segs = segs();
    let fx = vec![
        placed(&segs, 1, 12.0, shift::REACH_SCENE, 300),
        placed(&segs, 1, 15.0, shift::REACH_REST, 200),
        placed(&segs, 1, 0.0, shift::REACH_ON, 100),
        placed(&segs, 1, 30.0, shift::REACH_ON, 50),
    ];
    let at = |x: f64| shift::delay_at(&segs, &fx, 1, x);
    assert_eq!(at(11.0), 0.3, "the scene (10 s) beats from here on");
    assert_eq!(
        at(16.0),
        0.2,
        "the rest of the scene (5 s) beats the whole scene"
    );
    assert_eq!(at(25.0), 0.1, "only the first from here on covers 25");
    assert_eq!(at(41.0), 0.05, "a later from here on is the shorter one");
    // Equal stretches: the later record in the list (the last placed) — the user's two records at 137.5.
    let twins = vec![
        shift_fx(137.5, 0, 0.008, shift::REACH_ON),
        shift_fx(137.5, 0, 5.0, shift::REACH_ON),
    ];
    assert_eq!(shift::delay_at(&segs, &twins, 0, 140.0), 5.0);
    assert_eq!(shift::delay_at(&segs, &twins, 0, 137.0), 0.0);
}

#[test]
fn f3_13_the_render_steps_switch_where_a_stretch_starts_or_ends() {
    let segs = segs();
    let fx = vec![
        placed(&segs, 1, 15.0, shift::REACH_REST, 250),
        placed(&segs, 1, 44.0, shift::REACH_ON, -100),
    ];
    assert_eq!(
        shift::steps(&segs, &fx, 1, 10.0, 20.0),
        vec![(10.0, 0.0), (15.0, 0.25)]
    );
    assert_eq!(
        shift::steps(&segs, &fx, 1, 40.0, 50.0),
        vec![(40.0, 0.0), (44.0, -0.1)]
    );
    assert!(
        shift::steps(&segs, &fx, 0, 0.0, 10.0).is_empty(),
        "camera 0 has no shift"
    );
    // A speed split cuts 40–50 into pieces: each piece's steps on its own seconds.
    let piece = scene(46.0, 48.0, 1);
    assert_eq!(
        shift::steps_for_piece(&segs, &fx, &piece),
        vec![(0.0, -0.1)]
    );
    assert!(
        shift::steps_for_piece(&segs, &fx, &segs[4]).is_empty(),
        "a card has no camera sound"
    );
}

#[test]
fn f3_13_a_placed_shift_opens_again_on_its_point_and_reach() {
    let segs = segs();
    for (at, reach) in [
        (41.0, shift::REACH_ON),
        (15.0, shift::REACH_SCENE),
        (25.0, shift::REACH_REST),
    ] {
        let fx = placed(&segs, 1, at, reach, 80);
        let again = shift::apply(&Form::of(&fx), &segs).expect("placed again");
        assert_eq!(again, fx, "{reach:?}");
    }
}

#[test]
fn f3_13_a_press_takes_the_held_scene_then_the_band_then_the_line() {
    let cut = Cut {
        segs: segs(),
        ..Default::default()
    };
    let held = cut.segs[3].clone();
    assert_eq!(
        shift::pressed_scene(&cut, Some(&held), Some(1.0), Some(12.0)),
        Some(3)
    );
    assert_eq!(
        shift::pressed_scene(&cut, None, Some(1.0), Some(12.0)),
        Some(0)
    );
    assert_eq!(shift::pressed_scene(&cut, None, None, Some(12.0)), Some(1));
    assert_eq!(
        shift::pressed_scene(&cut, None, None, Some(25.0)),
        None,
        "a gap is no scene"
    );
    assert_eq!(shift::pressed_scene(&cut, None, None, None), None);
    let fx = shift::initial(&cut, 1, Some(12.0)).expect("a scene");
    assert_eq!(
        (fx.kind.as_str(), fx.t, fx.cam, fx.reach.as_str()),
        (shift::KIND, 12.0, 1, shift::REACH_ON),
        "the marker at the line, from here on"
    );
    assert_eq!(
        shift::initial(&cut, 1, None).map(|fx| fx.t),
        Some(10.0),
        "a held scene with no moment: its first second"
    );
    assert_eq!(
        shift::initial(&cut, 1, Some(25.0)).map(|fx| fx.t),
        Some(10.0),
        "a moment outside the scene is not its marker"
    );
    assert_eq!(fx.effect_kind(), Some(EffectKind::AudioShift));
}

#[test]
fn f3_13_apply_places_nought_and_refuses_a_scene_that_is_not_there() {
    let segs = segs();
    let form = Form {
        t: 12.0,
        cam: 1,
        delay_ms: 0,
        reach: shift::REACH_ON.into(),
        moves: String::new(),
    };
    // 2026-11-20: nought is a shift too — the camera as filmed from its start (refused until then).
    let nought = shift::apply(&form, &segs).expect("a shift of 0 is placed");
    assert_eq!((nought.delay, nought.t, nought.cam), (0.0, 12.0, 1));
    let placed = shift::apply(
        &Form {
            delay_ms: 120,
            ..form.clone()
        },
        &segs,
    )
    .expect("placed");
    assert_eq!(
        (placed.delay, placed.reach.as_str(), placed.t, placed.dur),
        (0.12, shift::REACH_ON, 12.0, shift::MARK_SECONDS),
        "a point at the start"
    );
    let one = shift::apply(
        &Form {
            delay_ms: -9000,
            reach: shift::REACH_SCENE.into(),
            ..form.clone()
        },
        &segs,
    )
    .expect("placed");
    assert_eq!(
        one.delay,
        -(shift::MAX_MS as f64) / 1000.0,
        "held to the bound"
    );
    for reach in [shift::REACH_SCENE, shift::REACH_REST] {
        let refused = shift::apply(
            &Form {
                t: 45.5,
                cam: 0,
                delay_ms: 50,
                reach: reach.into(),
                moves: String::new(),
            },
            &segs,
        );
        assert!(refused
            .unwrap_err()
            .starts_with("no scene shown from camera 1 lies at or after 00:45.5"));
    }
    let late_on = shift::apply(
        &Form {
            t: 45.5,
            cam: 0,
            delay_ms: 50,
            reach: shift::REACH_ON.into(),
            moves: String::new(),
        },
        &segs,
    );
    assert!(
        late_on.is_ok(),
        "from here on needs no scene after the marker"
    );
    let nothing = shift::apply(
        &Form {
            t: 0.0,
            cam: 5,
            delay_ms: 50,
            reach: shift::REACH_ON.into(),
            moves: String::new(),
        },
        &segs,
    );
    assert!(nothing
        .unwrap_err()
        .starts_with("no scene is shown from camera 6"));
}

#[test]
fn f3_13_the_caption_and_the_status_name_the_reach() {
    let segs = segs();
    let on = placed(&segs, 1, 15.0, shift::REACH_ON, 5000);
    assert_eq!(shift::caption(&on), "+5s from here on");
    assert_eq!(
        shift::caption(&placed(&segs, 1, 15.0, shift::REACH_SCENE, -40)),
        "-40ms this scene"
    );
    assert_eq!(
        shift::caption(&placed(&segs, 1, 15.0, shift::REACH_REST, 120)),
        "+0.12s rest of this scene"
    );
    assert!(
        shift::placed_status(&on).contains("from 00:15 on"),
        "{}",
        shift::placed_status(&on)
    );
}

// --- the record --------------------------------------------------------------------------------------------------

#[test]
fn f3_13_the_record_is_two_new_keys_written_only_when_set() {
    let old =
        r#"{"segs":[{"s":0.0,"e":5.0}],"fx":[{"kind":"volume","t":1.0,"dur":2.0,"gain":2.0}]}"#;
    let cut: Cut = serde_json::from_str(old).expect("an older file loads");
    let text = serde_json::to_string(&cut).expect("saves");
    assert!(!text.contains("delay") && !text.contains("reach"), "{text}");
    let fx = shift_fx(3.0, 1, -0.04, shift::REACH_SCENE);
    let text = serde_json::to_string(&fx).expect("saves");
    assert!(
        text.contains(r#""kind":"audioshift""#)
            && text.contains(r#""delay":-0.04"#)
            && text.contains(r#""reach":"scene""#),
        "{text}"
    );
    let back: Fx = serde_json::from_str(&text).expect("loads");
    assert_eq!(back, fx);
}

#[test]
fn f3_13_older_reaches_load_in_the_new_spellings() {
    let dir = std::env::temp_dir().join(format!("np-shift-reach-{}.naivepost", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("cut")).unwrap();
    // The user's 10-interview record: two shifts at 137.5 with reach "all"; and the other older spellings.
    std::fs::write(
        dir.join("cut/cut.json"),
        r#"{"segs":[{"s":0.0,"e":200.0}],"fx":[
            {"kind":"audioshift","t":137.5,"dur":1.0,"delay":0.008,"reach":"all"},
            {"kind":"audioshift","t":137.5,"dur":1.0,"delay":5.0,"reach":"all"},
            {"kind":"audioshift","t":10.0,"dur":1.0,"delay":0.1,"reach":"start"},
            {"kind":"audioshift","t":11.0,"dur":1.0,"delay":0.1,"reach":"end"},
            {"kind":"audioshift","t":12.0,"dur":1.0,"delay":0.1}]}"#,
    )
    .unwrap();
    let tree = naivepost::layout::Tree::new(&dir).expect("a project tree");
    let cut = naivepost::cut::load(&tree).expect("loads");
    let reaches: Vec<&str> = cut.fx.iter().map(|fx| fx.reach.as_str()).collect();
    assert_eq!(reaches, vec!["on", "on", "on", "on", "scene"]);
    assert_eq!(
        (cut.fx[0].t, cut.fx[1].t),
        (137.5, 137.5),
        "the marker kept"
    );
    assert_eq!(
        shift::delay_at(&cut.segs, &cut.fx[..2], 0, 150.0),
        5.0,
        "the later of the two"
    );
    naivepost::cut::save(&cut, &tree).expect("saves");
    let text = std::fs::read_to_string(dir.join("cut/cut.json")).unwrap();
    assert!(
        !text.contains(r#""all""#) && !text.contains(r#""start""#) && !text.contains(r#""end""#),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f3_13_the_clamp_keeps_a_shift_whatever_the_cut_dropped() {
    let cut = Cut {
        segs: vec![scene(0.0, 5.0, 0)],
        fx: vec![
            shift_fx(100.0, 1, 0.1, shift::REACH_ON),
            shift_fx(200.0, 0, 0.1, shift::REACH_SCENE),
        ],
        ..Default::default()
    };
    let clamped = naivepost::cut_clamp::clamp_to_cut(&cut);
    assert_eq!(clamped.dropped, 0);
    assert_eq!(clamped.kept, cut.fx);
}

// --- the render ----------------------------------------------------------------------------------------------------

fn clip(steps: &[(f64, f64)]) -> render::Clip {
    render::Clip {
        no: 1,
        on_screen: 4.0,
        rate: 1.0,
        frame: (1920, 1080),
        src: (1920, 1080),
        camera_depth: 1.0,
        audio_shift: steps.to_vec(),
        ..Default::default()
    }
}

fn value_after(argv: &[String], flag: &str) -> Vec<String> {
    argv.windows(2)
        .filter(|pair| pair[0] == flag)
        .map(|pair| pair[1].clone())
        .collect()
}

#[test]
fn f3_13_the_render_moves_the_sound_and_pads_only_before_the_file() {
    assert!(render::shift_pieces(&clip(&[]), 10.0).is_empty());
    // +2 s at file second 10: the sound comes from 8 s on, no silence.
    assert_eq!(
        render::shift_pieces(&clip(&[(0.0, 2.0)]), 10.0),
        vec![render::ShiftPiece {
            read_from: 8.0,
            head: 0.0,
            length: 4.0
        }]
    );
    // −0.25 s: from 10.25 on.
    assert_eq!(
        render::shift_pieces(&clip(&[(0.0, -0.25)]), 10.0),
        vec![render::ShiftPiece {
            read_from: 10.25,
            head: 0.0,
            length: 4.0
        }]
    );
    // +3 s at file second 1: the file has no second −2, so 2 s of silence, then the file from 0.
    assert_eq!(
        render::shift_pieces(&clip(&[(0.0, 3.0)]), 1.0),
        vec![render::ShiftPiece {
            read_from: 0.0,
            head: 2.0,
            length: 4.0
        }]
    );
    // A shift starting inside the clip: the sound switches there.
    assert_eq!(
        render::shift_pieces(&clip(&[(0.0, 0.0), (1.5, 1.0)]), 10.0),
        vec![
            render::ShiftPiece {
                read_from: 10.0,
                head: 0.0,
                length: 1.5
            },
            render::ShiftPiece {
                read_from: 10.5,
                head: 0.0,
                length: 2.5
            },
        ]
    );
    // A sound that is not the clip's own footage is not moved.
    let mut card = clip(&[(0.0, 0.3)]);
    card.sound_input = 1;
    assert!(render::shift_pieces(&card, 10.0).is_empty());
}

#[test]
fn f3_13_the_encode_reads_the_moved_sound_as_its_own_inputs() {
    let settings = naivepost::project::Produce::default();
    let out = std::path::Path::new("/tmp/out.mkv");
    let inputs = [("video", Some("/tmp/cam2.mp4"))];
    let argv = |c: &render::Clip| {
        render::encode_command_with(c, &settings, &inputs, None, out, false, 10.0)
    };
    let plain = argv(&clip(&[]));
    assert_eq!(value_after(&plain, "-t"), vec!["4.000".to_string()]);
    assert_eq!(value_after(&plain, "-i"), vec!["/tmp/cam2.mp4".to_string()]);
    let graph = value_after(&plain, "-filter_complex").join("");
    assert!(graph.contains("[0:a]"), "{graph}");
    let moved = argv(&clip(&[(0.0, 0.0), (1.5, 2.0)]));
    assert_eq!(
        value_after(&moved, "-i").len(),
        3,
        "the picture and two moved pieces: {moved:?}"
    );
    assert_eq!(
        value_after(&moved, "-ss"),
        vec!["10.000", "10.000", "9.500"]
    );
    assert_eq!(
        value_after(&moved, "-t"),
        vec!["4.000", "1.500", "2.500"],
        "the picture's own read is not lengthened, each piece reads its own seconds"
    );
    let graph = value_after(&moved, "-filter_complex").join("");
    assert!(
        graph.contains("[1:a]asetpts=PTS-STARTPTS,apad,atrim=end=1.500[sh0];")
            && graph.contains("[2:a]asetpts=PTS-STARTPTS,apad,atrim=end=2.500[sh1];")
            && graph.contains("[sh0][sh1]concat=n=2:v=0:a=1[cam];[cam]"),
        "{graph}"
    );
    assert!(
        !graph.contains("[0:a]") && !graph.contains("adelay=delays=2000"),
        "{graph}"
    );
    // With a speed: the pieces are file seconds, the rate's chain follows the joined sound.
    let mut sped = clip(&[(0.0, 1.0)]);
    sped.rate = 2.0;
    let fast = argv(&sped);
    assert_eq!(
        value_after(&fast, "-t"),
        vec!["8.000", "8.000", "4.000"],
        "{fast:?}"
    );
    let graph = value_after(&fast, "-filter_complex").join("");
    assert!(graph.contains("[sh0]anull[cam];[cam]atempo"), "{graph}");
}

/// A 6 s clip whose sound is silent but for a 440 Hz tone from second 3 to 4: where the tone lands in a render tells
/// which file second the sound came from.
fn tone_clip(path: &std::path::Path) {
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=gray:size=64x36:rate=25:duration=6",
            "-f",
            "lavfi",
            "-i",
            "aevalsrc='if(between(t,3,4),sin(2*PI*440*t),0)':s=48000:d=6",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ])
        .arg(path)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the tone clip was written");
}

/// The loudness of each 0.1 s of a file's sound, as ffmpeg's astats reads it (RMS dB per window).
fn loud_windows(path: &std::path::Path) -> Vec<f64> {
    let out = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args([
            "-af",
            "aresample=48000,asetnsamples=4800,astats=metadata=1:reset=1,ametadata=print:key=lavfi.astats.Overall.RMS_level:file=-",
            "-f", "null", "-",
        ])
        .output()
        .expect("ffmpeg runs");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.strip_prefix("lavfi.astats.Overall.RMS_level="))
        .map(|v| v.trim().parse::<f64>().unwrap_or(-200.0))
        .collect()
}

#[test]
fn f3_13_a_real_render_hears_the_tone_earlier_with_no_silence_at_the_head() {
    let dir = std::env::temp_dir().join(format!("np-shift-render-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("cam.mp4");
    tone_clip(&source);
    let file = source.to_string_lossy().to_string();
    let settings = naivepost::project::Produce::default();
    let render_at = |steps: &[(f64, f64)], seek: f64, name: &str| -> Vec<f64> {
        let out = dir.join(name);
        let mut c = clip(steps);
        c.on_screen = 2.0;
        let inputs = [("video", Some(file.as_str()))];
        let argv = render::encode_command_with(&c, &settings, &inputs, None, &out, false, seek);
        let ran = std::process::Command::new(&argv[0])
            .args(["-y", "-v", "error"])
            .args(&argv[1..])
            .output()
            .expect("ffmpeg runs");
        assert!(
            ran.status.success(),
            "{argv:?}: {}",
            String::from_utf8_lossy(&ran.stderr)
        );
        loud_windows(&out)
    };
    let loud =
        |windows: &[f64], from: usize, to: usize| windows[from..to].iter().all(|db| *db > -30.0);
    let quiet =
        |windows: &[f64], from: usize, to: usize| windows[from..to].iter().all(|db| *db < -60.0);
    // Unshifted, the clip at file seconds 3–5 opens on the tone (3–4) and is quiet after.
    let plain = render_at(&[], 3.0, "plain.mkv");
    assert!(plain.len() >= 19, "{plain:?}");
    assert!(loud(&plain, 1, 9) && quiet(&plain, 11, 19), "{plain:?}");
    let later = render_at(&[(0.0, 2.0)], 4.0, "later.mkv");
    assert!(later.len() >= 19, "{later:?}");
    assert!(
        quiet(&later, 1, 9) && loud(&later, 11, 19),
        "+2 s at file 4–6: the sound is the file's 2–4, the tone in the clip's second half: {later:?}"
    );
    // +1 s on file seconds 4–6: the sound is the file's 3–5, the tone heard from the clip's head on — the first build's
    // padding put a second of silence there and then the file's (quiet) 4–5.
    let head = render_at(&[(0.0, 1.0)], 4.0, "head.mkv");
    assert!(
        loud(&head, 1, 9) && quiet(&head, 11, 19),
        "+1 s at file 4–6: the tone (file 3–4) from the clip's first windows: {head:?}"
    );
    // −1 s on file seconds 2–4: the sound is the file's 3–5, the tone at the head.
    let earlier = render_at(&[(0.0, -1.0)], 2.0, "earlier.mkv");
    assert!(
        loud(&earlier, 1, 9) && quiet(&earlier, 11, 19),
        "{earlier:?}"
    );
    // Sound from before the file's first second is silence: +3 s at file 1–3 asks for the file's −2…0.
    let before = render_at(&[(0.0, 3.0)], 1.0, "before.mkv");
    assert!(before.len() >= 19 && quiet(&before, 0, 19), "{before:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// §06-effects#2 (2026-11-19, the user's rule): a point in time is a round badge, a stretch with a start and a stop is
/// always a bar, however short at the band's scale, drawn at least `BAR_MIN_PX` wide (a 4 s image at the opening
/// zoom was a badge with no start and stop).
#[test]
fn sec_06_2_only_a_point_is_a_badge_and_a_short_stretch_is_a_bar() {
    use naivepost::fx_lane;
    let image = Fx {
        kind: "svg".into(),
        t: 12.0,
        dur: 4.0,
        src: "logo.png".into(),
        ..Default::default()
    };
    assert!(
        !fx_lane::drawn_as_badge(&image, 16.0),
        "a 4 s image at 4 px/s is a bar"
    );
    assert!(!fx_lane::drawn_as_badge(&image, 1.0), "however short");
    assert_eq!(fx_lane::drawn_width(3.0), fx_lane::BAR_MIN_PX);
    assert_eq!(fx_lane::drawn_width(40.0), 40.0);
    let shift = shift_fx(15.0, 1, 0.1, shift::REACH_ON);
    assert!(
        fx_lane::drawn_as_badge(&shift, 400.0),
        "a point is a badge however wide its record"
    );
}

// --- what is moved (2026-11-20) ------------------------------------------------------------------------------------
// The person's report on the first build, which moved the SOUND: "if it now switches the videos from one lane to the
// other, the audio jumps by 1sec … the audio needs to stay in sync, the video needs to shift". The picture is moved by
// default; moving the sound stays a choice.

/// A shift that moves the sound, as the form writes it.
fn sound_fx(t: f64, cam: i32, delay: f64, reach: &str) -> Fx {
    Fx {
        moves: shift::MOVES_SOUND.into(),
        ..shift_fx(t, cam, delay, reach)
    }
}

#[test]
fn f3_13_the_picture_moves_by_default_and_the_sound_on_request() {
    // The record: an older shift (no `moves`) moves the picture; only `"sound"` is written.
    let older: Fx =
        serde_json::from_str(r#"{"kind":"audioshift","t":0.0,"dur":1.0,"delay":1.0,"reach":"on"}"#)
            .expect("an older shift loads");
    assert_eq!(shift::moves_of(&older.moves), shift::MOVES_PICTURE);
    let text = serde_json::to_string(&older).expect("saves");
    assert!(
        !text.contains("moves"),
        "the default is not written: {text}"
    );
    let text = serde_json::to_string(&sound_fx(0.0, 1, 1.0, shift::REACH_ON)).expect("saves");
    assert!(text.contains(r#""moves":"sound""#), "{text}");

    // The form carries the choice both ways; a new form moves the picture.
    let segs = segs();
    let picture = placed(&segs, 1, 12.0, shift::REACH_ON, 1000);
    assert_eq!(picture.moves, "", "a new shift moves the picture");
    let form = Form {
        moves: shift::MOVES_SOUND.into(),
        ..Form::of(&picture)
    };
    let sound = shift::apply(&form, &segs).expect("placed");
    assert_eq!(sound.moves, "sound");
    assert_eq!(Form::of(&sound).moves, "sound");

    // What a player is asked: (picture lead, sound delay behind the picture).
    assert_eq!(
        shift::player_at(&segs, std::slice::from_ref(&picture), 1, 15.0),
        (1.0, 1.0),
        "the picture read 1 s on, the sound 1 s behind it: back on the session clock"
    );
    assert_eq!(
        shift::player_at(&segs, std::slice::from_ref(&sound), 1, 15.0),
        (0.0, 1.0)
    );
    assert_eq!(
        shift::player_at(&segs, std::slice::from_ref(&picture), 0, 5.0),
        (0.0, 0.0),
        "camera 0 untouched"
    );

    // Said from the side that moves.
    assert!(
        shift::placed_status(&picture)
            .starts_with("the picture of camera 2 shows 1s earlier than its sound"),
        "{}",
        shift::placed_status(&picture)
    );
    assert!(
        shift::placed_status(&sound)
            .starts_with("the sound of camera 2 plays 1s later than its picture"),
        "{}",
        shift::placed_status(&sound)
    );
}

#[test]
fn f3_13_the_render_cuts_a_piece_where_a_picture_shift_starts_and_reads_its_picture_on() {
    let segs = vec![scene(0.0, 30.0, 0), scene(30.0, 60.0, 1)];
    // From 10 s to the scene's end on camera 1? No: on camera 0, which shows 0–30.
    let rest = shift_fx(10.0, 0, 1.0, shift::REACH_REST);
    let pieces = shift::split_at_leads(&segs, std::slice::from_ref(&rest), segs.clone());
    assert_eq!(
        pieces.iter().map(|p| (p.s, p.e)).collect::<Vec<_>>(),
        vec![(0.0, 10.0), (10.0, 30.0), (30.0, 60.0)],
        "cut where the picture's lead changes, nowhere else"
    );
    assert_eq!(
        pieces
            .iter()
            .map(|p| shift::lead_for_piece(&segs, std::slice::from_ref(&rest), p))
            .collect::<Vec<_>>(),
        vec![0.0, 1.0, 0.0]
    );
    // The moved sound of the led piece brings it back: one step of the same delay.
    assert_eq!(
        shift::steps_for_piece(&segs, std::slice::from_ref(&rest), &pieces[1]),
        vec![(0.0, 1.0)]
    );
    // A shift that moves the sound cuts nothing: its steps switch the sound inside the clip as before.
    let moved_sound = sound_fx(10.0, 0, 1.0, shift::REACH_REST);
    let whole = shift::split_at_leads(&segs, std::slice::from_ref(&moved_sound), segs.clone());
    assert_eq!(whole, segs);
    assert_eq!(shift::lead_for_piece(&segs, &[moved_sound], &whole[0]), 0.0);

    // The picture's ends held: past the file's last second on a lead, before its first on a negative one.
    let mut led = clip(&[(0.0, 1.0)]);
    led.picture_lead = 1.0;
    assert_eq!(
        render::lead_pad(&led).as_deref(),
        Some("tpad=stop_mode=clone:stop_duration=1.000,trim=duration=4.000,setpts=PTS-STARTPTS")
    );
    let mut early = clip(&[(0.0, -0.5)]);
    early.picture_lead = -0.5;
    early.picture_head = 0.3;
    assert_eq!(
        render::lead_pad(&early).as_deref(),
        Some("tpad=start_mode=clone:start_duration=0.300,trim=duration=4.000,setpts=PTS-STARTPTS")
    );
    assert_eq!(
        render::lead_pad(&clip(&[])),
        None,
        "an unmoved picture is not padded"
    );
    // A read clamped to the file's first second: the sound still comes from the clip's own session second. The picture
    // asked file −0.3 (session second 0.2, led −0.5): the seek is 0, the sound reads file 0.2.
    assert_eq!(
        render::shift_pieces(&early, 0.0),
        vec![render::ShiftPiece {
            read_from: 0.2,
            head: 0.0,
            length: 4.0
        }]
    );
}

/// A 6 s clip whose picture flashes white from second 3 to 4 while a 440 Hz tone sounds: filmed in step.
fn flash_and_tone_clip(path: &std::path::Path) {
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:size=64x36:rate=25:duration=6,geq=lum='if(between(T,3,4),235,16)':cb=128:cr=128",
            "-f",
            "lavfi",
            "-i",
            "aevalsrc='if(between(t,3,4),sin(2*PI*440*t),0)':s=48000:d=6",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ])
        .arg(path)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the flash clip was written");
}

/// The mean brightness of each frame of a file's picture.
fn bright_frames(path: &std::path::Path) -> Vec<f64> {
    let out = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args([
            "-vf",
            "signalstats,metadata=print:key=lavfi.signalstats.YAVG:file=-",
            "-f",
            "null",
            "-",
        ])
        .output()
        .expect("ffmpeg runs");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.strip_prefix("lavfi.signalstats.YAVG="))
        .map(|v| v.trim().parse::<f64>().unwrap_or(0.0))
        .collect()
}

#[test]
fn f3_13_a_real_render_moves_the_picture_and_keeps_the_sound_on_the_clock() {
    let dir = std::env::temp_dir().join(format!("np-shift-picture-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("cam.mp4");
    flash_and_tone_clip(&source);
    let file = source.to_string_lossy().to_string();
    let settings = naivepost::project::Produce::default();
    // A clip of session seconds 2–4 (file 2–4), as the render plans one under a picture shift of +1 s: the picture read
    // 1 s on, the sound moved back by the same second.
    let render = |lead: f64, seek: f64, name: &str| -> (Vec<f64>, Vec<f64>) {
        let out = dir.join(name);
        let mut c = clip(if lead != 0.0 { &[(0.0, 1.0)] } else { &[] });
        c.on_screen = 2.0;
        c.picture_lead = lead;
        let inputs = [("video", Some(file.as_str()))];
        let argv =
            render::encode_command_with(&c, &settings, &inputs, None, &out, false, seek + lead);
        let ran = std::process::Command::new(&argv[0])
            .args(["-y", "-v", "error"])
            .args(&argv[1..])
            .output()
            .expect("ffmpeg runs");
        assert!(
            ran.status.success(),
            "{argv:?}: {}",
            String::from_utf8_lossy(&ran.stderr)
        );
        (bright_frames(&out), loud_windows(&out))
    };
    // The clip's two seconds as halves of its frames (the render's own rate), a few frames clear of the seam.
    let first = |frames: &[f64]| (2, frames.len() / 2 - 2);
    let second = |frames: &[f64]| (frames.len() / 2 + 2, frames.len());
    let white =
        |frames: &[f64], (from, to): (usize, usize)| frames[from..to].iter().all(|y| *y > 150.0);
    let dark =
        |frames: &[f64], (from, to): (usize, usize)| frames[from..to].iter().all(|y| *y < 60.0);
    let loud =
        |windows: &[f64], from: usize, to: usize| windows[from..to].iter().all(|db| *db > -30.0);
    let quiet =
        |windows: &[f64], from: usize, to: usize| windows[from..to].iter().all(|db| *db < -60.0);
    // Unmoved: file 2–4 — dark then the flash, the tone with it, in the clip's second half.
    let (plain_frames, plain_sound) = render(0.0, 2.0, "plain.mkv");
    assert!(
        plain_frames.len() >= 48 && plain_sound.len() >= 19,
        "{plain_frames:?}"
    );
    assert!(
        dark(&plain_frames, first(&plain_frames)) && white(&plain_frames, second(&plain_frames)),
        "{plain_frames:?}"
    );
    assert!(
        quiet(&plain_sound, 1, 9) && loud(&plain_sound, 11, 19),
        "{plain_sound:?}"
    );
    // The picture moved +1 s: the flash (file 3–4) is now in the clip's FIRST second; the tone stays where the session
    // clock has it, in the second — the sound did not move.
    let (frames, sound) = render(1.0, 2.0, "picture.mkv");
    assert_eq!(frames.len(), plain_frames.len(), "{frames:?}");
    assert!(
        white(&frames, first(&frames)) && dark(&frames, second(&frames)),
        "the picture read 1 s on: the flash first: {frames:?}"
    );
    assert!(
        quiet(&sound, 1, 9) && loud(&sound, 11, 19),
        "the sound on the session clock, unmoved: {sound:?}"
    );
    // Near the file's end the picture runs out a second early: its last frame is held, the clip keeps its length.
    let (end_frames, _) = render(1.0, 4.0, "end.mkv");
    assert!(
        end_frames.len() == plain_frames.len()
            && !white(&end_frames, (end_frames.len() - 3, end_frames.len())),
        "the clip keeps its 2 s of frames past the file's end: {} frames",
        end_frames.len()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f3_13_the_narrate_preview_reads_the_same_answer() {
    let cut = Cut {
        segs: vec![scene(0.0, 30.0, 0)],
        fx: vec![shift_fx(0.0, 0, 1.0, shift::REACH_ON)],
        ..Default::default()
    };
    assert_eq!(
        naivepost::narrate_preview_media::shift_at(&cut, 5.0),
        (1.0, 1.0)
    );
    assert_eq!(
        naivepost::narrate_preview_media::shown_second(&cut, 5.0),
        naivepost::narrate_preview_media::footage_second(&cut, 5.0) + 1.0,
        "the picture read 1 s on"
    );
    let sound = Cut {
        fx: vec![sound_fx(0.0, 0, 1.0, shift::REACH_ON)],
        ..cut.clone()
    };
    assert_eq!(
        naivepost::narrate_preview_media::shift_at(&sound, 5.0),
        (0.0, 1.0)
    );
    assert_eq!(
        naivepost::narrate_preview_media::shown_second(&sound, 5.0),
        naivepost::narrate_preview_media::footage_second(&sound, 5.0)
    );
}

/// 2026-11-20, the person: "I want to set a new time, and cancel the other one, so 0 is valid here. That means on this
/// lane, if I set another audio shift, the previous get overwritten." A later shift on the camera takes over from its
/// marker; 0 there ends the one before, in every reader.
#[test]
fn f3_13_a_later_shift_takes_over_and_nought_ends_the_one_before() {
    let segs = vec![
        scene(0.0, 60.0, 0),
        scene(60.0, 120.0, 1),
        scene(120.0, 180.0, 0),
    ];
    let first = shift_fx(0.0, 0, 1.0, shift::REACH_ON);
    let ended = shift_fx(30.0, 0, 0.0, shift::REACH_ON);
    let fx = vec![first.clone(), ended.clone()];
    assert_eq!(
        shift::player_at(&segs, &fx, 0, 10.0),
        (1.0, 1.0),
        "before the 0: +1 s"
    );
    assert_eq!(
        shift::player_at(&segs, &fx, 0, 40.0),
        (0.0, 0.0),
        "after it: as filmed"
    );
    assert_eq!(
        shift::player_at(&segs, &fx, 0, 150.0),
        (0.0, 0.0),
        "in the camera's next scene too"
    );
    // Another value later takes over the same way, and of two at one marker the one placed last.
    let again = shift_fx(130.0, 0, -0.5, shift::REACH_ON);
    let fx3 = vec![first.clone(), ended.clone(), again.clone()];
    assert_eq!(shift::player_at(&segs, &fx3, 0, 150.0), (-0.5, -0.5));
    let replaced = vec![first.clone(), shift_fx(0.0, 0, 2.0, shift::REACH_ON)];
    assert_eq!(
        shift::player_at(&segs, &replaced, 0, 10.0),
        (2.0, 2.0),
        "the one placed last at a marker"
    );
    // The render: the piece cut at the 0, the picture led before it and not after.
    let pieces = shift::split_at_leads(&segs, &fx, segs.clone());
    assert_eq!(
        pieces.iter().map(|p| (p.s, p.e)).collect::<Vec<_>>(),
        vec![(0.0, 30.0), (30.0, 60.0), (60.0, 120.0), (120.0, 180.0)]
    );
    assert_eq!(
        pieces
            .iter()
            .map(|p| shift::lead_for_piece(&segs, &fx, p))
            .collect::<Vec<_>>(),
        vec![1.0, 0.0, 0.0, 0.0]
    );
    // Moving the sound instead: its steps switch to 0 at the marker, inside one clip.
    let sounds = vec![
        sound_fx(0.0, 0, 1.0, shift::REACH_ON),
        Fx {
            moves: "sound".into(),
            ..ended
        },
    ];
    assert_eq!(
        shift::steps_for_piece(&segs, &sounds, &segs[0]),
        vec![(0.0, 1.0), (30.0, 0.0)]
    );
    // Said as what it does.
    assert!(
        shift::placed_status(&shift_fx(30.0, 0, 0.0, shift::REACH_ON))
            .starts_with("camera 1 plays as filmed from 00:30 on \u{2014} a shift before it on this camera ends there"),
        "{}",
        shift::placed_status(&shift_fx(30.0, 0, 0.0, shift::REACH_ON))
    );
}
