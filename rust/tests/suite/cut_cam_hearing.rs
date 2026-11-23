// F2.10 (Cameras and hearing) — spec/05-cut.md F2.10.
// One test per step: which row a scene's picture comes from (S1), whether this scene hears a lane — per scene
// from its badge, or for the whole cut from the gutter (S2), and what watching a row does to the preview (S3).
// Every rule is a plain function in naivepost::cut_cam / naivepost::cut_hear, so nothing here needs a widget or
// a display. The two recordings are laid out like spec/img/05-rows.png: one camera's file at 0–37 and a second
// overlapping it from 20, which is what puts them on two rows.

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

/// Kept footage taken from `row`.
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

/// The rows the figure's pair gets colouring-free: greedy colouring in start order puts the overlap lower.
fn two_rows(cut: &Cut) -> Vec<usize> {
    rows_for(&pair(), cut)
}

// --- S1: which row a scene's picture comes from -------------------------------------------------------------

/// F2.10 (Cameras and hearing) S1 — `🔍 lens badge: which row its picture comes from`: a scene drawn across the
/// rows lights exactly one badge, the row named by its `cam`.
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

/// F2.10 (Cameras and hearing) S1 — `the scene at m:ss is shown from <cam> now`: picking a row takes the scene's
/// picture there, and the page says which camera that was by name rather than by number.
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

    // And the badges follow what was written: one row lit, the row it left dark.
    let scene = &cut.segs[0];
    assert_eq!(cam::scene_row(scene), 1);
    assert!(cam::shown_from(cam::scene_row(scene), 1));
    assert!(!cam::shown_from(cam::scene_row(scene), 0));
}

/// F2.10 (Cameras and hearing) S1 — what a status calls a row: the recording lying on it, or its number counting
/// from one. A row can be empty (an emptied bottom row survives until its ✕), and "the cut shows  here" is not
/// a sentence, so the fallback names the row instead of saying nothing.
#[test]
fn f2_10_s1_a_row_with_no_recording_is_called_its_number() {
    let rows = two_rows(&Cut::default());
    assert_eq!(
        cam::row_name(0, &pair(), &rows),
        CAM_ONE,
        "the recording on the row speaks for it"
    );
    assert_eq!(cam::row_name(1, &pair(), &rows), CAM_TWO);

    // A third row nothing was laid on — the ✕ has not been pressed yet.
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

/// F2.10 (Cameras and hearing) S1 — an insert has no picture of its own to be shown from a row: asking it which
/// camera it uses has no answer, so nothing is written and nothing is claimed.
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

/// F2.10 (Cameras and hearing) S1 — **2** in the figure: "camera 2 (17-25-45) with its shift correction
/// −19.00 s in the name plate". The shift is spelled out because a camera moved by hand looks exactly like one
/// whose file says it started there, and ` from <m:ss>` is the only thing saying which part of a file a lane row
/// is showing.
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

    // No correction, no mention: an untouched camera's plate is its name and nothing else.
    assert_eq!(cam::name_plate(CAM_ONE, 0.0, 0.0), CAM_ONE);
    // A lane cut from a recording says which part of it the row shows.
    assert_eq!(cam::name_plate(CAM_TWO, 0.0, 60.0), "17-25-45 from 1:00");
    // Both at once, in the order the page writes them.
    assert_eq!(
        cam::name_plate(CAM_TWO, 2.5, 60.0),
        "17-25-45 from 1:00 +2.50 s"
    );
}

/// F2.10 (Cameras and hearing) — the `rows` pins an older project carries in `cut.json` (written by the
/// right-drag slide, removed 2026-11-19) are still read: one pin lets the colouring re-run around it, so an
/// overlap gets a row of its own; two pins are taken literal.
#[test]
fn f2_10_s1_a_pin_an_older_project_carries_is_still_read() {
    // (a) One recording pinned onto the other's row: the colouring re-runs and the overlap gets a row of its
    // own — which is what the same overlap gets when it comes from the file names instead.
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

    // (b) A pin read from the file is still taken LITERAL — the editor moved that recording knowing what was
    // under it — even when it overlaps what already sits there.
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

/// F2.10 (Cameras and hearing) S1/S2 — `the scene under the line, or the held one`: WHICH scene a badge
/// means. The held clip wins; with nothing held it is the kept scene the line stands in; and an unplaced
/// line with nothing in hand names no scene at all — which is what stops a badge from silently editing
/// scene 0 of a cut nobody aimed at.
#[test]
fn f2_10_s1_s2_a_badge_means_the_held_scene_or_the_one_under_the_line() {
    let cut = Cut {
        segs: vec![film(0.0, 10.0, 0), film(20.0, 30.0, 0)],
        ..Default::default()
    };

    // Nothing held: the line decides, and only a line INSIDE a kept footage scene decides anything.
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

    // Held wins over the line — the thing in hand is the thing the person is working on.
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

/// F2.10 (Cameras and hearing) S1 — the rows a scene's 🔍 can cycle through, and where a press lands.
/// A row counts as filming the scene when its tape was rolling at any point inside the scene's span: the
/// spec's own figure keeps ONE 0–37 scene while camera 2 runs 20–37, and "show those seconds from camera 2
/// instead" is the question being asked there — requiring full coverage would refuse that example.
#[test]
fn f2_10_s1_the_scene_lens_cycles_over_the_rows_that_filmed_it() {
    let recordings = pair();
    let rows = vec![0usize, 1];
    // The spec's scene: 0–37 on camera 1, with camera 2 rolling from 20.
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

    // One camera only: nowhere to switch to, which is what greys the badge rather than hiding it. The tape
    // has to overlap the scene for its row to count — `pair()`'s two tapes both stop at 37.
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

    // A tape that stopped before the scene began is not an option at all.
    let later = film(50.0, 60.0, 0);
    assert!(
        cam::filming_rows(&later, &recordings, &rows).is_empty(),
        "nothing filmed those seconds"
    );
}

// --- S2: what a scene hears -------------------------------------------------------------------------------

// --- S3: watching a row -----------------------------------------------------------------------------------

/// F2.10 (Cameras and hearing) S3 — `A click on a row watches it in the preview until ▶ takes the preview back
/// to the cut`: **5** is the watched row, not the cut's, and ▶ hands it back exactly once.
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

/// F2.10 (Cameras and hearing) S3 — **7** `watching camera 2 — the cut shows camera 1 here; ▶ plays the cut`:
/// said when the line stands in a kept scene whose picture comes from another row, counting rows the way the
/// page numbers them.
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

/// F2.10 (Cameras and hearing) S3 — nothing to explain when there is no surprise: clicking the row the line's
/// scene is already shown from, and clicking with the line over no kept scene at all, both stay silent. The
/// watch is set either way, because a click always means "show me this row".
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

    // The line over a gap: no kept scene, so nothing about this second contradicts the click.
    let mut gap = cam::Watch::default();
    assert_eq!(cam::click_row(&mut gap, 0, &segs, Some(30.0)), None);
    assert_eq!(gap.row, Some(0));

    // No line yet — the page has never been clicked on the timeline (F2.4 owns where the line comes from).
    let mut idle = cam::Watch::default();
    assert_eq!(cam::click_row(&mut idle, 1, &segs, None), None);
    assert_eq!(idle.row, Some(1));
}

/// F2.10 (Cameras and hearing) S3 — `status says ONCE`: the line moves and the page redraws, and a status the
/// same click re-answers on every frame drowns everything else the page has to say. A fresh click arms it again.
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

    // A second click on the same row is a fresh question, and gets a fresh answer.
    assert!(
        cam::click_row(&mut watch, 1, &segs, Some(8.0)).is_some(),
        "a new click says it again"
    );
    // ▶ disarms it too: with nothing watched there is no sentence to keep repeating.
    watch.play_hands_back();
    assert_eq!(cam::watch_status(&mut watch, &segs, Some(8.0)), None);
}

/// F2.10 (Cameras and hearing) S3 — a card at the line owns no kept scene and answers to no row, so watching a
/// row over one contradicts nothing and says nothing.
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

    // A kept scene further away still contradicts nothing at this second: only where the line stands counts.
    let both = [film(6.0, 12.0, 0), card(40.0)];
    let mut watch = cam::Watch::default();
    assert_eq!(cam::click_row(&mut watch, 1, &both, Some(40.0)), None);
}

// --- the seams: what `ui::press_*` computes before it touches a widget -----------------------------------
//
// The three tests below pin the INPUTS the F2.10 seams build, so that drawing → seam → rule can be traced
// without a display. They call the same functions `rust/src/ui/window.rs` calls, in the same order, on the
// same fixture as the rule tests above: if the seam and the test ever disagree about which scene or which
// recording list is handed over, one of them fails here rather than silently drawing the wrong badge.

/// F2.10 (Cameras and hearing) S1 — `"the scene at m:ss is shown from <cam> now"`, through the seam.
/// `ui::press_lens_scene` reads its recordings with `timeline::kept_footage_recordings` and its rows with
/// `timeline::rows_for` (NOT the hand-written `pair()` the rule tests use), because the page knows only
/// the cut. This pins that those two lists produce the same sentence and move ONLY the row: the scene's
/// own seconds are untouched, since picking a lens changes where the picture comes from, never when.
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
    // The sentence names the row by what lies ON it (`row_name`'s answer over THIS list), and its clock
    // is the scene's own start — not the overlap's second. Both come from the lists above, so this pins
    // which recording the seam hands over, not just that a string came back.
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

/// F2.10 (Cameras and hearing) S3 — the refusal `ui::press_lens_scene` propagates when the line lies on a
/// card: `show_scene_from` answers `None` and leaves the cut byte-identical, so a press over an insert
/// writes no camera onto a thing that owns none. Paired with the fresh-watch case behind
/// `ui::hand_preview_back`: with nothing watched, ▶ has nothing to hand back and says so by returning
/// false rather than claiming the preview was taken off a row.
#[test]
fn f2_10_s3_a_card_at_the_line_leaves_the_lens_refused() {
    let mut cut = Cut {
        segs: vec![film(0.0, 10.0, 0), card(12.0)],
        ..Default::default()
    };
    let before = serde_json::to_string(&cut).expect("the fixture serialises");
    let recordings = naivepost::timeline::kept_footage_recordings(&cut);
    let rows = rows_for(&recordings, &cut);

    // Index 1 is the card: `ins` non-empty, so `held_or_line_scene` would never name it and the rule
    // refuses outright if asked.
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

/// The preview's picture is of the second under the red line, so the scene the LINE stands in decides the
/// camera, not a scene picked up earlier. 10-interview (2026-11-12): the scene at 1:43 was held, the line stood
/// at 2:20 in the next scene, green on the lower camera, and the preview showed the upper one.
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
