// F3.1 S4 (2026-11-20, the person: "why zoom so slow? … do all 3"): the zoom form's Curve is a choice, Ease in-out
// first and the answer a new zoom gets; picking Linear lands at once, and another answer of the form keeps the curve
// it holds (it used to read "Linear" whatever the record had, so any answer flattened an eased zoom).
//
// One application, one `connect_activate`, exactly one `Application::run` (`_files` runs this file on its own).

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{Cut, Seg};
use naivepost::fx_zoom;
use naivepost::ui;

use crate::common;
use common::{cut_page_settled_first as cut_page, settle};

static RAN: AtomicBool = AtomicBool::new(false);

fn drag_panel(from: (f64, f64), to: (f64, f64)) {
    let gesture = ui::zoom_gesture().expect("the page wired a drag onto the preview panel");
    gesture.emit_by_name::<()>("drag-begin", &[&from.0, &from.1]);
    gesture.emit_by_name::<()>("drag-end", &[&(to.0 - from.0), &(to.1 - from.1)]);
    settle();
}

fn the_zoom() -> naivepost::cut::Fx {
    ui::window_preview::newest_review_cut()
        .fx
        .into_iter()
        .find(|effect| effect.kind == "zoom")
        .expect("a zoom on the cut")
}

fn curve_choice(window: &adw::ApplicationWindow) -> gtk::DropDown {
    common::widget(window, "zoom-field-curve")
        .downcast::<gtk::DropDown>()
        .expect("the Curve is a choice")
}

fn round(app: &adw::Application) {
    let root = std::env::temp_dir().join("np-f31-curve");
    std::fs::create_dir_all(&root).unwrap();
    std::env::set_current_dir(&root).unwrap();
    let window = cut_page(
        app,
        &Cut {
            segs: vec![Seg {
                s: 0.0,
                e: 600.0,
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    ui::note_place(true);
    ui::note_zoom_place(true);
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 81.0 });
    let said = ui::press_zoom_item(&window);
    assert!(ui::zoom_armed(), "⊕ Zoom did not arm -- {said}");
    drag_panel((90.0, 70.0), (40.0, 30.0));
    let choice = curve_choice(&window);
    assert_eq!(choice.selected(), 0, "a new zoom's curve shows Ease in-out");
    let shown = choice
        .model()
        .and_downcast::<gtk::StringList>()
        .expect("a list of names");
    assert_eq!(
        (
            shown.string(0).map(|s| s.to_string()),
            shown.string(1).map(|s| s.to_string())
        ),
        (Some("Ease in-out".to_string()), Some("Linear".to_string()))
    );
    assert_eq!(
        the_zoom().ease,
        fx_zoom::EASE_IN_OUT,
        "the drawn zoom eases in and out"
    );
    choice.set_selected(1);
    settle();
    assert_eq!(
        the_zoom().ease,
        "",
        "Linear picked: it lands at once, no `ease` key"
    );
    choice.set_selected(0);
    settle();
    assert_eq!(the_zoom().ease, fx_zoom::EASE_IN_OUT);
    // Another answer of the form keeps the curve it holds.
    naivepost::ui::cut_zoom_hand::zoom_entry("zoom-field-length")
        .expect("the length field")
        .set_text("4");
    let _ = ui::land_zoom_form(&window);
    settle();
    let zoom = the_zoom();
    assert_eq!(
        (zoom.dur, zoom.ease.as_str()),
        (4.0, fx_zoom::EASE_IN_OUT),
        "{zoom:?}"
    );
    RAN.store(true, Ordering::SeqCst);
    window.close();
}

#[test]
fn f3_1_the_zoom_curve_is_a_choice_that_lands_and_stays() {
    common::one_app_round(round);
    assert!(RAN.load(Ordering::SeqCst), "the round never ran");
}
