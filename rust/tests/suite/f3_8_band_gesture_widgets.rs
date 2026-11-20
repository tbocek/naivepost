// F3.8 Hold, move, resize, edit, remove — an effect's bar ON THE BAND (2026-11-20: the strip of bars under the preview
// is gone; its press moved here). Driven through the band's real controllers: the left drag gesture (`cut_band_trim`)
// and the band's click (its release opens the form through the mark). Proves:
//   (1) a press that does not travel is a CLICK: the form opens, nothing moves;
//   (2) a drag on the middle picks the effect up and slides it with the hand, says so, the release writes the file;
//   (3) a slid effect snaps to a scene end within 8 px;
//   (4) the ticks of one drag are ONE ↶;
//   (5) the round ✕ at the bar's right end: ringed under the pointer, named, a click takes the effect out (one ↶ back).
// The ends of a bar are `f3_8_band_effect_ends_resize`'s.
//
// One application, one `connect_activate`, exactly one `#[test]`: these checks mutate process-shared GTK state.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{Cut, Fx, Seg};
use naivepost::fx_band;
use naivepost::layout::Tree;
use naivepost::ui;
use naivepost::ui::cut_band_marks::{self as marks, Mark, Placed};

use crate::common;
use common::{cut_page_unpainted as cut_page, settle, status_text};

static RAN: AtomicBool = AtomicBool::new(false);

/// A 10 s zoom at 20 s on a two-minute cut; `border` splits the cut there when given.
fn cut_with_zoom(border: Option<f64>) -> Cut {
    let mut cut_ = Cut::default();
    match border {
        Some(at) => {
            cut_.segs.push(Seg {
                s: 0.0,
                e: at,
                ..Default::default()
            });
            cut_.segs.push(Seg {
                s: at,
                e: 120.0,
                ..Default::default()
            });
        }
        None => cut_.segs.push(Seg {
            s: 0.0,
            e: 120.0,
            ..Default::default()
        }),
    }
    cut_.fx.push(Fx {
        kind: "zoom".to_string(),
        t: 20.0,
        dur: 10.0,
        ..Default::default()
    });
    cut_
}

fn cut_now() -> Cut {
    ui::window_preview::newest_review_cut()
}

/// Zoom in until the 10 s zoom is a bar of at least 150 px, as a person would before handling one.
fn zoom_in(window: &adw::ApplicationWindow) {
    for _ in 0..10 {
        if ui::cut_view::band_scene_for().pps * 10.0 >= 150.0 {
            break;
        }
        ui::press_zoom(window, true);
        settle();
    }
}

fn page(app: &adw::Application, seeded: &Cut) -> adw::ApplicationWindow {
    let window = cut_page(app, seeded);
    ui::set_held_effect(None);
    zoom_in(&window);
    window
}

fn placed(window: &adw::ApplicationWindow, pick: impl Fn(&Mark) -> bool) -> Placed {
    ui::cut_view::repaint_page(window);
    settle();
    marks::placed_on()
        .into_iter()
        .find(|placed| pick(&placed.mark))
        .unwrap_or_else(|| panic!("no such mark on the band: {:?}", marks::placed_on()))
}

/// A point on the bar's middle, clear of its ends and of its ✕.
fn middle(window: &adw::ApplicationWindow) -> (f64, f64) {
    let bar = placed(window, |mark| matches!(mark, Mark::Bar(0)));
    let (x, y, _, h) = bar.rect.expect("a bar is a box");
    (x + 30.0, y + h / 2.0)
}

/// The left button pressed at `(x, y)`, moved through `steps`, released at the last one, the way GTK fires a drag:
/// `drag-begin` the absolute press, the others the offset from it.
fn drag(at: (f64, f64), steps: &[f64]) {
    let gesture = ui::band_left_gesture_for_test().expect("the band's left drag");
    gesture.emit_by_name::<()>("drag-begin", &[&at.0, &at.1]);
    settle();
    for dx in steps {
        gesture.emit_by_name::<()>("drag-update", &[dx, &0.0f64]);
        settle();
    }
    let last = steps.last().copied().unwrap_or(0.0);
    gesture.emit_by_name::<()>("drag-end", &[&last, &0.0f64]);
    settle();
}

/// The band's click at `(x, y)`: its release is what a click on a mark answers.
fn click_at(x: f64, y: f64) {
    let gesture = ui::window::band_line_gesture_for_test().expect("the band takes clicks");
    gesture.emit_by_name::<()>("released", &[&1i32, &x, &y]);
    settle();
}

fn session_tree() -> Tree {
    let root = std::env::current_dir().expect("cwd is pinned");
    Tree::new(naivepost::startup::session_dir(&root))
        .expect("the working copy is a .naivepost folder")
}

fn round(app: &adw::Application) {
    // --- (1) a press that does not travel is a click: the form, nothing moved -------------------------------------
    let window = page(app, &cut_with_zoom(None));
    let at = middle(&window);
    drag(at, &[2.0]);
    click_at(at.0, at.1);
    assert!(
        ui::zoom_form_open().is_some(),
        "a 2 px press on the bar opened the zoom's form"
    );
    assert!(
        ui::cut_hand::held_effect().is_none(),
        "a click never picks the effect up"
    );
    assert_eq!(cut_now().fx, cut_with_zoom(None).fx, "and wrote nothing");
    common::click(&window, "cut-form-close");

    // --- (2) a drag on the middle slides the effect with the hand ----------------------------------------------------
    let window = page(app, &cut_with_zoom(None));
    let pps = ui::cut_view::band_scene_for().pps;
    drag(middle(&window), &[3.0 * pps, 6.0 * pps]);
    let moved = cut_now().fx[0].clone();
    assert!(
        (moved.t - 26.0).abs() <= 1.0 / pps,
        "the effect followed the hand 6 s to the right: {moved:?}"
    );
    assert_eq!(moved.dur, 10.0, "a slide never changes the length");
    assert_eq!(status_text(&window), fx_band::moved("Zoom"));
    assert!(
        ui::zoom_form_open().is_none(),
        "a drag is not a click: no form opened"
    );
    assert!(
        ui::cut_hand::held_effect().is_some(),
        "S2: the hold outlives the release"
    );
    let on_disk = naivepost::cut::load(&session_tree()).expect("cut.json was written");
    assert_eq!(
        on_disk.fx[0].t, moved.t,
        "the release wrote the moved second to cut.json"
    );

    // --- (3) a slid effect snaps to a scene end within 8 px ---------------------------------------------------------
    let window = page(app, &cut_with_zoom(Some(24.0)));
    let pps = ui::cut_view::band_scene_for().pps;
    // The start lands 4 px short of the scene end at 24 s: inside the reach, so it lands ON it.
    drag(middle(&window), &[4.0 * pps - 4.0]);
    assert_eq!(
        cut_now().fx[0].t,
        24.0,
        "the effect's start snapped onto the scene end"
    );

    // --- (4) many ticks of one drag are one ↶ -----------------------------------------------------------------------
    let window = page(app, &cut_with_zoom(None));
    let pps = ui::cut_view::band_scene_for().pps;
    let steps: Vec<f64> = (1..=8).map(|tick| tick as f64 * pps).collect();
    drag(middle(&window), &steps);
    assert!(
        cut_now().fx[0].t > 25.0,
        "the drag moved it: {:?}",
        cut_now().fx[0]
    );
    ui::press_undo(&window);
    settle();
    assert_eq!(cut_now().fx[0].t, 20.0, "one ↶ took all eight ticks back");

    // --- (5) the round ✕ at the bar's right end ---------------------------------------------------------------------
    let window = page(app, &cut_with_zoom(None));
    let bar = placed(&window, |mark| matches!(mark, Mark::Bar(0)));
    let cross = placed(&window, |mark| matches!(mark, Mark::EffectCross(0)));
    let (x, y, w, h) = bar.rect.expect("a bar is a box");
    assert!(
        cross.rect.is_none()
            && cross.x > x + w / 2.0
            && cross.x < x + w - 6.0
            && (cross.y - (y + h / 2.0)).abs() < 1.0,
        "a round ✕ on the bar's right end, clear of the end's grip: bar {:?}, ✕ at ({}, {})",
        bar.rect,
        cross.x,
        cross.y
    );
    assert_eq!(
        ui::band_cursor_at(cross.x, cross.y),
        Some("pointer"),
        "the hand over it"
    );
    let motion = ui::band_motion_for_test().expect("the band follows the pointer");
    motion.emit_by_name::<()>("motion", &[&cross.x, &cross.y]);
    settle();
    assert_eq!(
        marks::hovered(),
        Some(Mark::EffectCross(0)),
        "the ✕ under the pointer is the hovered mark (ringed)"
    );
    let band = common::widget(&window, "track-band");
    assert_eq!(
        band.tooltip_text().map(|tip| tip.to_string()).as_deref(),
        Some("remove Zoom 10.0s \u{2014} \u{21b6} Undo takes it back"),
        "and named"
    );
    click_at(cross.x, cross.y);
    assert!(
        cut_now().fx.is_empty(),
        "a click on the ✕ took the zoom out"
    );
    assert_eq!(status_text(&window), fx_band::removed("Zoom"));
    ui::press_undo(&window);
    settle();
    assert_eq!(cut_now().fx, cut_with_zoom(None).fx, "one ↶ brings it back");

    RAN.store(true, Ordering::SeqCst);
}

#[test]
fn f3_8_an_effect_bar_on_the_band_clicks_moves_snaps_and_has_a_round_cross() {
    common::pin_private_cwd();
    common::one_app_round(round);
    assert!(RAN.load(Ordering::SeqCst), "the round never ran");
}
