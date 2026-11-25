//! §05-cut §6 "pixel reaches (6, 8, 10, 12 px)": the 10 px reach for a selection end on the pictures
//! (inventory/cut.md §I), read by every press through `cut_select::grip_px` and by the painted band's own drag.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::{fixture_dir, settle};
use naivepost::cut::{Cut, Seg};
use naivepost::cut_select::{self, Part, Scope, Surface};
use naivepost::shell::Page;
use naivepost::ui;
use naivepost::ui::cut_select_press::Geometry;

static RAN_ROWS: AtomicBool = AtomicBool::new(false);
static RAN_REACH: AtomicBool = AtomicBool::new(false);
static RAN_WIRE: AtomicBool = AtomicBool::new(false);

fn row(id: &str) -> crate::common::params::Param {
    crate::common::params::cut()
        .into_iter()
        .find(|param| param.id == id)
        .unwrap_or_else(|| panic!("{id} is one of §6's pixel reaches and so must be catalogued"))
}

/// A cut with one row of footage to press on.
fn one_cam_cut() -> Cut {
    Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 70.0,
            cam: 0,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// §6's four pixel reaches, each with its value and the module whose constant holds it.
fn check_the_four_pixel_reaches_are_all_catalogued() {
    let expected: [(&str, f64, &str); 4] = [
        ("layout.edgeGrabPx", 6.0, "cut_trim::EDGE_GRAB_PX"),
        ("layout.snapPx", 8.0, "cut_select::SNAP_PX"),
        ("layout.picGripPx", 10.0, "cut_select::PIC_GRIP_PX"),
        ("layout.lineReachPx", 12.0, "cut_line::EDGE_REACH_PX"),
    ];
    for (id, value, home) in expected {
        let listed = row(id);
        let spelled: f64 = listed
            .spelled
            .parse()
            .unwrap_or_else(|_| panic!("{id} spells a number, got {:?}", listed.spelled));
        assert_eq!(spelled, value, "{id} carries §6's number");
        assert_eq!(listed.from, home, "{id} names the constant its rule reads");
    }
    assert_eq!(naivepost::cut_select::PIC_GRIP_PX, 10.0);
    assert_eq!(naivepost::cut_select::GRIP_PX, 6.0);
    RAN_ROWS.store(true, Ordering::SeqCst);
}

fn check_a_picture_grab_reaches_10_px_where_the_band_reaches_6() {
    let (from_px, to_px) = (100.0, 400.0);
    // 8 px inside the left end: a hand on the PICTURES finds it, a hand in the selection band does not.
    assert_eq!(
        cut_select::part_at_reach(108.0, from_px, to_px, cut_select::PIC_GRIP_PX),
        Part::Start,
        "8 px off an end grabs it on a picture row (§I's 10 px)"
    );
    assert_eq!(
        cut_select::part_at_reach(108.0, from_px, to_px, cut_select::GRIP_PX),
        Part::Middle,
        "and misses it at the band's 6 px, where the middle takes the press instead"
    );
    // Presses from inside the band: a point outside is `Outside` at any reach.
    assert_eq!(
        cut_select::part_at_reach(105.0, from_px, to_px, cut_select::PIC_GRIP_PX),
        Part::Start
    );
    assert_eq!(
        cut_select::part_at_reach(105.0, from_px, to_px, cut_select::GRIP_PX),
        Part::Start
    );
    assert_eq!(
        cut_select::part_at_reach(112.0, from_px, to_px, cut_select::PIC_GRIP_PX),
        Part::Middle
    );
    assert_eq!(
        cut_select::part_at_reach(112.0, from_px, to_px, cut_select::GRIP_PX),
        Part::Middle
    );
    // From inside the right end: 6 px off is within both reaches (inclusive), so the split sits at 8 px too.
    assert_eq!(
        cut_select::part_at_reach(394.0, from_px, to_px, cut_select::PIC_GRIP_PX),
        Part::End
    );
    assert_eq!(
        cut_select::part_at_reach(394.0, from_px, to_px, cut_select::GRIP_PX),
        Part::End
    );
    assert_eq!(
        cut_select::part_at_reach(392.0, from_px, to_px, cut_select::PIC_GRIP_PX),
        Part::End,
        "8 px off the right end is an end grab for the picture hand"
    );
    assert_eq!(
        cut_select::part_at_reach(392.0, from_px, to_px, cut_select::GRIP_PX),
        Part::Middle,
        "and still the middle for the band hand"
    );
    // A press just past an end is still an end grab (`px >= from_px`), so the counter-case is well outside.
    assert_eq!(
        cut_select::part_at_reach(to_px + 20.0, from_px, to_px, cut_select::PIC_GRIP_PX),
        Part::Outside,
        "20 px past the drawn end is beyond even the wide grip"
    );
    assert_eq!(
        cut_select::part_at_reach(to_px + 20.0, from_px, to_px, cut_select::GRIP_PX),
        Part::Outside
    );

    assert_eq!(
        cut_select::grip_px(Surface::PictureRow(0)),
        10.0,
        "a picture row reaches 10 px"
    );
    assert_eq!(
        cut_select::grip_px(Surface::PictureRow(3)),
        10.0,
        "whichever row it is"
    );
    assert_eq!(
        cut_select::grip_px(Surface::SelectionBand),
        6.0,
        "the selection band stays at 6"
    );
    // Spec leaves it open: the wave strip keeps the narrow grip, since F2.6's band is drawn and aimed at there.
    assert_eq!(
        cut_select::grip_px(Surface::WaveStrip),
        6.0,
        "the wave strip is aimed at, not through"
    );
    assert_eq!(cut_select::grip_px(Surface::Ruler), 6.0);
    assert_eq!(cut_select::grip_px(Surface::BelowRows), 6.0);
    assert_eq!(cut_select::grip_px(Surface::FxLane), 6.0);

    // A band narrower than two grips answers an end: resizing is what the hand was aiming at.
    assert_eq!(
        cut_select::part_at_reach(105.0, 100.0, 108.0, cut_select::PIC_GRIP_PX),
        Part::Start,
        "inside a 8 px-wide band at the wide grip: an end, not the middle"
    );
    // `part_at` (no reach given) is still the narrow rule.
    assert_eq!(
        cut_select::part_at_reach(108.0, from_px, to_px, cut_select::GRIP_PX),
        Part::Middle,
        "part_at kept its 6 px meaning"
    );
    RAN_REACH.store(true, Ordering::SeqCst);
}

/// The wire: the band's own drag grabs a picture-row end 8 px off; the same offset in the selection band does not.
fn widget_check(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    settle();
    ui::seed_review_cut(&one_cam_cut());
    let gesture =
        ui::band_selection_gesture_for_test().expect("the painted band carries a selection drag");
    let geo = Geometry::of();
    println!(
        "GRIP pps={} origin={} first_picture={} row_height={} wave={} rows={}",
        geo.pps,
        geo.origin,
        geo.bands.first_picture,
        geo.bands.row_height,
        geo.bands.wave_height,
        geo.row_count
    );
    assert!(
        geo.pps > 0.0 && geo.row_count > 0,
        "the band is drawn with real rows to press on"
    );
    let row_y = geo.bands.first_picture + geo.bands.row_height / 2.0;
    // GTK's drag signals carry the offset from the press after `drag-begin`.
    let travel = geo.px_of(40.0) - geo.px_of(10.0);
    gesture.emit_by_name::<()>("drag-begin", &[&geo.px_of(10.0), &row_y]);
    gesture.emit_by_name::<()>("drag-update", &[&travel, &0.0f64]);
    gesture.emit_by_name::<()>("drag-end", &[&travel, &0.0f64]);
    settle();
    let laid = ui::selection().expect("the drag drew a band");
    println!("GRIP laid = {}..{}", laid.start, laid.end);

    // 8 px inside the drawn end on the picture row is the end at §I's 10 px: it resizes and leaves the start.
    let end_px = geo.px_of(laid.end);
    let before_start = laid.start;
    gesture.emit_by_name::<()>("drag-begin", &[&(end_px - 8.0), &row_y]);
    gesture.emit_by_name::<()>("drag-update", &[&(-6.0 * geo.pps), &0.0f64]);
    settle();
    let resized = ui::selection().expect("the band is still there after the end grab");
    println!(
        "GRIP resized = {}..{} (was {}..{})",
        resized.start, resized.end, laid.start, laid.end
    );
    assert!(
        (resized.start - before_start).abs() < 0.5,
        "an end grab 8 px in resizes the band rather than sliding it: start {before_start} -> {}",
        resized.start
    );
    assert!(
        resized.end < laid.end,
        "and the end came inward: {} -> {}",
        laid.end,
        resized.end
    );
    assert!(
        matches!(resized.scope, Scope::Footage { .. }),
        "the band stayed scoped to the footage it was drawn on: {:?}",
        resized.scope
    );

    // The same 8 px on the selection band's y is outside an end (narrow grip), so the page draws a new band. Kept
    // under 32 px wide, or §1's ✕ (badge 27) would sit where the press lands.
    ui::clear_selection(&window);
    let travel = geo.px_of(17.0) - geo.px_of(10.0);
    gesture.emit_by_name::<()>("drag-begin", &[&geo.px_of(10.0), &row_y]);
    gesture.emit_by_name::<()>("drag-update", &[&travel, &0.0f64]);
    gesture.emit_by_name::<()>("drag-end", &[&travel, &0.0f64]);
    settle();
    let again = ui::selection().expect("a second band laid down");
    let sel_y = (geo.bands.selection.0 + geo.bands.selection.1) / 2.0;
    let right_edge = geo.px_of(again.end);
    gesture.emit_by_name::<()>("drag-begin", &[&(right_edge - 8.0), &sel_y]);
    gesture.emit_by_name::<()>("drag-update", &[&(3.0 * geo.pps), &0.0f64]);
    settle();
    let redrawn = ui::selection().expect("the press left a band on screen");
    println!(
        "GRIP selection-band press: band {}..{} -> {}..{} (press x {})",
        again.start,
        again.end,
        redrawn.start,
        redrawn.end,
        right_edge - 8.0
    );
    assert!(
            redrawn.start > again.start + 1.0 && redrawn.end > again.end,
            "at the band's 6 px grip an 8 px-in press is NOT an end grab: the page drew a new band \n             {redrawn:?} instead of resizing {again:?}"
        );
    RAN_WIRE.store(true, Ordering::SeqCst);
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
                    "rows",
                    check_the_four_pixel_reaches_are_all_catalogued as fn(),
                ),
                (
                    "reach",
                    check_a_picture_grab_reaches_10_px_where_the_band_reaches_6,
                ),
            ] {
                if let Err(panic) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(check)) {
                    let why = panic
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_else(|| "a non-string panic".to_string());
                    log.lock().unwrap().push(format!("{name}: {why}"));
                }
            }
            if let Err(panic) =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| widget_check(app)))
            {
                let why = panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_else(|| "a non-string panic".to_string());
                log.lock().unwrap().push(format!("wire: {why}"));
            }
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
    let failed = failures.lock().unwrap().clone();
    assert!(
        failed.is_empty(),
        "pixel-reach checks failed -> {}",
        failed.join(" // ")
    );
    for (name, ran) in [
        ("rows", RAN_ROWS.load(Ordering::SeqCst)),
        ("reach", RAN_REACH.load(Ordering::SeqCst)),
        ("wire", RAN_WIRE.load(Ordering::SeqCst)),
    ] {
        assert!(ran, "the {name} check never ran");
    }
}

#[test]
fn sec_05_cut_6_parameters_used_s6_the_four_pixel_reaches_are_all_catalogued() {
    common::pin_private_cwd();
    round();
}
