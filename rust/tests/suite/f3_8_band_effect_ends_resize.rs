// F3.8 S2 on the PAINTED band (2026-11-20): the two ends of an effect's bar on the band's effects lane resize it, as
// they do on its bar under the preview. The user's full-frame ▨ Image (an opaque screenshot over 13:39–13:48) showed
// a bar on the band whose ends could not be dragged. An effect does not touch the scenes: the bar runs over a section
// boundary, and the sections stay exactly as they were. One ↶ takes one drag back; a press on an end opens no form.
// Driven through the band's real controllers (motion for the pointer's shape, the left drag gesture).
//
// One application, one `connect_activate`, exactly one `#[test]`: these checks mutate process-shared GTK state.
use adw::prelude::*;
use gtk4 as gtk;

use naivepost::cut::{Cut, Seg};
use naivepost::ui;
use naivepost::ui::cut_band_marks::{self as marks, Mark, Placed};

use crate::common;
use common::{click, cut_page_unpainted as cut_page, settle, status_text, widget};

/// Two sections, a boundary at 25 s.
fn footage() -> Cut {
    Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 25.0,
                cam: 0,
                ..Default::default()
            },
            Seg {
                s: 25.0,
                e: 60.0,
                cam: 0,
                split: true,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// An opaque PNG (every pixel's alpha 255), as a screenshot is.
fn opaque_png(dir: &std::path::Path) -> std::path::PathBuf {
    let surface =
        gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 64, 32).expect("surface");
    {
        let cr = gtk::cairo::Context::new(&surface).expect("context");
        cr.set_source_rgba(0.2, 0.4, 0.8, 1.0);
        cr.paint().expect("paint");
    }
    let path = dir.join("screenshot.png");
    let mut file = std::fs::File::create(&path).expect("png file");
    surface.write_to_png(&mut file).expect("png written");
    path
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
        .unwrap_or_else(|| panic!("no image bar on the band: {:?}", marks::placed_on()))
}

/// The left button pressed at band `(x, y)`, moved `dx`, let go.
fn drag(x: f64, y: f64, dx: f64) {
    let gesture = ui::band_left_gesture_for_test().expect("the band's left drag");
    gesture.emit_by_name::<()>("drag-begin", &[&x, &y]);
    settle();
    gesture.emit_by_name::<()>("drag-update", &[&(dx / 2.0), &0.0f64]);
    settle();
    gesture.emit_by_name::<()>("drag-update", &[&dx, &0.0f64]);
    settle();
    gesture.emit_by_name::<()>("drag-end", &[&dx, &0.0f64]);
    settle();
}

fn near(a: f64, b: f64, slack: f64) -> bool {
    (a - b).abs() <= slack
}

fn round(app: &adw::Application) {
    let dir = std::env::temp_dir().join(format!("np-band-fx-ends-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");

    let window = cut_page(app, &footage());
    // Zoom in until the 4 s image is a bar with room for its grips.
    for _ in 0..8 {
        if ui::cut_view::band_scene_for().pps * 4.0 >= 80.0 {
            break;
        }
        ui::press_zoom(&window, true);
        settle();
    }
    let shot = opaque_png(&dir);
    ui::note_place(true);
    ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 20.0 });
    let _ = ui::insert_chosen_with_length(&window, &shot, 20.0, None);
    settle();
    click(&window, "cut-form-close");
    let placed = cut_now();
    assert_eq!(
        placed.fx.len(),
        1,
        "the still is one ▨ Image: {:?}",
        placed.fx
    );
    assert!(placed.fx[0].fill, "an opaque still fills the frame");
    assert_eq!(placed.segs, footage().segs, "and cuts no scene");
    assert!(near(placed.fx[0].t, 20.0, 1e-6) && near(placed.fx[0].dur, 4.0, 1e-6));

    let pps = ui::cut_view::band_scene_for().pps;
    let image = bar(&window);
    let (x, y, w, h) = image.rect.expect("a bar is a box");
    assert!(w >= 30.0, "zoomed in, the bar has room for grips: {w} px");
    let mid = y + h / 2.0;

    // The pointer says what a press does: the ends resize, the middle is a click.
    assert_eq!(
        ui::band_cursor_at(x + w - 2.0, mid),
        Some("col-resize"),
        "its end"
    );
    assert_eq!(
        ui::band_cursor_at(x + 2.0, mid),
        Some("col-resize"),
        "its start"
    );
    assert_eq!(
        ui::band_cursor_at(x + w / 2.0, mid),
        Some("pointer"),
        "its middle"
    );

    // The end dragged 6 s to the right, a press 2 px inside the bar: the end moves by what the hand moved, no jump.
    drag(x + w - 2.0, mid, 6.0 * pps);
    let wider = cut_now();
    let slack = 1.5 / pps;
    assert!(
        near(wider.fx[0].t, 20.0, 1e-6) && near(wider.fx[0].dur, 10.0, slack),
        "the start holds, the end moved 6 s: {:?}",
        wider.fx[0]
    );
    assert_eq!(
        wider.segs,
        footage().segs,
        "over the section boundary at 25 s, and no section is made or cut"
    );
    assert_eq!(
        status_text(&window),
        "Image resized \u{2014} \u{21b6} Undo takes it back"
    );
    assert!(
        !widget(&window, "svg-form-Cut").is_visible(),
        "a press on an end opens no form"
    );

    // The start dragged 8 s to the left: the end holds.
    let image = bar(&window);
    let (x, _, _, _) = image.rect.expect("a bar is a box");
    drag(x + 1.0, mid, -8.0 * pps);
    let longer = cut_now();
    assert!(
        near(longer.fx[0].t, 12.0, slack) && near(longer.fx[0].t + longer.fx[0].dur, 30.0, slack),
        "the start moved 8 s, the end stayed at 30 s: {:?}",
        longer.fx[0]
    );
    assert_eq!(longer.segs, footage().segs);

    // One ↶ per drag.
    ui::press_undo(&window);
    settle();
    assert_eq!(cut_now().fx, wider.fx, "one ↶ takes the start drag back");
    ui::press_undo(&window);
    settle();
    assert_eq!(cut_now().fx, placed.fx, "a second ↶ the end drag");

    // Snapping (2026-11-20): an end let go within 8 px of a scene border lands ON it.
    let (x, _, w, _) = bar(&window).rect.expect("a bar is a box");
    drag(x + w - 2.0, mid, 1.0 * pps - 3.0);
    assert_eq!(
        cut_now().fx[0].t + cut_now().fx[0].dur,
        25.0,
        "the end snapped onto the section border at 25 s: {:?}",
        cut_now().fx[0]
    );
    // … and within 8 px of the marked selection's edge, onto that edge.
    ui::draw_selection(
        &window,
        naivepost::cut_select::Surface::PictureRow(0),
        None,
        40.0,
        50.0,
    );
    settle();
    let (x, _, w, _) = bar(&window).rect.expect("a bar is a box");
    drag(x + w - 2.0, mid, 15.0 * pps - 3.0);
    assert_eq!(
        cut_now().fx[0].t + cut_now().fx[0].dur,
        40.0,
        "the end snapped onto the selection's start: {:?}",
        cut_now().fx[0]
    );
    // A bar moved by its middle lands its start on the selection's end the same way.
    let (x, _, _, _) = bar(&window).rect.expect("a bar is a box");
    drag(x + 30.0, mid, 30.0 * pps - 3.0);
    assert_eq!(
        cut_now().fx[0].t,
        50.0,
        "the moved bar's start snapped onto the selection's end: {:?}",
        cut_now().fx[0]
    );
    assert_eq!(cut_now().fx[0].dur, 20.0, "a move keeps the length");
    ui::clear_selection(&window);
    for _ in 0..3 {
        ui::press_undo(&window);
        settle();
    }
    assert_eq!(cut_now().fx, placed.fx, "three ↶ for three drags");
    ui::set_held_effect(None);
    settle();

    // A start dragged past its end stops at the shortest bar an effect may be.
    let image = bar(&window);
    let (x, _, _, _) = image.rect.expect("a bar is a box");
    drag(x + 1.0, mid, 30.0 * pps);
    let short = cut_now();
    assert!(
        near(short.fx[0].t + short.fx[0].dur, 24.0, 1e-6)
            && near(short.fx[0].dur, naivepost::fx_lane::MIN_BAND_SECONDS, 1e-6),
        "the end holds, the bar keeps its least length: {:?}",
        short.fx[0]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f3_8_an_effect_bar_on_the_band_is_resized_by_its_ends() {
    common::pin_private_cwd();
    common::one_app_round(round);
}
