//! §05-cut#2 §2 — "zoom 4 px/s at open, floor = fit the filmed length, ceiling 240 px/s": − stops at this
//! session's fit, and the stored zoom is what `cut_trim::clip_boxes` lays the boxes out at.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{self, Seg};
use naivepost::shell::Page;
use naivepost::timeline::{self, Recording};
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, settle};

static RAN_FLOOR: AtomicBool = AtomicBool::new(false);
static RAN_LAYOUT: AtomicBool = AtomicBool::new(false);

/// A two-minute take: its fit is not 4 px/s in any ordinary view, so the check is of the rule, not the constant.
fn tape() -> Vec<Recording> {
    vec![Recording {
        base: "session-tape".into(),
        start: 0.0,
        end: 120.0,
    }]
}

fn scenes() -> cut::Cut {
    cut::Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 30.0,
                ..Default::default()
            },
            Seg {
                s: 40.0,
                e: 60.0,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn cut_page(app: &adw::Application) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    assert_eq!(ui::state(&window).page, Page::Cut);
    ui::set_session_recordings(&tape());
    ui::seed_review_cut(&scenes());
    settle();
    window
}

fn button(window: &adw::ApplicationWindow, name: &str) -> gtk::Button {
    ui::line_step_button(window, name).unwrap_or_else(|| panic!("the toolbar carries {name}"))
}

fn check_the_floor_is_the_fit(app: &adw::Application) {
    let window = cut_page(app);
    let zoom_out = button(&window, "zoom-out-button");
    // The floor is worked out over the band's own view, measured as the wheel does.
    let view = ui::cut_view::wheel_gestures_view(&window);
    let want = timeline::floor_pps(&timeline::filmed_runs(&tape()), view);
    assert_ne!(
        want,
        naivepost::cut_screen::ZOOM_AT_OPEN,
        "this tape's fit is not the open zoom: {want}"
    );
    // In first: − never widens a band already showing the whole session.
    let zoom_in = button(&window, "zoom-in-button");
    for _ in 0..6 {
        zoom_in.emit_by_name::<()>("clicked", &[]);
        settle();
    }
    for _ in 0..40 {
        zoom_out.emit_by_name::<()>("clicked", &[]);
        settle();
    }
    let stopped = ui::cut_view::band_scene_for().pps;
    assert!(
        (stopped - want).abs() < 1e-6,
        "− bottoms out at the filmed-length fit {want}, not at {stopped}"
    );
    assert_eq!(
        stopped,
        ui::cut_view::live_pps(view),
        "and the door the layout reads answers with that same floor"
    );
    RAN_FLOOR.store(true, Ordering::SeqCst);
}

fn check_the_stored_zoom_moves_the_layout(app: &adw::Application) {
    let window = cut_page(app);
    let view = ui::cut_view::view_px(f64::from(ui::window::STRIP_WIDTH));
    let zoom_in = button(&window, "zoom-in-button");
    let painted = || ui::review_cut_segs();
    let _ = painted;

    let before = ui::window::strip_pps();
    let boxes_before = ui::window::strip_clip_boxes_for_test();
    zoom_in.emit_by_name::<()>("clicked", &[]);
    settle();
    let after = ui::window::strip_pps();
    let boxes_after = ui::window::strip_clip_boxes_for_test();

    assert!(
        after > before,
        "+ deepens the stored zoom: {before} -> {after}"
    );
    assert!(
        boxes_after[0].w > boxes_before[0].w,
        "the first clip's box grew with the zoom: {} -> {}",
        boxes_before[0].w,
        boxes_after[0].w
    );
    let expected = naivepost::cut_trim::clip_boxes(&painted(), ui::cut_view::live_pps(view));
    assert_eq!(
        boxes_after, expected,
        "the page paints what the stored zoom says"
    );
    assert!(
        after <= naivepost::cut_screen::ZOOM_MAX,
        "and never past the 240 px/s ceiling"
    );
    RAN_LAYOUT.store(true, Ordering::SeqCst);
}

fn round() {
    common::one_app_round(|app| {
        println!("CHECK 1 the floor is the filmed-length fit");
        check_the_floor_is_the_fit(app);
        println!("CHECK 2 the stored zoom moves the band");
        check_the_stored_zoom_moves_the_layout(app);
    });
}

#[test]
fn sec_05_cut_2_model_summary_full_schema_in_01_project_and_filesmd_3_s1_the_zoom_floor_is_the_film_length_fit_not_a_constant(
) {
    common::pin_private_cwd();
    round();
    assert!(
        RAN_FLOOR.load(Ordering::SeqCst),
        "the filmed-length-fit check never ran"
    );
}

#[test]
fn sec_05_cut_2_model_summary_full_schema_in_01_project_and_filesmd_3_s2_the_stored_zoom_moves_the_band_layout(
) {
    common::pin_private_cwd();
    round();
    assert!(
        RAN_LAYOUT.load(Ordering::SeqCst),
        "the stored-zoom-drives-the-layout check never ran"
    );
}
