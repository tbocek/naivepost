//! §06 F3.8 S5: an open form follows its record. A drag of the bar re-draws the form on the record where it now
//! stands, ⌦ on it closes the form, and opening another kind's form closes the first one, landing what it had
//! typed. First rewrite: the form kept the old record, so its next answer added a second zoom at the old start
//! or brought a removed one back, and a second kind's form left the first on screen with its answers lost.
//!
//! One application, one `connect_activate`, exactly one `#[test]`: these checks mutate process-shared GTK state.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{Cut, Fx, Seg};
use naivepost::ui;
use naivepost::ui::cut_band_marks::{self as marks, Mark};

use crate::common;
use common::{cut_page_unpainted as cut_page, settle};

static RAN: AtomicBool = AtomicBool::new(false);

fn seeded() -> Cut {
    Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 120.0,
            ..Default::default()
        }],
        fx: vec![
            Fx {
                kind: "zoom".to_string(),
                t: 20.0,
                dur: 10.0,
                ..Default::default()
            },
            Fx {
                kind: "volume".to_string(),
                t: 70.0,
                dur: 10.0,
                gain: 0.5,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn cut_now() -> Cut {
    ui::window_preview::newest_review_cut()
}

fn zooms() -> Vec<Fx> {
    cut_now()
        .fx
        .into_iter()
        .filter(|fx| fx.kind == "zoom")
        .collect()
}

fn page(app: &adw::Application) -> adw::ApplicationWindow {
    let window = cut_page(app, &seeded());
    ui::set_held_effect(None);
    for _ in 0..10 {
        if ui::cut_view::band_scene_for().pps * 10.0 >= 150.0 {
            break;
        }
        ui::press_zoom(&window, true);
        settle();
    }
    window
}

/// A point on the zoom's bar, clear of its ends and of its ✕.
fn zoom_bar(window: &adw::ApplicationWindow) -> (f64, f64) {
    ui::cut_view::repaint_page(window);
    settle();
    let bar = marks::placed_on()
        .into_iter()
        .find(|placed| matches!(placed.mark, Mark::Bar(0)))
        .expect("the zoom's bar is on the band");
    let (x, y, _, h) = bar.rect.expect("a bar is a box");
    (x + 30.0, y + h / 2.0)
}

fn open_zoom_form(window: &adw::ApplicationWindow) {
    let at = zoom_bar(window);
    let gesture = ui::window::band_line_gesture_for_test().expect("the band takes clicks");
    gesture.emit_by_name::<()>("released", &[&1i32, &at.0, &at.1]);
    settle();
    assert!(
        ui::zoom_form_open().is_some(),
        "a click on the bar opened its form"
    );
}

fn drag_bar(window: &adw::ApplicationWindow, seconds: f64) {
    let at = zoom_bar(window);
    let pps = ui::cut_view::band_scene_for().pps;
    let gesture = ui::band_left_gesture_for_test().expect("the band's left drag");
    gesture.emit_by_name::<()>("drag-begin", &[&at.0, &at.1]);
    settle();
    let dx = seconds * pps;
    gesture.emit_by_name::<()>("drag-update", &[&dx, &0.0f64]);
    settle();
    gesture.emit_by_name::<()>("drag-end", &[&dx, &0.0f64]);
    settle();
}

fn round(app: &adw::Application) {
    // A drag of the bar with its form open: the form follows, so its next answer rewrites the moved zoom.
    let window = page(app);
    open_zoom_form(&window);
    drag_bar(&window, 6.0);
    let moved = zooms();
    assert_eq!(moved.len(), 1);
    assert!(
        (moved[0].t - 26.0).abs() < 0.5,
        "the drag moved it: {moved:?}"
    );
    let form = ui::zoom_form_open().expect("the form stays open through the drag");
    assert!(
        (form.at - moved[0].t).abs() < 1e-9,
        "the form says where its zoom stands now: {} against {}",
        form.at,
        moved[0].t
    );
    ui::land_zoom_form(&window);
    settle();
    assert_eq!(
        zooms().len(),
        1,
        "the next answer rewrote the moved zoom, no copy at 20 s: {:?}",
        zooms()
    );

    // ⌦ on the record with its form open: the form goes, and nothing it answers brings the zoom back.
    let window = page(app);
    open_zoom_form(&window);
    ui::remove_effect_at(&window, 0);
    settle();
    assert!(zooms().is_empty(), "the zoom is gone");
    assert!(ui::zoom_form_open().is_none(), "its form went with it");
    ui::land_zoom_form(&window);
    settle();
    assert!(
        zooms().is_empty(),
        "an answer after it brings nothing back: {:?}",
        zooms()
    );

    // Another kind's form: the zoom's closes, and what was typed into it landed first.
    let window = page(app);
    open_zoom_form(&window);
    let volume = cut_now().fx[1].clone();
    ui::open_effect_form(&window, &volume);
    settle();
    assert!(ui::volume_form_open().is_some(), "the volume form is open");
    assert!(
        ui::zoom_form_open().is_none(),
        "the zoom's form is not left standing beside it"
    );
    assert_eq!(
        zooms().len(),
        1,
        "and the zoom stays as it was: {:?}",
        zooms()
    );
    window.close();
}

#[test]
fn f3_8_s5b_a_form_follows_its_record() {
    common::one_app_round(|app| {
        round(app);
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst), "the round never ran");
}
