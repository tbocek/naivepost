//! §06 F3.8 S2: an effect's bar shortened by its end keeps its fades inside its new length, shared as a form shares
//! them, and drawn out again gets them back. First rewrite: a 2 s volume kept its two 2 s fades.
//!
//! One application, one `connect_activate`, exactly one `#[test]`: these checks mutate process-shared GTK state.

use adw::prelude::*;

use naivepost::cut::{Cut, Fx, Seg};
use naivepost::ui;
use naivepost::ui::cut_band_marks::{self as marks, Mark, Placed};

use crate::common;
use common::{cut_page_unpainted as cut_page, settle};

fn seeded() -> Cut {
    Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 60.0,
            ..Default::default()
        }],
        fx: vec![Fx {
            kind: "volume".to_string(),
            t: 20.0,
            dur: 10.0,
            gain: 0.5,
            trans: 2.0,
            tout: 2.0,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn cut_now() -> Cut {
    ui::window_preview::newest_review_cut()
}

fn bar(window: &adw::ApplicationWindow) -> Placed {
    ui::cut_view::repaint_page(window);
    settle();
    marks::placed_on()
        .into_iter()
        .find(|placed| matches!(placed.mark, Mark::Bar(0)))
        .unwrap_or_else(|| panic!("no bar on the band: {:?}", marks::placed_on()))
}

fn drag(x: f64, y: f64, dx: f64) {
    let gesture = ui::band_left_gesture_for_test().expect("the band's left drag");
    gesture.emit_by_name::<()>("drag-begin", &[&x, &y]);
    settle();
    gesture.emit_by_name::<()>("drag-update", &[&dx, &0.0f64]);
    settle();
    gesture.emit_by_name::<()>("drag-end", &[&dx, &0.0f64]);
    settle();
}

fn round(app: &adw::Application) {
    let window = cut_page(app, &seeded());
    ui::set_held_effect(None);
    for _ in 0..10 {
        if ui::cut_view::band_scene_for().pps * 10.0 >= 200.0 {
            break;
        }
        ui::press_zoom(&window, true);
        settle();
    }
    let pps = ui::cut_view::band_scene_for().pps;
    let (x, y, w, h) = bar(&window).rect.expect("a bar is a box");
    let mid = y + h / 2.0;
    // The end dragged 8 s to the left: a 2 s volume.
    drag(x + w - 2.0, mid, -8.0 * pps);
    let short = cut_now().fx[0].clone();
    assert!(
        (short.dur - 2.0).abs() < 2.0 / pps,
        "the bar is 2 s now: {short:?}"
    );
    assert!(
        short.trans + short.tout <= short.dur + 1e-9,
        "its fades fit inside it: {short:?}"
    );
    assert!(
        (short.trans - short.tout).abs() < 1e-9,
        "shared as they stood, half each"
    );
    window.close();
}

#[test]
fn f3_8_s2_a_shortened_bar_s_fades_fit_inside_it() {
    common::pin_private_cwd();
    common::one_app_round(round);
}
