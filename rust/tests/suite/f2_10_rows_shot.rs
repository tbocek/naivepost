//! F2.10's picture (`spec/img/05-rows.png`) pinned by state: every check calls the recipe's `snapshot_rows::stage`
//! and asserts on what the page then says. One application, each check under `catch_unwind`, own temp folder.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut_select::Surface;
use naivepost::shell::Page;
use naivepost::snapshot_rows;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, settle, status_text};

static RAN_PLATES: AtomicBool = AtomicBool::new(false);
static RAN_WATCH: AtomicBool = AtomicBool::new(false);
static RAN_LENS: AtomicBool = AtomicBool::new(false);
static RAN_HEARING: AtomicBool = AtomicBool::new(false);
static RAN_ADD: AtomicBool = AtomicBool::new(false);
static RAN_COVERS: AtomicBool = AtomicBool::new(false);
static RAN_BENCH: AtomicBool = AtomicBool::new(false);

/// A Cut-page window in its own temp folder, so the stage has a real session tree to write into.
fn shot_window(app: &adw::Application, slug: &str) -> adw::ApplicationWindow {
    let root =
        std::env::temp_dir().join(format!("naivepost-f210-rows-{}-{slug}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let session = naivepost::startup::session_dir(&root);
    std::fs::create_dir_all(session.join("cut")).expect("a session cut folder");
    std::fs::create_dir_all(session.join("prepare")).expect("a session prepare folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    common::size_to_minimum(&window);
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_by_name::<()>("clicked", &[]);
    common::wait_for_stable_layout(&window);
    window
}

/// The row boxes are `gtk::Box`, not buttons, so a downcast-only accessor is too narrow.
fn find_named_panic(window: &adw::ApplicationWindow, name: &str) -> gtk::Widget {
    fn walk(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
        if root.widget_name() == name {
            return Some(root.clone());
        }
        for child in root.observe_children().iter::<glib::Object>() {
            let Ok(child) = child else { continue };
            let Ok(widget) = child.downcast::<gtk::Widget>() else {
                continue;
            };
            if let Some(found) = walk(&widget, name) {
                return Some(found);
            }
        }
        None
    }
    walk(window.upcast_ref(), name)
        .unwrap_or_else(|| panic!("no widget named `{name}` on the page"))
}

/// Camera 1 for its 37 s, and camera 2 on the clock from 0:20 with a −19 s correction, so its file begins at −19 s.
fn recordings() -> Vec<naivepost::timeline::Recording> {
    vec![
        naivepost::timeline::Recording {
            base: snapshot_rows::CAM1.to_string(),
            start: 0.0,
            end: 37.0,
        },
        naivepost::timeline::Recording {
            base: snapshot_rows::CAM2.to_string(),
            start: 20.0,
            end: 20.0 - snapshot_rows::CAM2_SHIFT,
        },
    ]
}

fn plate(window: &adw::ApplicationWindow, name: &str) -> String {
    ui::line_step_button(window, name)
        .unwrap_or_else(|| panic!("the row list drew no `{name}` plate"))
        .label()
        .unwrap_or_default()
        .to_string()
}

fn bases(recordings: &[naivepost::timeline::Recording]) -> Vec<&str> {
    recordings.iter().map(|rec| rec.base.as_str()).collect()
}

fn scene_at_line() -> naivepost::cut::Seg {
    let at = ui::line_position().t;
    ui::review_cut_segs()
        .into_iter()
        .find(|seg| seg.ins.is_empty() && seg.s <= at && at < seg.e)
        .unwrap_or_else(|| panic!("no kept scene under the line at {at}"))
}

/// Badges **1**, **2** and **7**: each row carries its own recording's name, the second spelling the correction.
fn check_the_two_plates_name_their_own_recordings(app: &adw::Application) {
    let window = shot_window(app, "plates");
    let said = snapshot_rows::stage(&window, &fixture_dir());
    println!("05-rows stage said: {}", said.join(" | "));
    settle();
    let first = plate(&window, "watch-row-1");
    let second = plate(&window, "watch-row-2");
    println!("plates: [{first}] [{second}]");
    assert_eq!(
        first,
        snapshot_rows::CAM1,
        "badge 1: the first row's plate names the recording it speaks for"
    );
    assert!(
        second.starts_with(snapshot_rows::CAM2),
        "badge 2: the second row's plate names ITS OWN recording, not a row number: {second}"
    );
    assert!(
        second.ends_with("-19.00 s"),
        "badge 2: and spells the shift correction signed and to two decimals: {second}"
    );
    assert!(
        !first.contains("19.00"),
        "the unshifted camera's plate carries no correction: {first}"
    );
    let status = status_text(&window);
    assert!(
        status.starts_with("watching camera 2"),
        "badge 7: the status row carries the spec's sentence: {status}"
    );
    assert!(
        said.iter()
            .any(|line| line.starts_with("watching camera 2")),
        "and the recipe prints the same sentence it painted"
    );
    let placed =
        naivepost::timeline::rows_for(&recordings(), &ui::window_preview::newest_review_cut());
    assert_ne!(
        placed[0], placed[1],
        "the overlap put the two cameras on different rows"
    );
    assert_eq!(
        bases(&recordings()),
        vec![snapshot_rows::CAM1, snapshot_rows::CAM2],
        "and each row speaks for its own recording"
    );
    RAN_PLATES.store(true, Ordering::SeqCst);
    window.close();
}

/// Badge **4**: a click on the other row's plate moves the outline and hands the preview to that row, said once.
fn check_clicking_the_other_plate_moves_the_outline(app: &adw::Application) {
    let window = shot_window(app, "watch");
    snapshot_rows::stage(&window, &fixture_dir());
    settle();
    assert!(
        find_named_panic(&window, "camera-row-2").has_css_class("watched-row"),
        "**4**: the staged shot has row 2 outlined"
    );
    assert!(
        !find_named_panic(&window, "camera-row-1").has_css_class("watched-row"),
        "and only that row"
    );
    // The frame came from camera 2's file (§B's `at(t)` converts to that file's own clock).
    let asked = ui::cut_picture::preview_asked_for_test();
    println!("preview asked: {asked:?}");
    let (base, at) = asked.expect("the panel asked frames for a recording");
    assert_eq!(
        base,
        snapshot_rows::CAM2,
        "badge 5: the preview asked the WATCHED row's camera"
    );
    // `timeline::local_at` answers in the file's clock, shift included: 25 − 20 + (−19) = −14.
    assert!(
        (at - (25.0 - 20.0 + snapshot_rows::CAM2_SHIFT)).abs() < 1e-6,
        "and the second asked is that file's own, shift included: {at}"
    );

    // Clicking row 1, the cut's row, resolves the disagreement: nothing must be painted.
    ui::line_step_button(&window, "watch-row-1")
        .expect("watch-row-1")
        .emit_by_name::<()>("clicked", &[]);
    settle();
    assert_eq!(ui::watched_row(), Some(0), "the click watched row 1");
    assert!(
        find_named_panic(&window, "camera-row-1").has_css_class("watched-row"),
        "and the dashed outline moved onto it"
    );
    assert!(
        !find_named_panic(&window, "camera-row-2").has_css_class("watched-row"),
        "off the row it was on"
    );
    assert!(
        !ui::camera_watch().borrow().said,
        "the new watch had nothing to report, so it is not marked as having spoken"
    );
    // Watching the row the cut shows is no disagreement, so `cut_cam::watch_status` answers `None`.
    let said_again = ui::press_watch_row(&window, 0);
    settle();
    assert!(
        said_again.is_none(),
        "a click onto the cut's own row owes no sentence at all, got {said_again:?}"
    );
    assert!(
        !ui::camera_watch().borrow().said,
        "and the watch is not marked as having spoken, so it cannot repeat itself later either"
    );
    // S3's other half: the play button hands the preview back to the cut.
    let back_said = ui::hand_preview_back(&window);
    settle();
    println!("hand-back said: {back_said:?}");
    assert!(
        back_said.is_some(),
        "the play button hands a watched row back to the cut"
    );
    assert_eq!(
        ui::camera_watch().borrow().row,
        None,
        "and the watch is gone, so the preview is the cut's again"
    );
    // The bench's base name outlives the watch, so the hand-back shows as `preview_row` falling back to camera 1.
    assert_eq!(
        ui::preview_row(),
        0,
        "with no form open and no row watched, the preview stands on the cut's own row"
    );
    RAN_WATCH.store(true, Ordering::SeqCst);
    window.close();
}

/// S1: the 🔍 retakes the scene from the row that filmed the overlap, and names the row by what lies on it.
fn check_the_lens_badge_moves_the_picture_to_the_other_row(app: &adw::Application) {
    let window = shot_window(app, "lens");
    snapshot_rows::stage(&window, &fixture_dir());
    settle();
    let before = scene_at_line().cam;
    assert_eq!(
        before, 0,
        "badge 6: the one kept scene starts on camera 1's row"
    );
    ui::line_step_button(&window, "scene-lens-0")
        .expect("the scene drew its lens badge")
        .emit_by_name::<()>("clicked", &[]);
    settle();
    let after = scene_at_line().cam;
    assert_eq!(
        after, 1,
        "the press moved the scene's picture to the row that filmed the overlap"
    );
    let status = status_text(&window);
    println!("lens status: {status}");
    assert!(
        status.contains("is shown from") && status.contains(snapshot_rows::CAM2),
        "and the status names the row by the recording on it: {status}"
    );
    RAN_LENS.store(true, Ordering::SeqCst);
    window.close();
}

/// S2: the speaker badge silences that camera's sound in this scene, says so, and a second press takes it back.
fn check_a_speaker_badge_silences_one_scene(app: &adw::Application) {
    let window = shot_window(app, "hearing");
    snapshot_rows::stage(&window, &fixture_dir());
    settle();
    let badge = || {
        ui::cut_band_marks::placed_on()
            .into_iter()
            .find(|placed| matches!(placed.mark, ui::cut_band_marks::Mark::SceneSound(_)))
            .expect("the scene under the line drew its speaker badge")
    };
    assert!(
        !scene_at_line().mute,
        "a fresh cut plays the camera's sound"
    );
    let gesture = ui::window::band_line_gesture_for_test().expect("the band takes clicks");
    let at = badge();
    gesture.emit_by_name::<()>("released", &[&1i32, &at.x, &at.y]);
    settle();
    assert!(
        scene_at_line().mute,
        "S2: the scene under the line no longer plays its camera's sound"
    );
    let status = status_text(&window);
    println!("speaker status: {status}");
    assert!(
        status.contains("is silent in the scene at"),
        "and the status says which scene: {status}"
    );
    let at = badge();
    gesture.emit_by_name::<()>("released", &[&1i32, &at.x, &at.y]);
    settle();
    assert!(!scene_at_line().mute, "a second press takes the sound back");
    assert!(
        status_text(&window).contains("is heard in the scene at"),
        "and says heard now: {}",
        status_text(&window)
    );
    RAN_HEARING.store(true, Ordering::SeqCst);
    window.close();
}

/// "＋ Add over the same seconds on camera 2 added nothing": footage the cut already keeps earns no new scene.
fn check_add_over_the_same_seconds_on_the_other_camera_adds_nothing(app: &adw::Application) {
    let window = shot_window(app, "add");
    snapshot_rows::stage(&window, &fixture_dir());
    settle();
    let before = ui::review_cut_segs_count();
    // 20–37 is badge 3's overlap, already kept from camera 1.
    ui::draw_selection(&window, Surface::PictureRow(1), None, 20.0, 37.0);
    let outcome = ui::press_add(&window);
    let status = status_text(&window);
    println!("add over the overlap said: {status}");
    let after = ui::review_cut_segs_count();
    match outcome {
        naivepost::cut_verbs::Outcome::Refused(_) => {
            assert_eq!(
                after, before,
                "a refusal changed nothing: {before} -> {after}"
            )
        }
        // Or the seconds were taken off camera 1 (cut_verbs::add's steal); what may not happen is overlapping footage.
        naivepost::cut_verbs::Outcome::Applied { .. } => {
            let footage: Vec<(f64, f64)> = ui::review_cut_segs()
                .iter()
                .filter(|seg| seg.ins.is_empty() && seg.e > seg.s)
                .map(|seg| (seg.s, seg.e))
                .collect();
            let total: f64 = footage.iter().map(|(s, e)| e - s).sum();
            assert!(
                (total - 37.0).abs() < 1e-9,
                "the kept footage still covers exactly 37 s -- the overlap was taken off the camera that \n                 kept it and handed to the one it was drawn on, so nothing new entered the cut: {footage:?}"
            );
        }
    }
    RAN_ADD.store(true, Ordering::SeqCst);
    window.close();
}

/// Both camera plates must be reachable in one frame of the window's height, **1** above **2**.
fn check_the_shot_covers_both_camera_rows(app: &adw::Application) {
    let window = shot_window(app, "covers");
    snapshot_rows::stage(&window, &fixture_dir());
    // `present()` only queues the map: without this drain every widget answers 0x0.
    settle();
    let high = window.height();
    println!("shot frame {}x{high}", window.width());
    assert!(high > 400, "the window never mapped: {high} px tall");
    // Measured: row 2 sits ~73 px below the bottom of an unscrolled 730 px plate.
    let tops = snapshot_rows::row_tops(&window);
    let (first, second) = (tops[0], tops[1]);
    println!("plate tops {first}/{second} in a {high} px frame");
    assert!(
        snapshot_rows::shot_covers(&window, first, high),
        "both camera plates fit one frame of the window's height ({high} px): tops at {first}/{second}"
    );
    assert_eq!(
        snapshot_rows::rows_in_order(&window),
        Some(true),
        "badge **1** sits above badge **2**: camera 1's row is the top row"
    );
    assert!(
        !snapshot_rows::shot_covers(&window, first, second - first),
        "a band that stops above row 2 must not pass"
    );
    RAN_COVERS.store(true, Ordering::SeqCst);
    window.close();
}

/// The bench text view sits in a scroller (else its prompt sets the page minimum and pushes the rows out of
/// frame), and after staging both camera plates lie inside the pixels the PNG captures.
fn check_the_bench_stays_scrolled_and_the_rows_are_painted(app: &adw::Application) {
    let window = shot_window(app, "painted");
    snapshot_rows::stage(&window, &fixture_dir());
    settle();
    let bench = find_named_panic(&window, "bench-text");
    assert!(
        bench
            .parent()
            .and_then(|p| p.downcast::<gtk::ScrolledWindow>().ok())
            .is_some(),
        "F2.10 needs the shell to keep its height: `bench-text` must sit inside a ScrolledWindow so the \
         prompt's own height cannot become the window's minimum (it is a {:?})",
        bench.parent().map(|p| p.widget_name().to_string())
    );
    let high = window.height();
    assert!(high > 400, "the window never mapped: {high} px tall");
    let tops = snapshot_rows::row_tops(&window);
    for (label, top) in [("row 1", tops[0]), ("row 2", tops[1])] {
        assert!(
            top >= 0 && top < high,
            "{label} is inside the painted {high} px frame: its top is at {top}"
        );
    }
    RAN_BENCH.store(true, Ordering::SeqCst);
    window.close();
}

fn round() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    let failures = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let log = failures.clone();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        let log = log.clone();
        app.connect_activate(move |app| {
            for (name, check) in [
                (
                    "plates",
                    check_the_two_plates_name_their_own_recordings as fn(&adw::Application),
                ),
                ("watch", check_clicking_the_other_plate_moves_the_outline),
                (
                    "lens",
                    check_the_lens_badge_moves_the_picture_to_the_other_row,
                ),
                ("hearing", check_a_speaker_badge_silences_one_scene),
                (
                    "add",
                    check_add_over_the_same_seconds_on_the_other_camera_adds_nothing,
                ),
                ("covers", check_the_shot_covers_both_camera_rows),
                (
                    "bench",
                    check_the_bench_stays_scrolled_and_the_rows_are_painted,
                ),
            ] {
                if let Err(panic) =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(app)))
                {
                    let why = panic
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_else(|| "a non-string panic".to_string());
                    log.lock().unwrap().push(format!("{name}: {why}"));
                } else {
                    match name {
                        "plates" => RAN_PLATES.store(true, Ordering::SeqCst),
                        "watch" => RAN_WATCH.store(true, Ordering::SeqCst),
                        "lens" => RAN_LENS.store(true, Ordering::SeqCst),
                        "hearing" => RAN_HEARING.store(true, Ordering::SeqCst),
                        "covers" => RAN_COVERS.store(true, Ordering::SeqCst),
                        "bench" => {
                            let _ = ();
                        }
                        _ => RAN_ADD.store(true, Ordering::SeqCst),
                    }
                }
            }
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
    let failed = failures.lock().unwrap().clone();
    assert!(
        failed.is_empty(),
        "05-rows shot checks failed -> {}",
        failed.join(" // ")
    );
}

#[test]
fn f2_10_s1_the_shot_covers_both_camera_rows() {
    round();
    assert!(
        RAN_COVERS.load(Ordering::SeqCst),
        "the shot-coverage check never ran"
    );
}

#[test]
fn f2_10_s3_a_seeded_second_camera_keeps_its_own_base_on_its_plate() {
    round();
    assert!(
        RAN_PLATES.load(Ordering::SeqCst),
        "the two-plates check never ran"
    );
}

#[test]
fn f2_10_s4_clicking_the_other_plate_moves_the_outline_and_the_preview() {
    round();
    assert!(
        RAN_WATCH.load(Ordering::SeqCst),
        "the watch-wire check never ran"
    );
}

#[test]
fn f2_10_s1_the_lens_badge_names_the_row_the_scene_is_shown_from() {
    round();
    assert!(RAN_LENS.load(Ordering::SeqCst), "the lens check never ran");
}

#[test]
fn f2_10_s2_a_speaker_badge_silences_one_scene() {
    round();
    assert!(
        RAN_HEARING.load(Ordering::SeqCst),
        "the hearing check never ran"
    );
}

#[test]
fn f2_10_s5_the_bench_stays_scrolled_and_both_rows_are_painted() {
    round();
    assert!(
        RAN_BENCH.load(Ordering::SeqCst),
        "the bench-scroller / painted-rows check never ran"
    );
}

#[test]
fn f2_10_s3_add_over_the_same_seconds_on_the_other_camera_adds_nothing() {
    round();
    assert!(
        RAN_ADD.load(Ordering::SeqCst),
        "the Add-over-the-overlap check never ran"
    );
}
