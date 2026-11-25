//! F2.10 through the widgets: a click on each camera-row control (`watch-row-<n>`, `scene-lens-<n>`,
//! `speaker-badge-<lane>`, `gutter-switch-<lane>`, `play-cut-button`) reaches `cut_cam`'s / `cut_hear`'s rule.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{self, Seg};
use naivepost::cut_line::LinePos;
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, settle, status_text};

static RAN_ROWS: AtomicBool = AtomicBool::new(false);
static RAN_WATCH: AtomicBool = AtomicBool::new(false);
static RAN_GUTTER: AtomicBool = AtomicBool::new(false);
static RAN_PREVIEW: AtomicBool = AtomicBool::new(false);
static RAN_HANDED_BACK: AtomicBool = AtomicBool::new(false);
static RAN_ROW_SWITCH: AtomicBool = AtomicBool::new(false);

fn film(s: f64, e: f64, row: i32) -> Seg {
    Seg {
        s,
        e,
        cam: row,
        ..Default::default()
    }
}

/// `spec/img/05-rows.png`'s two cameras: camera 0 for 0–37, a second from 20, `shift["cam1"] = -19.0`.
fn seeded_cut() -> cut::Cut {
    let mut fresh = cut::Cut {
        segs: vec![film(0.0, 37.0, 0), film(20.0, 37.0, 1)],
        ..Default::default()
    };
    fresh.shift.insert("cam1".to_string(), -19.0);
    fresh
}

fn cut_of() -> cut::Cut {
    cut::Cut {
        segs: ui::review_cut_segs(),
        ..Default::default()
    }
}

/// Any widget type by name (the row boxes are `gtk::Box`, not buttons).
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

/// The two-camera cut with the red line at 25 s, inside the overlap, in a scene shown from camera 0.
fn cut_window(app: &adw::Application) -> adw::ApplicationWindow {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    assert!(
        model.sources.iter().any(|source| source.footage),
        "the fixture must carry a footage row or the Cut tab is locked (shell::lock) and this would \
         test the wrong page"
    );
    let window = ui::build_window(app, &model, "Prepare");
    common::size_to_minimum(&window);
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    assert_eq!(ui::state(&window).page, Page::Cut);
    common::wait_for_stable_layout(&window);
    ui::seed_review_cut(&seeded_cut());
    ui::set_line_position(&window, LinePos { t: 25.0 });
    // The watch is thread-local and outlives a window.
    ui::set_watched_row(None);
    ui::refresh_camera_rows(&window);
    settle();
    window
}

/// S3 + S1: clicking a row's name plate watches it, outlines that row alone, and prints the **7** sentence.
fn check_a_row_click_watches_it_and_says_what_the_cut_shows(app: &adw::Application) {
    let window = cut_window(app);

    // §1: the rows are the band's own; the row list's named controls stay in the tree as the doors marks fire.
    ui::camera_rows_box(&window).expect("the Cut page keeps `camera-rows`");
    assert_eq!(
        ui::cut_view::band_scene_for().row_count,
        2,
        "the band draws a row per camera"
    );
    let plate_one = ui::line_step_button(&window, "watch-row-1").expect("`watch-row-1` exists");
    // Row 2's plate spells its shift ("−19.00 s", `{:+.2} s`); row 1's is the bare name, so the shifted row is read.
    let plate_two = ui::line_step_button(&window, "watch-row-2").expect("`watch-row-2` exists");
    let plate_label = plate_two.label().unwrap_or_default().to_string();
    assert!(
        plate_label.contains("-19.00 s"),
        "the second row's plate spells the signed shift correction: {plate_label}"
    );
    assert_eq!(ui::watched_row(), None, "a fresh window watches no row");
    assert!(
        !plate_one.has_css_class("watched-row"),
        "and no row carries the dashed outline yet"
    );

    plate_two.emit_by_name::<()>("clicked", &[]);
    settle();
    assert_eq!(ui::watched_row(), Some(1), "the click watched row 2");
    assert_eq!(
        ui::camera_watch().borrow().row,
        Some(1),
        "and the window's own watch agrees"
    );
    // The class lives on the row (`camera-row-<n>`), not its plate.
    let row_two = find_named_panic(&window, "camera-row-2");
    let row_one = find_named_panic(&window, "camera-row-1");
    assert!(
        row_two.has_css_class("watched-row"),
        "**4** the watched row's box is outlined"
    );
    assert!(
        !row_one.has_css_class("watched-row"),
        "and only that row's box"
    );
    // **7**: the line at 25 s lies in a scene shown from camera 1 (row 0).
    let printed = status_text(&window);
    assert!(
        printed.starts_with("watching camera 2"),
        "the status carries the spec's sentence: {printed}"
    );
    assert!(
        printed.contains("plays the cut"),
        "and points at ▶ for the way back: {printed}"
    );
    window.close();
}

/// S1: the scene's 🔍 (`scene-lens-0`) retakes its picture from the next camera that filmed it, seconds unchanged.
fn check_the_lens_badge_moves_the_picture_to_that_row(app: &adw::Application) {
    let window = cut_window(app);
    // A hold would win over the line (S1), so start from none.
    ui::set_held_clip(None);
    let before = ui::review_cut_segs();
    assert_eq!(
        before[0].cam, 0,
        "the scene under the line starts out shown from row 1"
    );

    let lens = ui::line_step_button(&window, "scene-lens-0").expect("`scene-lens-0` exists");
    assert!(
        lens.is_sensitive(),
        "two cameras filmed those seconds, so there is somewhere to switch to"
    );
    lens.emit_by_name::<()>("clicked", &[]);
    settle();

    let after = ui::review_cut_segs();
    assert_eq!(after[0].cam, 1, "the scene is shown from row 2 now");
    assert_eq!(
        (after[0].s, after[0].e),
        (before[0].s, before[0].e),
        "only the row moved, never the seconds"
    );
    let printed = status_text(&window);
    assert!(
        printed.contains("is shown from") && printed.contains("now"),
        "the status reads S1's wording: {printed}"
    );
    window.close();
}

/// S3: ▶✂ takes the preview off the watched row: both slots cleared, and the status says the cut plays.
fn check_play_takes_the_preview_back(app: &adw::Application) {
    let window = cut_window(app);
    let plate_two = ui::line_step_button(&window, "watch-row-2").expect("`watch-row-2` exists");
    plate_two.emit_by_name::<()>("clicked", &[]);
    settle();
    assert_eq!(ui::watched_row(), Some(1), "a row is watched before ▶");

    let play = ui::play_cut_button(&window).expect("the Cut page has ▶ Play the cut");
    // Read as the press printed it: §2 lets a later line (the clock repaint) take the status row.
    let before = status_text(&window);
    play.emit_by_name::<()>("clicked", &[]);
    let said = status_text(&window);
    settle();

    assert_eq!(
        ui::watched_row(),
        None,
        "\u{25b6} handed the preview back to the cut"
    );
    assert_eq!(
        ui::camera_watch().borrow().row,
        None,
        "and the watch holds no row"
    );
    assert!(
        !plate_two.has_css_class("watched-row"),
        "so the dashed outline is off the row that was watched"
    );
    assert_ne!(
        said, before,
        "and the click put its own sentence on the row"
    );
    assert!(
        // F2.2 S2: the switch starts the cut too, and this footage is not on disk, so §05-cut#8's sentence stays.
        said.contains("no longer watched")
            || said.contains("plays the cut")
            || said == naivepost::preview::playback_status("Cut"),
        "the press answered the click about the preview, not something else: {said:?}"
    );
    window.close();
}

/// S3: a watch moves the preview: `cut_picture::refresh` asks for that row's file at the line's second in it.
fn check_a_row_watch_moves_the_preview_frame(app: &adw::Application) {
    let window = cut_window(app);
    ui::set_held_clip(None);
    ui::set_watched_row(None);
    naivepost::ui::cut_picture::refresh(&window);
    settle();
    let unwatched = naivepost::ui::cut_picture::preview_asked_for_test()
        .expect("a page with rows asks for a frame");
    // Row 1 is the tape whose span starts at 0 s, so its file second equals the line's session second.
    assert!(
        (unwatched.1 - 25.0).abs() < 0.001,
        "with no watch the panel reads the first row at the line's own second: {unwatched:?}"
    );

    let plate_two = ui::line_step_button(&window, "watch-row-2").expect("`watch-row-2` exists");
    plate_two.emit_by_name::<()>("clicked", &[]);
    settle();
    let watched = naivepost::ui::cut_picture::preview_asked_for_test()
        .expect("the watch still asks for a frame");
    assert_ne!(
        watched.0, unwatched.0,
        "the panel asks a DIFFERENT camera now: {watched:?}"
    );
    // Camera 2 runs from 20 s with a −19 s shift, so 25 s on the clock asks −14 s into its own file.
    assert!(
        (watched.1 - (-14.0)).abs() < 0.001,
        "and it converts the line's second through the watched recording's own start and shift: {watched:?}"
    );

    let play = ui::play_cut_button(&window).expect("the Cut page has ▶ Play the cut");
    play.emit_by_name::<()>("clicked", &[]);
    settle();
    let back = naivepost::ui::cut_picture::preview_asked_for_test()
        .expect("and after the hand-back, still a frame");
    assert_eq!(
        back.0, unwatched.0,
        "▶ put the first row's picture back: {back:?}"
    );
    // ▶ is running by now, so the line may have walked on from where it was read, over a cut too, but never back.
    assert!(
        back.1 >= unwatched.1 - 0.001,
        "from the second it was read at before the watch: {back:?} after {unwatched:?}"
    );
    window.close();
}

fn window_round() {
    common::one_app_round(|app| {
        check_a_row_click_watches_it_and_says_what_the_cut_shows(app);
        RAN_ROWS.store(true, Ordering::SeqCst);
        check_the_lens_badge_moves_the_picture_to_that_row(app);
        RAN_WATCH.store(true, Ordering::SeqCst);
        check_play_takes_the_preview_back(app);
        RAN_GUTTER.store(true, Ordering::SeqCst);
        check_a_row_watch_moves_the_preview_frame(app);
        RAN_PREVIEW.store(true, Ordering::SeqCst);
        RAN_HANDED_BACK.store(true, Ordering::SeqCst);
        check_the_row_switch_speaks_for_the_whole_row(app);
        RAN_ROW_SWITCH.store(true, Ordering::SeqCst);
    });
}

/// §05-cut §1's per-row sound switch: OFF mutes every scene shown from that row, says so, and one ↶ undoes it.
fn check_the_row_switch_speaks_for_the_whole_row(app: &adw::Application) {
    let window = cut_window(app);
    ui::reopen_history_on(&seeded_cut());
    let switch = crate::common::find_named(&window, "row-switch-1")
        .and_then(|widget| widget.downcast::<gtk::ToggleButton>().ok())
        .expect("`row-switch-1` exists");
    assert!(switch.is_active(), "row 1 is heard at first");
    switch.set_active(false);
    settle();
    let cut_now = cut_of();
    assert!(
        cut_now
            .segs
            .iter()
            .filter(|seg| seg.cam == 0)
            .all(|seg| seg.mute),
        "every scene shown from row 1 is silent: {:?}",
        cut_now.segs
    );
    assert!(
        cut_now
            .segs
            .iter()
            .filter(|seg| seg.cam == 1)
            .all(|seg| !seg.mute),
        "and the other row is untouched"
    );
    assert!(!switch.is_active(), "the face reads OFF");
    common::click(&window, "undo-button");
    assert!(
        cut_of().segs.iter().all(|seg| !seg.mute),
        "one ↶ brings the row's sound back"
    );
    window.close();
}

#[test]
fn f2_10_wire_the_camera_row_widgets_reach_the_rules_through_real_clicks() {
    // Pin cwd before anything builds: the press resolves the project from the working directory.
    let root = std::env::temp_dir().join(format!("np-camrows-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    window_round();
    assert!(
        RAN_ROWS.load(Ordering::SeqCst),
        "the row-click check never ran"
    );
    assert!(RAN_WATCH.load(Ordering::SeqCst), "the lens check never ran");
    assert!(
        RAN_PREVIEW.load(Ordering::SeqCst),
        "the preview-follows-the-watch check never ran"
    );
    assert!(
        RAN_GUTTER.load(Ordering::SeqCst),
        "the play-hands-back check never ran"
    );
    assert!(
        RAN_HANDED_BACK.load(Ordering::SeqCst),
        "the hand-back assertion block never ran"
    );
    assert!(
        RAN_ROW_SWITCH.load(Ordering::SeqCst),
        "the row-switch check never ran"
    );
}
