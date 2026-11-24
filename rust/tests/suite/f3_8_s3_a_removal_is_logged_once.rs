//! §06 F3.8 S3: ⌦ on an effect in hand, and its bar's ✕, say "removed ‹Kind›" once in the log; picking an effect up
//! says so on the status line only. First rewrite: every ⌦ logged the removal twice, and a drag logged its pick-up.
//!
//! One application, one `connect_activate`, exactly one `#[test]`: these checks mutate process-shared GTK state.

use adw::prelude::*;

use naivepost::cut::{Cut, Fx, Seg};
use naivepost::fx_band;
use naivepost::ui;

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
            kind: "zoom".to_string(),
            t: 20.0,
            dur: 10.0,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn removals_since(from: usize) -> usize {
    ui::window_logs()[from..]
        .iter()
        .filter(|line| line.starts_with("removed "))
        .count()
}

fn round(app: &adw::Application) {
    // ⌦ with the zoom in hand.
    let window = cut_page(app, &seeded());
    let zoom = ui::window_preview::newest_review_cut().fx[0].clone();
    ui::set_held_effect(Some(zoom));
    let before = ui::window_logs().len();
    ui::window_trim_strip::delete_key(&window, gtk4::gdk::Key::Delete);
    settle();
    assert!(
        ui::window_preview::newest_review_cut().fx.is_empty(),
        "the zoom is gone"
    );
    assert_eq!(
        removals_since(before),
        1,
        "said once: {:?}",
        &ui::window_logs()[before..]
    );
    window.close();

    // The ✕ answered through the bar's press.
    let window = cut_page(app, &seeded());
    let before = ui::window_logs().len();
    let answer = ui::press_effect_bar(&window, 0, 100.0, 120.0, 0.0, true);
    settle();
    assert_eq!(answer, fx_band::Press::Kill);
    assert_eq!(
        removals_since(before),
        1,
        "said once: {:?}",
        &ui::window_logs()[before..]
    );

    // A pick-up is the status line's; nothing changed in the cut, so the log has nothing new.
    let window = cut_page(app, &seeded());
    let before = ui::window_logs().len();
    let held = ui::press_effect_bar(&window, 0, 60.0, 120.0, 20.0, false);
    settle();
    assert!(matches!(held, fx_band::Press::Hold { .. }), "{held:?}");
    assert!(
        !ui::window_logs()[before..]
            .iter()
            .any(|line| line.contains("picked up")),
        "{:?}",
        &ui::window_logs()[before..]
    );
    window.close();
}

#[test]
fn f3_8_s3_a_removal_is_logged_once() {
    common::pin_private_cwd();
    common::one_app_round(round);
}
