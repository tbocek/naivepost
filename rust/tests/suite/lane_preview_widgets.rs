//! §06-effects §2 over the real Cut page: the effects lane and the preview overlays draw what the records hold.
//! GTK allows one `Application::run`, so every check runs inside one activate; cwd is pinned to a temp root.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::{fixture_dir, hold_last_window, release_last_window, settle, tape, widget_in};
use gtk4 as gtk;
use naivepost::cut::{Cut, EffectKind, Fx};
use naivepost::shell::Page;
use naivepost::timeline::Recording;
use naivepost::ui;

static RAN_EMPTY_LANE: AtomicBool = AtomicBool::new(false);
static RAN_BAR_IN_ROW: AtomicBool = AtomicBool::new(false);
static RAN_HELD_OVERLAY: AtomicBool = AtomicBool::new(false);
static RAN_UNDO_TAKES_BAR: AtomicBool = AtomicBool::new(false);
static RAN_SEAT: AtomicBool = AtomicBool::new(false);

fn click(window: &adw::ApplicationWindow, name: &str) {
    ui::line_step_button(window, name)
        .unwrap_or_else(|| panic!("the Cut page drew no {name}"))
        .emit_by_name::<()>("clicked", &[]);
    settle();
}

fn on_band(window: &adw::ApplicationWindow, index: usize) -> bool {
    ui::cut_view::repaint_page(window);
    settle();
    ui::cut_band_marks::placed_on().into_iter().any(|placed| {
        matches!(
            placed.mark,
            ui::cut_band_marks::Mark::Bar(i) | ui::cut_band_marks::Mark::Effect(i) if i == index
        )
    })
}

/// A window on the Cut tab with `seeded` as its cut; the previous check's window is dropped first.
fn cut_page(app: &adw::Application, tape: &[Recording], seeded: &Cut) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    assert!(
        model.sources.iter().any(|source| source.footage),
        "the fixture must carry a footage row or the Cut tab is locked (shell::lock)"
    );
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_by_name::<()>("clicked", &[]);
    // build_window's order: reopen the history on the seeded cut, then show, so Undo returns to this baseline.
    ui::reopen_history_on(seeded);
    ui::seed_review_cut(seeded);
    settle();
    let _ = tape;
    window
}

/// A caption covering 12.0 mid-fade (2 s fade in), so "held draws full" is not a coincidence of full alpha.
fn held_caption() -> Fx {
    Fx {
        kind: "text".to_string(),
        t: 10.0,
        dur: 6.0,
        trans: 2.0,
        text: "a caption".to_string(),
        ..Default::default()
    }
}

/// §2: nothing stands under the preview frame; every effect is on the band's effects lane.
fn the_lane_sits_under_the_frame(app: &adw::Application) {
    let window = cut_page(app, &tape(), &Cut::default());
    assert!(
        widget_in(&window, "preview-panel").is_some(),
        "the Cut page drew the preview panel"
    );
    assert!(
        widget_in(&window, "effects-lane").is_none(),
        "no strip of effect bars under the preview"
    );
    RAN_SEAT.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

/// §06-effects §2: the lane and preview draw what the records hold, the one in hand full and outlined.
fn lane_preview_round(app: &adw::Application) {
    the_lane_sits_under_the_frame(app);

    let window = cut_page(app, &tape(), &Cut::default());
    assert!(
        !on_band(&window, 0),
        "an empty cut has nothing on the effects lane"
    );
    RAN_EMPTY_LANE.store(true, Ordering::SeqCst);
    window.close();
    settle();

    // 🔊 Volume records on its form's first answer; a placed line gives the press seconds to work on (§F3.6).
    let window = cut_page(app, &tape(), &Cut::default());
    ui::note_place(true);
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 12.0 });
    click(&window, "effect-item-volume");
    assert_eq!(
        ui::window_preview::newest_review_cut().fx.len(),
        0,
        "the press alone adds no record -- the loudness is still an unanswered question"
    );
    widget_in(&window, "volume-field-percent")
        .expect("the volume form drew its percent")
        .downcast::<gtk::Entry>()
        .expect("the percent is an entry")
        .set_text("80");
    common::wait_until("the typed percent put one record on the cut", || {
        ui::window_preview::newest_review_cut().fx.len() == 1
    });
    assert!(
        on_band(&window, 0),
        "the new record stands on the band's effects lane"
    );
    RAN_BAR_IN_ROW.store(true, Ordering::SeqCst);
    window.close();
    settle();

    // Held, the mid-fade caption must read 1.0 (§2 "the held one full") and carry the dashed violet class.
    let mut seeded = Cut::default();
    seeded.fx.push(held_caption());
    let window = cut_page(app, &tape(), &seeded);
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 12.0 });
    ui::set_held_effect(Some(held_caption()));
    ui::refresh_effects_lane(&window);
    settle();
    let held_overlay = widget_in(&window, "preview-overlay-0")
        .expect("the record in hand gets an overlay named for its index");
    assert!(
        (held_overlay.opacity() - 1.0).abs() < 1e-9,
        "the held overlay draws full, got {}",
        held_overlay.opacity()
    );
    assert!(
        held_overlay.has_css_class("held-effect"),
        "and carries the dashed outline class"
    );
    ui::press_fx_lane(&window);
    ui::refresh_effects_lane(&window);
    settle();
    assert!(
        ui::cut_hand::held_effect().is_none(),
        "the lane took the effect out of hand"
    );
    assert!(
        !widget_in(&window, "preview-overlay-0")
            .map(|w| w.has_css_class("held-effect"))
            .unwrap_or(false),
        "released: the outline is removed, so nothing claims an effect is still in hand"
    );
    RAN_HELD_OVERLAY.store(true, Ordering::SeqCst);
    window.close();
    settle();

    let window = cut_page(app, &tape(), &Cut::default());
    ui::note_place(true);
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 12.0 });
    click(&window, "effect-item-volume");
    widget_in(&window, "volume-field-percent")
        .expect("the volume form drew its percent")
        .downcast::<gtk::Entry>()
        .expect("the percent is an entry")
        .set_text("80");
    common::wait_until("the volume's first answer placed it", || {
        ui::window_preview::newest_review_cut().fx.len() == 1
    });
    assert!(on_band(&window, 0), "the bar is there before the undo");
    click(&window, "undo-button");
    assert_eq!(
        ui::window_preview::newest_review_cut().fx.len(),
        0,
        "Undo took the record back"
    );
    assert!(
        !on_band(&window, 0),
        "a bar left on screen for an undone effect would be a lie about what this cut holds"
    );
    RAN_UNDO_TAKES_BAR.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

#[test]
fn sec_06_effects_2_the_lane_and_the_preview_wire_the_lane_and_the_preview_draw_what_the_records_hold(
) {
    let root = std::env::temp_dir().join(format!("np-lane-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(lane_preview_round);
        // `run()` would hand GTK the harness argv, which rejects flags like `--nocapture`.
        app.run_with_args::<String>(&[]);
    });

    assert!(
        RAN_EMPTY_LANE.load(Ordering::SeqCst),
        "the empty-lane check never ran"
    );
    assert!(
        RAN_BAR_IN_ROW.load(Ordering::SeqCst),
        "the bar-in-row check never ran"
    );
    assert!(
        RAN_HELD_OVERLAY.load(Ordering::SeqCst),
        "the held-overlay check never ran"
    );
    assert!(
        RAN_UNDO_TAKES_BAR.load(Ordering::SeqCst),
        "the undo-takes-the-bar check never ran"
    );
    assert!(
        RAN_SEAT.load(Ordering::SeqCst),
        "the lane-seat check never ran"
    );
    // Keeps the `EffectKind` import used.
    let _ = EffectKind::Text;
}
