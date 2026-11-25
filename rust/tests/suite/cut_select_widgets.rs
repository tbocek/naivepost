//! F2.6 — the wire: a real drag on `select-surface` selects what it was drawn on, and the real ✕ clears it.
//! One application, one `#[test]`: the checks share the window's selection slot and readout.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::{cut_window_with_footage as cut_window, settle};
use naivepost::cut_hear;
use naivepost::cut_select::{self, Scope, Surface};
use naivepost::ui;

static RAN_DRAG: AtomicBool = AtomicBool::new(false);
static RAN_SOUND: AtomicBool = AtomicBool::new(false);
static RAN_BANDS: AtomicBool = AtomicBool::new(false);
static RAN_FX_LANE: AtomicBool = AtomicBool::new(false);

/// Read from the wiring's own constant, so the seconds asserted are the ones the handler computed.
const PPS: f64 = ui::SELECT_SURFACE_PPS;

/// F2.6 S1 + S2 + S3: a real drag draws a band scoped to its ground, the readout follows it, the cross clears it.
fn check_a_real_drag_selects_and_the_cross_clears(app: &adw::Application) {
    let window = cut_window(app);

    // §1's ✕ is a mark the band draws (badge 27); `clear-selection` stays in the tree, unseen, as its door.
    let cross = ui::clear_selection_button(&window).expect("the Cut page carries clear-selection");
    assert!(
        !ui::cut_band_marks::placed_on()
            .iter()
            .any(|placed| placed.mark == ui::cut_band_marks::Mark::SelectionCross),
        "no band, so the band draws no selection cross"
    );
    assert!(
        !cross.is_sensitive(),
        "with no band there is nothing to clear"
    );
    assert!(ui::selection().is_none(), "a fresh window holds no band");
    assert_eq!(
        ui::selection_readout(&window)
            .expect("the Cut page carries selection-readout")
            .text()
            .as_str(),
        cut_select::READOUT_NONE,
        "the empty readout is the module's own unclicked text"
    );

    // The placeholder drag surface still carries its gesture, driven here the toolkit's way.
    ui::select_surface(&window).expect("the Cut page carries select-surface");
    let gesture = ui::selection_gesture().expect("the surface carries a drag gesture");

    // The handler converts x to session seconds at PPS: 160 px is 40 s.
    gesture.emit_by_name::<()>("drag-begin", &[&0.0f64, &0.0f64]);
    gesture.emit_by_name::<()>("drag-update", &[&160.0f64, &0.0f64]);
    gesture.emit_by_name::<()>("drag-end", &[&160.0f64, &0.0f64]);
    settle();

    let expected = cut_select::draw(Surface::Ruler, None, 0.0, 160.0 / PPS)
        .expect("the rule itself accepts this surface and span");
    let band = ui::selection().expect("the drag drew a band");
    assert_eq!(
        band, expected,
        "the widget path returns exactly what cut_select::draw returns for the same surface and seconds"
    );
    assert!(
        matches!(band.scope, Scope::Footage { row } if row == cut_select::ANY_ROW),
        "a drag on ruler ground selects the whole timeline's footage, not one camera's"
    );

    let readout = ui::selection_readout(&window)
        .expect("readout present")
        .text()
        .to_string();
    println!("READOUT {readout}");
    assert!(
        readout.starts_with(cut_select::READOUT_PREFIX),
        "the readout is labelled, got {readout}"
    );
    assert!(
        readout.contains(&cut_hear::scene_clock(band.start))
            && readout.contains(&cut_hear::scene_clock(band.end)),
        "the readout carries the band's own from/to, got {readout}"
    );
    assert_ne!(
        readout,
        cut_select::READOUT_NONE,
        "a band replaces the empty text"
    );

    assert!(cross.is_sensitive(), "holding a band makes the cross live");

    cross.emit_by_name::<()>("clicked", &[]);
    settle();
    assert!(ui::selection().is_none(), "the cross cleared the band");
    assert!(
        !cross.is_sensitive(),
        "and the cross went insensitive again -- the sensitivity tracks the state"
    );
    let after = ui::selection_readout(&window)
        .expect("readout present")
        .text()
        .to_string();
    assert_eq!(
        after,
        cut_select::READOUT_NONE,
        "the readout fell back to the empty text"
    );

    window.close();
}

/// F2.6 S4: a sound-scoped band greys Add/Split/Remove and re-aims Copy and Insert at sound.
fn check_a_sound_selection_reaches_the_verb_state(app: &adw::Application) {
    let window = cut_window(app);
    let recording = "2026-09-16 17-26-20";

    // Sixty seconds, long past P.policy.minSceneSeconds, so the grey-out is scope alone.
    let band = ui::draw_selection(&window, Surface::BelowRows, Some(recording), 10.0, 70.0)
        .expect("a drag on a lane selects that recording's sound");
    assert_eq!(
        band.scope,
        Scope::Sound {
            recording: recording.to_string()
        },
        "the band is scoped to the one recording it was drawn on"
    );
    assert!(band.length() >= cut_select::MIN_SCENE_SECONDS);

    let verbs = ui::selection_verbs(&window);
    assert!(!verbs.add, "a sound selection greys Add");
    assert!(!verbs.split, "a sound selection greys Split");
    assert!(!verbs.remove, "a sound selection greys Remove");
    assert!(verbs.copy, "Copy still works -- it takes the sound");
    assert_eq!(
        verbs.insert,
        cut_select::InsertAim::Sound,
        "and Insert aims at sound, not between the footage"
    );

    assert!(ui::clear_selection(&window), "there was something to clear");
    let after = ui::selection_verbs(&window);
    assert!(
        !after.add,
        "with nothing selected Add stays off -- it needs a band"
    );
    assert!(!after.copy, "and Copy has nothing to take");
    assert_eq!(
        after.insert,
        cut_select::InsertAim::Footage,
        "Insert falls back to footage with no sound selection"
    );

    window.close();
}

fn window_round() {
    common::one_app_round(|app| {
        check_a_real_drag_selects_and_the_cross_clears(app);
        RAN_DRAG.store(true, Ordering::SeqCst);
        check_a_sound_selection_reaches_the_verb_state(app);
        RAN_SOUND.store(true, Ordering::SeqCst);
        check_a_real_drag_scopes_to_the_surface_under_the_pointer(app);
        RAN_BANDS.store(true, Ordering::SeqCst);
        check_a_press_on_the_effects_lane_puts_a_held_effect_down(app);
        RAN_FX_LANE.store(true, Ordering::SeqCst);
    });
}

#[test]
fn f2_6_s1_and_s2_a_drag_selects_and_the_cross_clears_through_real_widgets() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_DRAG.load(Ordering::SeqCst),
        "the drag-and-cross check never ran"
    );
    assert!(
        RAN_SOUND.load(Ordering::SeqCst),
        "the sound-scope verb check never ran"
    );
    assert!(
        RAN_BANDS.load(Ordering::SeqCst),
        "the per-band scope check never ran"
    );
    assert!(
        RAN_FX_LANE.load(Ordering::SeqCst),
        "the effects-lane put-down check never ran"
    );
}

/// F2.6 S1: the real `gtk::GestureDrag` on `select-surface`, pressed at a y inside each band.
fn check_a_real_drag_scopes_to_the_surface_under_the_pointer(app: &adw::Application) {
    let window = cut_window(app);
    settle();
    let gesture = ui::selection_gesture().expect("the page wired a drag gesture");
    let bands = cut_select::PLACEHOLDER_BANDS;
    // (label, press y, expected surface, expected scope)
    let cases: [(&str, f64, Surface, Scope); 2] = [
        (
            "ruler",
            4.0,
            Surface::Ruler,
            Scope::Footage {
                row: cut_select::ANY_ROW,
            },
        ),
        (
            "picture row 0",
            bands.first_picture + bands.row_height / 2.0,
            Surface::PictureRow(0),
            Scope::Footage { row: 0 },
        ),
        // `Lane` is not reachable here: on the placeholder geometry every y below row 0 falls in FxLane.
    ];
    for (label, press_y, want_surface, want_scope) in cases {
        ui::clear_selection(&window);
        assert!(ui::selection().is_none(), "{label}: start cleared");

        // The handler reads drag-begin's y once to decide the scope; drag-update's x becomes the band's end.
        gesture.emit_by_name::<()>("drag-begin", &[&0.0f64, &press_y]);
        gesture.emit_by_name::<()>("drag-update", &[&120.0f64, &press_y]);

        assert_eq!(
            ui::pressed_surface(),
            Some(want_surface),
            "{label}: the press remembered the ground it started on"
        );
        let band = ui::selection().unwrap_or_else(|| panic!("{label}: the drag drew no band"));
        assert_eq!(
            band.scope, want_scope,
            "{label}: the band's scope matches the ground under the pointer"
        );
        let readout = ui::selection_readout(&window)
            .expect("readout present")
            .text()
            .to_string();
        assert!(
            readout.starts_with(cut_select::READOUT_PREFIX),
            "{label}: readout keeps the prefix: {readout}"
        );
        assert_ne!(
            readout,
            cut_select::READOUT_NONE,
            "{label}: a live band shows live seconds, not the empty text"
        );
    }
    window.close();
}

/// F2.6 S1: a press inside the effects-lane band puts the held effect down and leaves the band untouched.
fn check_a_press_on_the_effects_lane_puts_a_held_effect_down(app: &adw::Application) {
    let window = cut_window(app);
    settle();
    let gesture = ui::selection_gesture().expect("the page wired a drag gesture");
    let bands = cut_select::PLACEHOLDER_BANDS;

    gesture.emit_by_name::<()>("drag-begin", &[&0.0f64, &4.0]);
    gesture.emit_by_name::<()>("drag-update", &[&96.0f64, &4.0]);
    let before = ui::selection().expect("a band exists before the fx press");
    let before_scope = before.scope.clone();

    let held = naivepost::cut::Fx {
        kind: "zoom".to_string(),
        t: 12.5,
        ..Default::default()
    };
    ui::set_held_effect(Some(held.clone()));
    assert_eq!(
        ui::cut_hand::held_effect(),
        Some(held),
        "the seam put the effect in hand"
    );

    let fx_y = bands.fx.0 + (bands.fx.1 - bands.fx.0) / 2.0;
    gesture.emit_by_name::<()>("drag-begin", &[&0.0f64, &fx_y]);
    gesture.emit_by_name::<()>("drag-update", &[&140.0f64, &fx_y]);

    assert_eq!(
        ui::pressed_surface(),
        Some(Surface::FxLane),
        "the press landed on the effects lane"
    );
    assert_eq!(
        ui::cut_hand::held_effect(),
        None,
        "the lane released the held effect -- that is all it does"
    );
    let after = ui::selection().expect("the earlier band survived the fx press");
    assert_eq!(
        (after.start, after.end, after.scope.clone()),
        (before.start, before.end, before_scope.clone()),
        "the fx press changed nothing about the selection -- it refuses a selection"
    );
    gesture.emit_by_name::<()>("drag-begin", &[&0.0f64, &fx_y]);
    gesture.emit_by_name::<()>("drag-update", &[&180.0f64, &fx_y]);
    assert_eq!(ui::cut_hand::held_effect(), None, "still nothing in hand");
    let again = ui::selection().expect("band still there");
    assert_eq!(
        (again.start, again.end, again.scope),
        (before.start, before.end, before_scope),
        "an empty-hand fx press leaves the selection exactly where it was"
    );
    window.close();
}
