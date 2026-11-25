//! F2.10 Cameras and hearing (spec/05-cut.md): `naivepost::cut_cam` / `cut_hear` on two recordings laid out like
//! spec/img/05-rows.png, one camera at 0–37 and a second overlapping it from 20.

use std::collections::BTreeMap;

use naivepost::cut::{Cut, Seg};
use naivepost::cut_cam as cam;
use naivepost::timeline::{rows_for, Recording};

/// The first camera: 0–37, the figure's "camera 1 (17-25-06, 0:00–0:37)".
const CAM_ONE: &str = "17-25-06";
/// The second camera, whose shift correction the name plate carries (**2**).
const CAM_TWO: &str = "17-25-45";

/// The two recordings of the figure, overlapping from 20 — **3**, "both cameras filmed it".
fn pair() -> Vec<Recording> {
    vec![
        Recording {
            base: CAM_ONE.to_string(),
            start: 0.0,
            end: 37.0,
        },
        Recording {
            base: CAM_TWO.to_string(),
            start: 20.0,
            end: 37.0,
        },
    ]
}

fn film(s: f64, e: f64, row: i32) -> Seg {
    Seg {
        s,
        e,
        cam: row,
        ..Default::default()
    }
}

/// A card at the line: it owns no footage and answers to no row.
fn card(at: f64) -> Seg {
    Seg {
        s: at,
        e: at,
        ins: "assets/sting.mp4".into(),
        dur: 3.0,
        ..Default::default()
    }
}

/// Greedy colouring in start order puts the overlap on the lower row.
fn two_rows(cut: &Cut) -> Vec<usize> {
    rows_for(&pair(), cut)
}

#[test]
fn f2_10_s1_the_lens_badge_lights_on_the_row_a_scene_is_shown_from() {
    let scene = film(6.0, 12.0, 1);
    assert_eq!(
        cam::scene_row(&scene),
        1,
        "the badge reads the scene's own row"
    );
    assert!(
        cam::shown_from(cam::scene_row(&scene), 1),
        "lit on the row it is shown from"
    );
    assert!(
        !cam::shown_from(cam::scene_row(&scene), 0),
        "dark on the row above"
    );
    assert!(
        !cam::shown_from(cam::scene_row(&scene), 2),
        "and dark on the row below"
    );
}

#[test]
fn f2_10_s1_picking_a_row_says_which_camera_the_scene_uses() {
    let mut cut = Cut::default();
    cut.segs.push(film(6.0, 12.0, 0));
    let rows = two_rows(&cut);

    let said = cam::show_scene_from(&mut cut, 0, 1, &pair(), &rows)
        .expect("a kept scene has a picture to move");
    assert_eq!(
        said, "the scene at 0:06 is shown from 17-25-45 now",
        "the spec's own sentence, m:ss unpadded"
    );

    let scene = &cut.segs[0];
    assert_eq!(cam::scene_row(scene), 1);
    assert!(cam::shown_from(cam::scene_row(scene), 1));
    assert!(!cam::shown_from(cam::scene_row(scene), 0));
}

#[test]
fn f2_10_s1_a_row_with_no_recording_is_called_its_number() {
    let rows = two_rows(&Cut::default());
    assert_eq!(
        cam::row_name(0, &pair(), &rows),
        CAM_ONE,
        "the recording on the row speaks for it"
    );
    assert_eq!(cam::row_name(1, &pair(), &rows), CAM_TWO);

    assert_eq!(
        cam::row_name(2, &pair(), &rows),
        "row 3",
        "one-based, because that is how the page numbers rows"
    );
    assert_eq!(
        cam::row_name(0, &[], &[]),
        "row 1",
        "and a page with no recordings at all still has a row 1"
    );
}

#[test]
fn f2_10_s1_an_insert_has_no_picture_to_show_from_a_row() {
    let mut cut = Cut::default();
    cut.segs.push(card(40.0));
    let before = cut.segs[0].cam;
    let rows = two_rows(&cut);

    assert_eq!(
        cam::show_scene_from(&mut cut, 0, 1, &pair(), &rows),
        None,
        "a card answers to no row"
    );
    assert_eq!(
        cut.segs[0].cam, before,
        "and its cam stays as it was rather than becoming a number nothing reads"
    );

    // A press aimed at a scene the cut does not hold changes nothing either.
    assert_eq!(cam::show_scene_from(&mut cut, 9, 1, &pair(), &rows), None);
}

/// S1, **2**: the name plate spells a hand shift (−19.00 s) and, for a lane cut from a file, ` from <m:ss>`.
#[test]
fn f2_10_s1_the_name_plate_shows_a_shift_correction() {
    let plate = cam::name_plate(CAM_TWO, -19.0, 0.0);
    assert!(
        plate.starts_with(CAM_TWO),
        "the plate speaks for the recording: {plate}"
    );
    assert!(
        plate.ends_with("-19.00 s"),
        "signed and to two decimals, so it reads as a correction: {plate}"
    );

    assert_eq!(cam::name_plate(CAM_ONE, 0.0, 0.0), CAM_ONE);
    assert_eq!(cam::name_plate(CAM_TWO, 0.0, 60.0), "17-25-45 from 1:00");
    assert_eq!(
        cam::name_plate(CAM_TWO, 2.5, 60.0),
        "17-25-45 from 1:00 +2.50 s"
    );
}

/// The `rows` pins an older `cut.json` carries are still read: one re-runs the colouring around it, two are literal.
#[test]
fn f2_10_s1_a_pin_an_older_project_carries_is_still_read() {
    // (a) One pin onto the other's row: the colouring re-runs and the overlap gets a row of its own.
    let mut one = BTreeMap::new();
    one.insert(CAM_TWO.to_string(), 0);
    let cut = Cut {
        rows: one,
        ..Default::default()
    };
    let rows = rows_for(&pair(), &cut);
    assert_eq!(
        rows[1], 0,
        "the pinned recording is on the row it was pinned to"
    );
    assert_ne!(
        rows[0], rows[1],
        "and the overlap the pin made gets a row of its own: {rows:?}"
    );

    // (b) A pin is taken literal, even over what already sits there.
    let mut literal = BTreeMap::new();
    literal.insert(CAM_ONE.to_string(), 1);
    literal.insert(CAM_TWO.to_string(), 1);
    let cut = Cut {
        rows: literal,
        ..Default::default()
    };
    let rows = rows_for(&pair(), &cut);
    assert_eq!(
        rows,
        vec![1, 1],
        "both stay on the row the file named them, overlap and all"
    );
}

/// S1/S2: which scene a badge means: the held clip, else the kept scene the line stands in, else none.
#[test]
fn f2_10_s1_s2_a_badge_means_the_held_scene_or_the_one_under_the_line() {
    let cut = Cut {
        segs: vec![film(0.0, 10.0, 0), film(20.0, 30.0, 0)],
        ..Default::default()
    };

    assert_eq!(
        cam::held_or_line_scene(&cut, Some(5.0), None),
        Some(0),
        "the line's own scene"
    );
    assert_eq!(
        cam::held_or_line_scene(&cut, Some(15.0), None),
        None,
        "a line over a hole names nothing"
    );
    assert_eq!(
        cam::held_or_line_scene(&cut, None, None),
        None,
        "no line, no scene"
    );

    let held = film(20.0, 30.0, 0);
    assert_eq!(
        cam::held_or_line_scene(&cut, Some(5.0), Some(&held)),
        Some(1),
        "the held clip, not wherever the line happens to sit"
    );
    // A card owns no footage, so it can never be the answer however the line sits.
    let cards = Cut {
        segs: vec![card(5.0)],
        ..Default::default()
    };
    assert_eq!(
        cam::held_or_line_scene(&cards, Some(5.0), None),
        None,
        "an insert has no picture to re-source"
    );
    // A hold that no longer matches any kept scene (renumbered away) names nothing rather than a neighbour.
    let gone = film(99.0, 99.5, 0);
    assert_eq!(
        cam::held_or_line_scene(&cut, Some(5.0), Some(&gone)),
        None,
        "a spent hold edits nothing"
    );
}

/// S1: the rows a 🔍 cycles through: a row counts when its tape rolled anywhere inside the scene (the figure's 0–37
/// scene, camera 2 from 20).
#[test]
fn f2_10_s1_the_scene_lens_cycles_over_the_rows_that_filmed_it() {
    let recordings = pair();
    let rows = vec![0usize, 1];
    let scene = film(0.0, 37.0, 0);
    let filming = cam::filming_rows(&scene, &recordings, &rows);
    assert_eq!(
        filming,
        vec![0, 1],
        "both tapes were running inside those seconds"
    );
    assert_eq!(
        cam::next_filming_row(0, &filming),
        Some(1),
        "from camera 1 the press goes to camera 2"
    );
    assert_eq!(
        cam::next_filming_row(1, &filming),
        Some(0),
        "and it wraps back, so every camera is reachable"
    );

    // One camera only: nowhere to switch to (the badge greys rather than hides).
    let alone = film(25.0, 30.0, 0);
    assert_eq!(
        cam::filming_rows(&alone, &[recordings[0].clone()], &[0]),
        vec![0]
    );
    assert_eq!(
        cam::next_filming_row(0, &[0]),
        None,
        "a lone camera has no next row"
    );

    let later = film(50.0, 60.0, 0);
    assert!(
        cam::filming_rows(&later, &recordings, &rows).is_empty(),
        "nothing filmed those seconds"
    );
}

#[test]
fn f2_10_s3_a_click_watches_the_row_and_the_preview_follows() {
    let mut watch = cam::Watch::default();
    assert_eq!(
        naivepost::effect_overlap::preview_camera(false, watch.row, 0),
        0,
        "with nothing watched the preview shows the cut"
    );

    cam::click_row(&mut watch, 1, &[], None);
    assert_eq!(
        watch.row,
        Some(1),
        "a click always watches, whatever else it says"
    );
    assert_eq!(
        naivepost::effect_overlap::preview_camera(false, watch.row, 0),
        1,
        "**5** the preview shows the watched row, not the cut"
    );

    assert!(
        watch.play_hands_back(),
        "▶ took the preview back to the cut"
    );
    assert_eq!(watch.row, None);
    assert_eq!(
        naivepost::effect_overlap::preview_camera(false, watch.row, 0),
        0,
        "and the cut is what the preview shows again"
    );
    assert!(
        !watch.play_hands_back(),
        "with nothing watched there was nothing to hand back"
    );

    // Watching the row the cut already shows is still a watch — it just has nothing to explain.
    cam::click_row(&mut watch, 0, &[film(6.0, 12.0, 0)], Some(8.0));
    assert_eq!(
        naivepost::effect_overlap::preview_camera(false, watch.row, 2),
        0
    );
}

/// S3, **7**: said when the line's kept scene comes from another row, rows counted as the page numbers them.
#[test]
fn f2_10_s3_the_status_says_what_the_cut_shows_there() {
    let segs = [film(6.0, 12.0, 0)];
    let mut watch = cam::Watch::default();

    assert_eq!(
        cam::click_row(&mut watch, 1, &segs, Some(8.0)),
        Some(
            "watching camera 2 \u{2014} the cut shows camera 1 here; \u{25b6} plays the cut"
                .to_string()
        )
    );
}

/// S3: no surprise, no sentence (the row already shown, or no kept scene under the line); the watch is set anyway.
#[test]
fn f2_10_s3_the_same_camera_is_said_without_a_word() {
    let segs = [film(6.0, 12.0, 1)];

    let mut same = cam::Watch::default();
    assert_eq!(
        cam::click_row(&mut same, 1, &segs, Some(8.0)),
        None,
        "the row already shown needs no word"
    );
    assert_eq!(same.row, Some(1), "and it is still the row being watched");

    let mut gap = cam::Watch::default();
    assert_eq!(cam::click_row(&mut gap, 0, &segs, Some(30.0)), None);
    assert_eq!(gap.row, Some(0));

    // No line yet (F2.4 owns where the line comes from).
    let mut idle = cam::Watch::default();
    assert_eq!(cam::click_row(&mut idle, 1, &segs, None), None);
    assert_eq!(idle.row, Some(1));
}

#[test]
fn f2_10_s3_the_word_is_said_once() {
    let segs = [film(6.0, 12.0, 0)];
    let mut watch = cam::Watch::default();

    assert!(
        cam::click_row(&mut watch, 1, &segs, Some(8.0)).is_some(),
        "said the first time"
    );
    assert!(watch.said, "and marked as said");
    assert_eq!(
        cam::watch_status(&mut watch, &segs, Some(9.0)),
        None,
        "the line moved; the word was already spent"
    );
    assert_eq!(
        cam::watch_status(&mut watch, &segs, Some(10.0)),
        None,
        "again"
    );

    assert!(
        cam::click_row(&mut watch, 1, &segs, Some(8.0)).is_some(),
        "a new click says it again"
    );
    // ▶ disarms it too: with nothing watched there is no sentence to keep repeating.
    watch.play_hands_back();
    assert_eq!(cam::watch_status(&mut watch, &segs, Some(8.0)), None);
}

#[test]
fn f2_10_s3_a_card_at_the_line_never_says_the_cut_shows_another_camera() {
    let segs = [card(40.0)];
    let mut watch = cam::Watch::default();

    assert_eq!(
        cam::click_row(&mut watch, 1, &segs, Some(40.0)),
        None,
        "a card is not a kept scene shown from elsewhere"
    );
    assert_eq!(watch.row, Some(1), "the row is watched all the same");

    // Only where the line stands counts.
    let both = [film(6.0, 12.0, 0), card(40.0)];
    let mut watch = cam::Watch::default();
    assert_eq!(cam::click_row(&mut watch, 1, &both, Some(40.0)), None);
}

/// S1 through the seam: `ui::press_lens_scene`'s own recording and row lists give the same sentence and move only
/// the row, never the scene's seconds.
#[test]
fn f2_10_s1_the_seam_changes_only_the_row_a_picture_is_read_off() {
    let mut cut = Cut {
        segs: vec![film(0.0, 37.0, 0), film(20.0, 37.0, 1)],
        ..Default::default()
    };
    // Exactly what `press_lens_scene` builds before calling the rule.
    let recordings = naivepost::timeline::kept_footage_recordings(&cut);
    let rows = rows_for(&recordings, &cut);
    assert_eq!(
        recordings.len(),
        2,
        "two kept footage segments are two recordings"
    );
    assert_eq!(
        rows,
        vec![0, 1],
        "the overlap from 20 is what puts the second camera on its own row"
    );

    // The scene under the line is index 0 (0 <= 25 < 37), the same pick `cut_cam::held_or_line_scene` makes.
    let said = cam::show_scene_from(&mut cut, 0, 1, &recordings, &rows)
        .expect("a kept scene has a picture to be shown from a row");
    // The sentence names what lies on the row, and the scene's own start.
    let named = cam::row_name(1, &recordings, &rows);
    assert_eq!(said, format!("the scene at 0:00 is shown from {named} now"));
    assert_eq!(
        named, "cam1",
        "row 1 of this cut carries the second camera's footage"
    );
    assert_eq!(cut.segs[0].cam, 1, "the scene is shown from row 1 now");
    assert_eq!(
        (cut.segs[0].s, cut.segs[0].e),
        (0.0, 37.0),
        "only the row moved; the scene keeps its seconds"
    );
}

/// S3: over a card `show_scene_from` answers `None` and leaves the cut unchanged; with nothing watched, ▶ has
/// nothing to hand back.
#[test]
fn f2_10_s3_a_card_at_the_line_leaves_the_lens_refused() {
    let mut cut = Cut {
        segs: vec![film(0.0, 10.0, 0), card(12.0)],
        ..Default::default()
    };
    let before = serde_json::to_string(&cut).expect("the fixture serialises");
    let recordings = naivepost::timeline::kept_footage_recordings(&cut);
    let rows = rows_for(&recordings, &cut);

    // Index 1 is the card (`ins` non-empty).
    assert_eq!(
        cam::show_scene_from(&mut cut, 1, 1, &recordings, &rows),
        None,
        "a card owns no picture to be shown from a row, so the seam gets None and prints nothing"
    );
    assert_eq!(
        serde_json::to_string(&cut).expect("the cut still serialises"),
        before,
        "a refused lens press changes no byte of the cut"
    );

    let mut watch = cam::Watch::default();
    assert!(
        !watch.play_hands_back(),
        "with nothing watched there is nothing to hand back"
    );
}

/// The scene the line stands in decides the preview's camera, not a scene picked up earlier.
#[test]
fn f2_10_the_preview_shows_the_camera_of_the_scene_under_the_line() {
    let cut = Cut {
        segs: vec![film(102.81, 137.54, 0), film(137.54, 160.88, 1)],
        ..Default::default()
    };
    let held = cut.segs[0].clone();
    assert_eq!(
        cam::picture_row(&cut, 140.8, Some(&held), false),
        1,
        "the line's scene, not the held one"
    );
    assert_eq!(cam::picture_row(&cut, 120.0, Some(&held), false), 0);
    assert_eq!(cam::picture_row(&cut, 140.8, None, false), 1);
    // An effect form is about the held scene: its camera is shown while the form is open (§9).
    assert_eq!(cam::picture_row(&cut, 140.8, Some(&held), true), 0);
    // The line outside every kept scene: the held scene's camera, else the first row.
    let later = cut.segs[1].clone();
    assert_eq!(cam::picture_row(&cut, 50.0, Some(&later), false), 1);
    assert_eq!(cam::picture_row(&cut, 50.0, None, false), 0);
}
