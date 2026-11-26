//! §05-cut#1-screen — the scrollbar under both bands: hidden while the session fits, shown past the fit, and
//! scrolling moves the view without moving anything on the timeline.

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut;
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, seg, settle};

static RAN_HIDDEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_DRAG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const BAR: &str = "track-scrollbar";

/// A window on the Cut page with its own cwd root; the previous window is released first, since a closed GTK
/// window keeps its bar and a name lookup would reach it.
fn cut_page_taped(
    app: &adw::Application,
    tape: &[naivepost::timeline::Recording],
    seeded: &cut::Cut,
) -> adw::ApplicationWindow {
    release_last_window();
    let root = std::env::temp_dir().join(format!("cut-scroll-w-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp root");
    std::env::set_current_dir(&root).expect("cwd pinned away from rust/");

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
        .emit_clicked();
    assert_eq!(ui::state(&window).page, Page::Cut);
    // The tape first: the view's length comes from it, so the other order sizes the frame against the last session.
    ui::set_session_recordings(tape);
    ui::seed_review_cut(seeded);
    settle();
    window
}

fn three_scenes() -> cut::Cut {
    cut::Cut {
        segs: vec![seg(0.0, 30.0), seg(30.0, 60.0), seg(70.0, 90.0)],
        ..Default::default()
    }
}

/// 36 s: even the placeholder band's 450 px view holds it at the opening 4 px/s.
fn short_tape() -> Vec<naivepost::timeline::Recording> {
    vec![naivepost::timeline::Recording {
        base: "session.mkv".into(),
        start: 0.0,
        end: 36.0,
    }]
}

/// Three hours: no view fits 10800 s at any zoom down to the floor.
fn long_tape() -> Vec<naivepost::timeline::Recording> {
    vec![naivepost::timeline::Recording {
        base: "marathon.mkv".into(),
        start: 0.0,
        end: 10800.0,
    }]
}

fn bar(window: &adw::ApplicationWindow) -> gtk::Scrollbar {
    common::find_named(window, BAR)
        .and_then(|widget| widget.downcast::<gtk::Scrollbar>().ok())
        .expect("the Cut page builds its bands with a horizontal bar under them")
}

fn extents(window: &adw::ApplicationWindow) -> (f64, f64) {
    let surface = ui::cut_view::surface_width(window);
    ui::cut_view::extents(surface)
}

/// `fits` is the same predicate `paint_scrollbar` hides the bar with.
fn check_the_bar_is_hidden_while_everything_fits(app: &adw::Application) {
    let window = cut_page_taped(app, &short_tape(), &three_scenes());
    let (total, view) = extents(&window);
    assert!(
        ui::cut_view::fits(total, view),
        "a {total} px tape in a {view} px view fits: the bar stays hidden"
    );
    assert!(
        naivepost::ui::cut_view::fits(total, view),
        "the driver agrees: no bar needed"
    );
    let bar = bar(&window);
    assert!(
        !bar.is_visible(),
        "the bar is hidden while the session fits"
    );
    RAN_HIDDEN.store(true, std::sync::atomic::Ordering::SeqCst);
}

fn check_the_bar_appears_when_the_session_stops_fitting(app: &adw::Application) {
    let window = cut_page_taped(app, &long_tape(), &three_scenes());
    let (total, view) = extents(&window);
    assert!(
        !ui::cut_view::fits(total, view),
        "{total} px of tape will not fit a {view} px view at any zoom"
    );
    assert!(
        !naivepost::ui::cut_view::fits(total, view),
        "{total} px of tape in a {view} px view needs a bar"
    );
    let zoom_in = common::find_named(&window, "zoom-in-button")
        .expect("the transport row carries a zoom + button");
    for _ in 0..3 {
        zoom_in.emit_by_name::<()>("clicked", &[]);
        settle();
        let (total, view) = extents(&window);
        assert!(
            !naivepost::ui::cut_view::fits(total, view),
            "a deeper zoom never hides the bar"
        );
    }
    let bar = bar(&window);
    assert!(
        bar.is_visible(),
        "the bar showed itself when the session outgrew the view"
    );
    let adj = bar.adjustment();
    assert!(
        adj.upper() > adj.page_size(),
        "{adj:?} should have room left to scroll"
    );
    // Inventory §B: "upper=totalW, page=viewW, step viewW/8".
    let (total, view) = extents(&window);
    assert!(
        (adj.page_size() - view).abs() < 1.0 && (adj.upper() - total.max(view)).abs() < 1.0,
        "the thumb is the view's share: page {} of {} against view {view} of {total}",
        adj.page_size(),
        adj.upper()
    );
    // A repaint must re-state the one adjustment the scroll handler listens on, not replace it.
    let held = bar.adjustment();
    ui::cut_view::refresh_page_scrollbar(&window);
    assert_eq!(
        bar.adjustment(),
        held,
        "a repaint keeps the bar's adjustment"
    );
    let before = ui::cut_view::origin();
    held.set_value(before + 200.0);
    settle();
    assert!(
        (ui::cut_view::origin() - (before + 200.0)).abs() < 1.0,
        "moving the thumb scrolls the band: origin {before} -> {}",
        ui::cut_view::origin()
    );
    let bar_px = ui::cut_view::gear_px_for_test();
    if let Some(per_px) = ui::cut_view::drag_gear(total, view, bar_px) {
        assert!(
            (view / per_px - naivepost::ui::cut_view::DRAG_PER_SCREENFUL_PX).abs() <= 1.0,
            "a geared drag crosses one screenful in {} px, not {}",
            view / per_px,
            naivepost::ui::cut_view::DRAG_PER_SCREENFUL_PX
        );
    }
    RAN_SHOWN.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// S4/S5: the bar changes what you are looking at, never the selection or the red line.
fn check_a_drag_scrolls_and_holds_the_selection(app: &adw::Application) {
    let window = cut_page_taped(app, &long_tape(), &three_scenes());
    let band = ui::draw_selection(
        &window,
        naivepost::cut_select::Surface::PictureRow(0),
        None,
        10.0,
        40.0,
    )
    .expect("a drag on a picture row selects that row's footage");
    let before = ui::selection().expect("the band is on the page");
    assert_eq!(before.start, band.start);

    let (total, view) = extents(&window);
    let from = ui::cut_view::origin();
    // The same door the wheel and a drag anywhere use.
    let moved = ui::cut_view::scroll_by(total, view, 120.0);
    assert!(
        moved > from,
        "a scroll asks for a positive offset: {from} -> {moved}"
    );
    assert!(
        moved <= (total - view).max(0.0) + 0.01,
        "and never past the end of the tape: {moved} of {}",
        total - view
    );
    settle();

    let after = ui::selection().expect("the selection survives the scroll");
    assert_eq!(
        (after.start, after.end),
        (before.start, before.end),
        "a scroll must not move the selection"
    );
    // `follow_playhead` moves the view to the line, never the other way round.
    let before_line = ui::line_position();
    ui::cut_view::follow_playhead(&window, 20.0);
    settle();
    assert_eq!(
        ui::line_position(),
        before_line,
        "following the line scrolls the view, it does not move the line"
    );
    RAN_DRAG.store(true, std::sync::atomic::Ordering::SeqCst);
}

fn round() {
    common::one_app_round(|app| {
        println!("CHECK 1 hidden while everything fits");
        check_the_bar_is_hidden_while_everything_fits(app);
        println!("CHECK 2 shown once the session outgrows the view");
        check_the_bar_appears_when_the_session_stops_fitting(app);
        println!("CHECK 3 a drag scrolls the view and holds the selection");
        check_a_drag_scrolls_and_holds_the_selection(app);
    });
}

#[test]
fn sec_05_cut_1_screen_widgets_the_scrollbar_shows_only_when_it_is_needed() {
    round();
    for (flag, what) in [
        (&RAN_HIDDEN, "the hidden-while-it-fits check"),
        (&RAN_SHOWN, "the shown-when-it-does-not check"),
        (&RAN_DRAG, "the drag-scrolls check"),
    ] {
        assert!(
            flag.load(std::sync::atomic::Ordering::SeqCst),
            "{what} never ran"
        );
    }
}
