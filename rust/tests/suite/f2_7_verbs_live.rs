//! F2.7 through real widgets, what only the page can get wrong: cut.json changing, the live snap list gathered from
//! this window, a multi-row Add's sentence, the split's right half in the hand, the ⌦ order.
//! One application, one `#[test]`: these checks mutate process-shared state.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{self, Cut, Fx, Seg};
use naivepost::cut_select::{Scope, Surface, ANY_ROW};
use naivepost::shell::Page;
use naivepost::ui;
use naivepost::ui::cut_verb_press;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, settle, status_text};

static RAN_PERSIST: AtomicBool = AtomicBool::new(false);
static RAN_SNAP_LIST: AtomicBool = AtomicBool::new(false);
static RAN_MULTI_ROW: AtomicBool = AtomicBool::new(false);
static RAN_SPLIT_HAND: AtomicBool = AtomicBool::new(false);
static RAN_DELETE_ORDER: AtomicBool = AtomicBool::new(false);
static RAN_DELETE_OVER: AtomicBool = AtomicBool::new(false);

/// A project folder of our own; the verb doors save through `current_dir()`, so the cwd is pinned here.
fn stage(tag: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("naivepost-f27-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let session = naivepost::startup::session_dir(&root);
    std::fs::create_dir_all(session.join("cut")).expect("a session cut folder");
    std::fs::create_dir_all(session.join("prepare")).expect("a session prepare folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
    root
}

fn saved_cut() -> Cut {
    let tree = naivepost::layout::Tree::new(naivepost::startup::session_dir(
        &std::env::current_dir().expect("a cwd"),
    ))
    .expect("the staged folder is a project");
    cut::load(&tree).expect("cut.json parses")
}

fn cut_bytes() -> Vec<u8> {
    std::fs::read(
        naivepost::layout::Tree::new(naivepost::startup::session_dir(
            &std::env::current_dir().expect("a cwd"),
        ))
        .expect("a project")
        .cut_json(),
    )
    .unwrap_or_default()
}

fn footage(s: f64, e: f64, cam: i32) -> Seg {
    Seg {
        s,
        e,
        cam,
        ..Default::default()
    }
}

fn cut_window(app: &adw::Application, tag: &str, seeded: &Cut) -> adw::ApplicationWindow {
    stage(tag);
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_by_name::<()>("clicked", &[]);
    ui::seed_review_cut(seeded);
    settle();
    window
}

fn button(window: &adw::ApplicationWindow, name: &str) -> gtk::Button {
    ui::line_step_button(window, name).unwrap_or_else(|| panic!("the Cut page carries {name}"))
}

/// The verb doors read `preview_playhead`, not the line, so both are set as a real click leaves them.
fn put_line(window: &adw::ApplicationWindow, at: f64) {
    ui::set_line_position(window, naivepost::cut_line::LinePos { t: at });
    ui::set_playhead(window, at);
}

/// S1/S2/S3: a refusal writes nothing at all.
fn f2_7_s1_a_verb_press_writes_cut_json(_app: &adw::Application) {
    let seeded = Cut {
        segs: vec![footage(0.0, 30.0, 0), footage(40.0, 70.0, 0)],
        ..Default::default()
    };
    let window = cut_window(_app, "persist", &seeded);

    // Start from a file already written, so "changed" compares against a real file.
    ui::window_insert::save_insert_cut(&seeded);
    let before = cut_bytes();
    assert!(
        !before.is_empty(),
        "the staged project has a cut.json to compare against"
    );

    ui::draw_selection(&window, Surface::Ruler, None, 10.0, 25.0);
    settle();
    button(&window, "add-button").emit_by_name::<()>("clicked", &[]);
    settle();
    let after_add = saved_cut();
    assert!(
        after_add.segs.len() > before_segs(&before),
        "＋ Add wrote its scenes to cut.json: {} segs on disk vs {}",
        after_add.segs.len(),
        before_segs(&before)
    );
    assert_ne!(
        cut_bytes(),
        before,
        "the file's bytes moved, not just the in-memory cut"
    );

    put_line(&window, 45.0);
    let before_split = cut_bytes();
    button(&window, "split-button").emit_by_name::<()>("clicked", &[]);
    settle();
    assert_ne!(
        cut_bytes(),
        before_split,
        "| Split's borders reached cut.json"
    );

    // － Remove of a band wide enough that a whole scene (0..30) goes.
    let was = saved_cut().segs.len();
    ui::draw_selection(&window, Surface::Ruler, None, 0.0, 29.0);
    settle();
    button(&window, "remove-button").emit_by_name::<()>("clicked", &[]);
    settle();
    let after_remove = saved_cut().segs.len();
    assert!(
        after_remove < was,
        "－ Remove dropped footage from cut.json too: {after_remove} vs {was}"
    );

    // A REFUSED press writes NOTHING: no new bytes, no new line, no history step spent.
    let untouched = cut_bytes();
    ui::clear_selection(&window);
    settle();
    // No band and a sound-free ground: Add refuses ("drag a region on a track first").
    button(&window, "add-button").emit_by_name::<()>("clicked", &[]);
    settle();
    assert_eq!(
        cut_bytes(),
        untouched,
        "a refused verb wrote no file at all"
    );
    assert!(
        status_text(&window).contains("drag a region on a track first"),
        "and said why: {}",
        status_text(&window)
    );
    window.close();
}

fn before_segs(bytes: &[u8]) -> usize {
    let text = String::from_utf8_lossy(bytes);
    serde_json::from_str::<Cut>(&text)
        .map(|cut| cut.segs.len())
        .unwrap_or(usize::MAX)
}

/// ＋ Add moves a drawn end onto a border a few pixels off (`cut_select::SNAP_PX` at the band's zoom); an end drawn
/// farther off stays, and the red line is no border (11-cloud 83:39: a band 3 s before the line was moved onto it).
fn f2_7_s1_the_live_snap_list_carries_borders_the_line_and_wave_edges(_app: &adw::Application) {
    let seeded = Cut {
        segs: vec![footage(0.0, 30.0, 0), footage(40.0, 70.0, 0)],
        ..Default::default()
    };
    let window = cut_window(_app, "snap", &seeded);
    let pps = naivepost::ui::cut_select_press::Geometry::of().pps;
    let near = 3.0 / pps;
    put_line(&window, 33.0);
    let band = ui::draw_selection(&window, Surface::Ruler, None, 30.0 - near, 40.0 + near);
    settle();
    let points = cut_verb_press::add_snap_points(band.as_ref());
    println!("SNAPPOINTS {points:?} at {pps} px/s");
    assert!(
        points.contains(&30.0) && points.contains(&40.0),
        "the cut's own borders a few pixels off are candidates"
    );
    assert!(!points.contains(&33.0), "the red line is not");

    // Drawn 3 px before the border at 30 s, the added scene starts AT 30.
    ui::clear_selection(&window);
    ui::draw_selection(&window, Surface::PictureRow(0), None, 30.0 - near, 44.0);
    settle();
    let outcome = cut_verb_press::press_add(&window);
    let status = match outcome {
        naivepost::cut_verbs::Outcome::Applied { status, .. } => status,
        naivepost::cut_verbs::Outcome::Refused(reason) => panic!("expected an add, got {reason}"),
    };
    let kept = saved_cut();
    let snapped = kept
        .segs
        .iter()
        .find(|seg| (seg.s - 30.0).abs() < 1e-9)
        .expect("the near end snapped onto the border at 30 s");
    assert!(
        snapped.e > snapped.s,
        "and the snapped scene is a real span: {snapped:?}"
    );
    assert!(status.starts_with("added"), "said: {status}");

    // A band drawn 20 px before the red line and 15 px before the next clip: both ends stay where they were drawn.
    let apart = Cut {
        segs: vec![footage(0.0, 20.0, 0), footage(80.0, 90.0, 0)],
        ..Default::default()
    };
    let drawn_window = cut_window(_app, "snap-line", &apart);
    let pps = naivepost::ui::cut_select_press::Geometry::of().pps;
    let (from, to) = (50.0 - 20.0 / pps, 80.0 - 15.0 / pps);
    put_line(&drawn_window, 50.0);
    ui::draw_selection(&drawn_window, Surface::PictureRow(0), None, from, to);
    settle();
    cut_verb_press::press_add(&drawn_window);
    let landed = saved_cut();
    assert!(
        landed
            .segs
            .iter()
            .any(|seg| (seg.s - from).abs() < 1e-6 && (seg.e - to).abs() < 1e-6),
        "kept as drawn ({from:.2}-{to:.2}), not from the line to the next clip: {:?}",
        landed.segs
    );
    drawn_window.close();

    // Beyond reach: a band whose ends sit 6 s from any border keeps both of them where they were drawn.
    let far = Cut {
        segs: vec![footage(0.0, 20.0, 0), footage(40.0, 70.0, 0)],
        ..Default::default()
    };
    let wide = cut_window(_app, "snap-far", &far);
    put_line(&wide, 100.0);
    ui::draw_selection(&wide, Surface::PictureRow(0), None, 26.0, 34.0);
    settle();
    cut_verb_press::press_add(&wide);
    let landed = saved_cut();
    let drawn = landed
        .segs
        .iter()
        .find(|seg| (seg.s - 26.0).abs() < 1e-9)
        .unwrap_or_else(|| panic!("neither end may move 6 s: {:?}", landed.segs));
    assert!(
        (drawn.e - 34.0).abs() < 1e-9,
        "the far end stayed where it was drawn: {drawn:?}"
    );
    wide.close();
    window.close();
}

/// S1's other two sentences, unreachable on a one-row cut.
fn f2_7_s1_a_multi_row_add_names_the_camera_and_admits_the_steal(_app: &adw::Application) {
    let two = Cut {
        segs: vec![footage(0.0, 70.0, 0), footage(20.0, 50.0, 1)],
        ..Default::default()
    };
    let window = cut_window(_app, "multi", &two);

    // A ruler band covers every row, so more than one is touched and nothing stolen: the camera is named.
    ui::draw_selection(&window, Surface::Ruler, None, 5.0, 15.0);
    settle();
    button(&window, "add-button").emit_by_name::<()>("clicked", &[]);
    settle();
    let said = status_text(&window);
    println!("MULTI ruler: {said}");
    assert!(
        said.starts_with("added on ") && !said.contains("taken off"),
        "a multi-row add names the camera and admits nothing: {said}"
    );

    // A band on row 0 alone inside cam 1's footage takes those seconds off cam 1, and the status says so.
    let window2 = cut_window(_app, "steal", &two);
    ui::draw_selection(&window2, Surface::PictureRow(0), None, 25.0, 40.0);
    settle();
    button(&window2, "add-button").emit_by_name::<()>("clicked", &[]);
    settle();
    let stolen = status_text(&window2);
    println!("MULTI steal: {stolen}");
    assert!(
        stolen.contains("taken off the other camera"),
        "the theft is admitted: {stolen}"
    );
    assert!(
        stolen.starts_with("added on "),
        "and the camera is named: {stolen}"
    );
    window.close();
    window2.close();
}

/// S2: ⧉ Copy then takes exactly that half.
fn f2_7_s2_a_split_at_the_line_hands_over_the_right_half(_app: &adw::Application) {
    let seeded = Cut {
        segs: vec![footage(0.0, 60.0, 0)],
        ..Default::default()
    };
    let window = cut_window(_app, "hand", &seeded);
    assert!(
        ui::selection().is_none(),
        "no band: Split works at the line"
    );
    put_line(&window, 20.0);
    // Any hand left by an earlier check is not this check's answer.
    cut_verb_press::take_into_hand(None);

    button(&window, "split-button").emit_by_name::<()>("clicked", &[]);
    settle();
    let hand = cut_verb_press::verb_hand().expect("the split's right half went into the hand");
    println!("HAND {hand:?}");
    assert!(
        (hand.start - 20.0).abs() < 1e-9,
        "the hand starts at the line it was split at: {hand:?}"
    );
    assert!(
        (hand.end - 60.0).abs() < 1e-9,
        "and runs to the scene's old end: {hand:?}"
    );
    assert_eq!(
        hand.scope,
        Scope::Footage { row: 0 },
        "scoped to the row it was cut on"
    );

    // With no band up, ⧉ Copy answers the hand instead of refusing for want of a selection.
    let said = ui::press_copy(&window);
    println!("COPY FROM HAND: {said}");
    assert!(
        !said.contains("select a stretch"),
        "Copy took the split's half rather than refusing: {said}"
    );
    assert!(ui::copy_hand().is_some(), "and it is now in the copy hand");
    assert!(
        cut_verb_press::verb_hand().is_none(),
        "spent once: the same split cannot be pasted twice"
    );
    window.close();
}

/// S4: a held effect is asked first; with nothing in hand or on screen the key refuses with the spec's words.
fn f2_7_s4_the_delete_order_runs_from_the_page(_app: &adw::Application) {
    let seeded = Cut {
        segs: vec![footage(0.0, 30.0, 0)],
        ..Default::default()
    };
    let window = cut_window(_app, "delete", &seeded);

    put_line(&window, 99.0);
    let outcome = cut_verb_press::press_delete_key(&window);
    assert_eq!(
        outcome.status(),
        "nothing selected \u{2014} click a kept scene, or drag a region on a track",
        "the last branch of the flowchart is the page's answer too"
    );

    // A held effect outranks a live selection: the band stays up, the effect is what went.
    ui::set_held_effect(Some(Fx {
        kind: "zoom".to_string(),
        t: 10.0,
        dur: 6.0,
        ..Default::default()
    }));
    ui::draw_selection(&window, Surface::Ruler, None, 5.0, 20.0);
    settle();
    let outcome = cut_verb_press::press_delete_key(&window);
    assert!(
        outcome.status().contains("removed the effect"),
        "the effect comes first whatever else is in hand: {}",
        outcome.status()
    );
    ui::set_held_effect(None);
    window.close();
}

/// F2.8 S3: ⌦ on a piece of an insert laid over the footage takes the whole insert out, as right-click does.
fn f2_8_s3_delete_on_a_laid_over_insert_gives_the_footage_back(_app: &adw::Application) {
    let piece = |s: f64, e: f64| Seg {
        s,
        e,
        ins: "assets/sting.mp4".into(),
        ..Default::default()
    };
    let seeded = Cut {
        segs: vec![
            footage(0.0, 10.0, 0),
            piece(10.0, 12.0),
            piece(12.0, 15.0),
            footage(15.0, 30.0, 0),
        ],
        ..Default::default()
    };
    let window = cut_window(_app, "delete-over", &seeded);
    put_line(&window, 11.0);
    let outcome = cut_verb_press::press_delete_key(&window);
    let segs = ui::window_preview::newest_review_cut().segs;
    assert!(
        segs.iter().all(|seg| seg.ins.is_empty()),
        "the whole insert went, both pieces: {segs:?} ({})",
        outcome.status()
    );
    let kept: f64 = segs.iter().map(|seg| seg.e - seg.s).sum();
    assert!(
        (kept - 30.0).abs() < 1e-6,
        "and the footage under it came back, no hole: {segs:?}"
    );
    window.close();
}

fn round() {
    common::one_app_round(|app| {
        f2_7_s1_a_verb_press_writes_cut_json(app);
        RAN_PERSIST.store(true, Ordering::SeqCst);
        f2_7_s1_the_live_snap_list_carries_borders_the_line_and_wave_edges(app);
        RAN_SNAP_LIST.store(true, Ordering::SeqCst);
        f2_7_s1_a_multi_row_add_names_the_camera_and_admits_the_steal(app);
        RAN_MULTI_ROW.store(true, Ordering::SeqCst);
        f2_7_s2_a_split_at_the_line_hands_over_the_right_half(app);
        RAN_SPLIT_HAND.store(true, Ordering::SeqCst);
        f2_7_s4_the_delete_order_runs_from_the_page(app);
        RAN_DELETE_ORDER.store(true, Ordering::SeqCst);
        f2_8_s3_delete_on_a_laid_over_insert_gives_the_footage_back(app);
        RAN_DELETE_OVER.store(true, Ordering::SeqCst);
    });
}

#[test]
fn f2_7_s1_s2_and_s4_the_verb_doors_write_the_file_the_snap_list_and_the_hand() {
    round();
    assert!(
        RAN_PERSIST.load(Ordering::SeqCst),
        "the persistence check never ran"
    );
    assert!(
        RAN_SNAP_LIST.load(Ordering::SeqCst),
        "the snap-list check never ran"
    );
    assert!(
        RAN_MULTI_ROW.load(Ordering::SeqCst),
        "the multi-row check never ran"
    );
    assert!(
        RAN_SPLIT_HAND.load(Ordering::SeqCst),
        "the split-hand check never ran"
    );
    assert!(
        RAN_DELETE_ORDER.load(Ordering::SeqCst),
        "the delete-order check never ran"
    );
    assert!(
        RAN_DELETE_OVER.load(Ordering::SeqCst),
        "the laid-over delete check never ran"
    );
}

const _: usize = ANY_ROW;
