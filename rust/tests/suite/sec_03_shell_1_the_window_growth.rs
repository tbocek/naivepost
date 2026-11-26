//! §03-shell §1, above the minimum: the layout grows with the window and no part has a fixed pixel size. The same
//! window is allocated at the minimum and well above it, and every number is read off a drawn box.

use adw::prelude::*;
use gtk4 as gtk;
use std::sync::atomic::{AtomicBool, Ordering};

use naivepost::shell;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, wait_until};

static RAN_GROWTH: AtomicBool = AtomicBool::new(false);

/// Past §1's minimum on both axes, so a part that reacts to one axis only cannot hide behind the other.
const BIG_W: i32 = 1900;
const BIG_H: i32 = 1500;

/// A Cut-page window whose session has footage, built at §1's minimum and laid out.
fn cut_window(app: &adw::Application) -> adw::ApplicationWindow {
    release_last_window();
    let root = std::env::temp_dir().join(format!("naivepost-sec03grow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch root");
    std::env::set_current_dir(&root).expect("cwd pinned to the scratch root");
    let session = naivepost::startup::session_dir(&root);
    let mut seed = naivepost::project::load(&fixture_dir()).expect("the snapshot fixture loads");
    seed.sources
        .iter_mut()
        .for_each(|source| source.footage = true);
    std::fs::create_dir_all(&session).expect("session folder");
    naivepost::project::save(&seed, &session).expect("the session is a real project on disk");

    let window = ui::build_window(app, &seed, "Cut");
    window.set_default_size(shell::WINDOW_MIN_W, shell::WINDOW_MIN_H);
    hold_last_window(window.clone());
    lay_out(&window, shell::WINDOW_MIN_W, shell::WINDOW_MIN_H);
    common::wait_for_stable_layout(&window);
    window
}

/// Grow the window to `w`×`h` and wait until it is that big.
fn lay_out(window: &adw::ApplicationWindow, w: i32, h: i32) {
    window.present();
    window.set_size_request(w, h);
    common::wait_for_stable_layout(window);
    let surface = window.surface().expect("a presented window has a surface");
    assert_eq!(
        (surface.width(), surface.height()),
        (w, h),
        "the window took its {w}x{h} size"
    );
}

fn divider(window: &adw::ApplicationWindow) -> gtk::Paned {
    ui::find_source_widget(window, "main-divider")
        .expect("§1: page and bottom bar are two halves of a divider")
        .downcast()
        .expect("the divider is a gtk::Paned")
}

/// Where a named widget was drawn; a missing box is itself a failure.
fn drawn(window: &adw::ApplicationWindow, named: &str) -> (f64, f64, f64, f64) {
    ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), named)
        .unwrap_or_else(|| panic!("{named} has no drawn box"))
}

/// §1: "the video preview scales to the room it is given" and "the timeline's lanes share the height that is
/// left": a panel pinned to a pixel size would report the same height at both allocations.
fn check_the_preview_grows_with_the_room(app: &adw::Application) {
    let window = cut_window(app);
    let (_, _, _, small_h) = drawn(&window, "preview-panel");
    let handle_small = divider(&window).position();
    assert!(
        small_h >= ui::cut_page_layout::PREVIEW_FLOOR_H,
        "at the minimum the preview already stands at \u{a7}A's floor ({} px), not its {} px thumbnail shape: {small_h}",
        ui::cut_page_layout::PREVIEW_FLOOR_H,
        ui::window::PREVIEW_PANEL_H
    );

    lay_out(&window, BIG_W, BIG_H);
    let (_, _, big_w, big_h) = drawn(&window, "preview-panel");
    println!("GROWTH preview {BIG_W}x{BIG_H} window: panel {big_w}x{big_h} (was {small_h} tall at the minimum)");
    assert!(
        big_h > small_h,
        "\u{a7}1: above the minimum the preview takes the room it is given, but its drawn height did not grow: {small_h} -> {big_h}"
    );
    assert!(
        big_w > shell::WINDOW_MIN_W as f64 / 2.0,
        "and it keeps its share of the width too: {big_w} px"
    );
    // The window's own box, not the allocation asked for: under xvfb the headless WM reports a few px more.
    let (win_w, win_h) = (window.width() as f64, window.height() as f64);
    for name in ["preview-panel", "track-layers", "cut-bottom"] {
        let (x, y, w, h) = drawn(&window, name);
        assert!(
            w > 0.0 && h > 0.0 && x >= -0.5 && y >= -0.5 && x < win_w && y < win_h,
            "\u{a7}1: {name} lost its pixels when the window grew: ({x:.0},{y:.0},{w:.0},{h:.0}) in a \
             {win_w:.0}x{win_h:.0} px window",
        );
    }
    // Splits keep their proportions: the divider hands the extra height to the page half.
    let handle_big = divider(&window).position();
    println!("GROWTH divider position {handle_small} -> {handle_big} for {BIG_H} px of window");
    assert!(
        handle_big > handle_small,
        "\u{a7}1: the page half should grow with the window, but the divider stayed at {handle_small}: {handle_big}"
    );
    RAN_GROWTH.store(true, Ordering::SeqCst);
    window.close();
}

const MARGIN: f64 = naivepost::ui::margins::BAR_EDGE_PX as f64;

/// The collapsed band keeps its height however tall the window gets, and still ends §1's margin above the edge.
fn check_the_bottom_band_keeps_its_own_height(app: &adw::Application) {
    let window = cut_window(app);
    let (_, _, _, small_band) = drawn(&window, "bottom-bar");
    lay_out(&window, BIG_W, BIG_H);
    wait_until(
        "the collapsed band reached the window's bottom margin",
        || {
            let (_, ey, _, eh) = drawn(&window, "log-expander");
            (ey + eh + MARGIN - window.height() as f64).abs() <= 2.0
        },
    );
    let (ex, ey, _, eh) = drawn(&window, "log-expander");
    let (_, _, _, band_h) = drawn(&window, "bottom-bar");
    println!("BAND at {BIG_W}x{BIG_H}: expander y {ey} h {eh} x {ex}; bottom-bar {band_h} (was {small_band})");
    // Under xvfb the window's real bottom edge sits a little below its allocated box.
    let win_h = window.height() as f64;
    assert!(
        (ey + eh + MARGIN - win_h).abs() <= 2.0,
        "\u{a7}1: with the log collapsed there is no empty space under the band but its 12 px margin: it ends at {:.0}+{:.0} in a {win_h:.0} px window", ey + eh, eh
    );
    assert!(
        band_h - small_band <= 60.0,
        "\u{a7}1: the collapsed band keeps its own height instead of eating the page's extra room: {small_band} -> {band_h}"
    );
    window.close();
}

/// §1's one rule on every page: 12 px from the edges and dividers, one line for a divider, one button height.
fn check_every_page_keeps_the_same_margins(app: &adw::Application) {
    let (mut seed, session) = {
        release_last_window();
        let root = std::env::temp_dir().join(format!("naivepost-sec03edge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("scratch root");
        std::env::set_current_dir(&root).expect("cwd pinned to the scratch root");
        let session = naivepost::startup::session_dir(&root);
        let seed = naivepost::project::load(&fixture_dir()).expect("the snapshot fixture loads");
        std::fs::create_dir_all(&session).expect("session folder");
        (seed, session)
    };
    seed.sources
        .iter_mut()
        .for_each(|source| source.footage = true);
    naivepost::project::save(&seed, &session).expect("the session is a real project on disk");
    fn walk(widget: &gtk::Widget, seen: &mut Vec<gtk::Widget>) {
        seen.push(widget.clone());
        let kids = widget.observe_children();
        for index in 0..kids.n_items() {
            if let Some(child) = kids
                .item(index)
                .and_then(|c| c.downcast::<gtk::Widget>().ok())
            {
                walk(&child, seen);
            }
        }
    }
    for (page, top) in [
        ("Prepare", "prepare-split"),
        ("Cut", "cut-page-split"),
        ("Narrate", "narrate-left-split"),
        ("Produce", "produce-split"),
    ] {
        let window = ui::build_window(app, &seed, page);
        hold_last_window(window.clone());
        window.present();
        common::wait_for_stable_layout(&window);
        let (x, _, _, h) = drawn(&window, top);
        let (_, y, _, _) = drawn(&window, top);
        assert_eq!(
            x, 12.0,
            "{page}: the page keeps 12 px from the window's left edge"
        );
        let main = divider(&window);
        let (_, main_y, _, _) = drawn(&window, "main-divider");
        let foot = main_y + f64::from(main.position()) - (y + h);
        assert!(
            (foot - 12.0).abs() <= 1.0,
            "{page}: 12 px above the divider under the page, not {foot}"
        );
        let mut seen = Vec::new();
        walk(window.content().expect("content").upcast_ref(), &mut seen);
        for widget in seen.iter().filter(|w| w.is_mapped()) {
            let kind = widget.type_().name();
            if kind == "GtkPanedHandle" {
                assert_eq!(
                    widget.width().min(widget.height()),
                    1,
                    "{page}: a divider is one line"
                );
            }
            if kind == "GtkButton"
                && widget.height() > 0
                && widget.ancestor(adw::HeaderBar::static_type()).is_none()
                && widget.widget_name() != "preview-picture-button"
            {
                // The drawn box, not `height()`: that one leaves out the padding, so a 34 px icon button reads 24.
                let drawn_h = widget
                    .compute_bounds(widget)
                    .expect("a mapped button has bounds")
                    .height();
                assert_eq!(
                    drawn_h,
                    34.0,
                    "{page}: {} is one height",
                    widget.widget_name()
                );
            }
        }
        let plate = match page {
            "Cut" => Some("preview-picture-button"),
            "Narrate" => Some("narrate-video"),
            _ => None,
        };
        if let Some(name) = plate {
            let widget = common::find_named(&window, name).expect("the video preview");
            assert!(
                widget.has_css_class("video-plate"),
                "{page}: {name} stands on the one video plate"
            );
        }
        let log: gtk::Expander = ui::find_source_widget(&window, "log-expander")
            .expect("the log expander")
            .downcast()
            .expect("an expander");
        log.set_expanded(true);
        common::wait_for_stable_layout(&window);
        let (_, bar_y, _, bar_h) = drawn(&window, "bottom-bar");
        assert!(
            bar_y + bar_h <= f64::from(window.height()),
            "{page}: the bottom bar ends at {} in a {} px window",
            bar_y + bar_h,
            window.height()
        );
        log.set_expanded(false);
        common::wait_for_stable_layout(&window);
        if page == "Cut" {
            let cut_split: gtk::Paned = ui::find_source_widget(&window, "cut-page-split")
                .expect("the top/bottom divider")
                .downcast()
                .expect("a paned");
            let (_, split_y, _, _) = drawn(&window, "cut-page-split");
            let (_, toolbar_y, _, _) = drawn(&window, "cut-toolbar");
            let under = toolbar_y - (split_y + f64::from(cut_split.position()));
            assert!(
                (under - 13.0).abs() <= 1.0,
                "the toolbar sits 12 px under the line: {under}"
            );
            // The openings are not minimums: the handle goes left of the preview's 660 px opening.
            let top: gtk::Paned = ui::find_source_widget(&window, "cut-top")
                .expect("the left/right divider")
                .downcast()
                .expect("a paned");
            top.set_position(300);
            common::wait_for_stable_layout(&window);
            assert!(
                top.position() <= 300,
                "the preview gets smaller: {}",
                top.position()
            );
            let (_, tape_y, _, tape_h) = drawn(&window, "track-layers");
            let (_, bottom_y, _, bottom_h) = drawn(&window, "cut-bottom");
            assert!(
                bottom_y + bottom_h - (tape_y + tape_h) <= 40.0,
                "under the tape only the scrollbar's room: {} px",
                bottom_y + bottom_h - (tape_y + tape_h)
            );
        }
        window.close();
        common::settle();
    }
}

/// The grip above the sound strip: offered at the line only, a drag sizes the band, and the status says the height.
fn check_the_sound_strip_grip_sizes_the_strip(app: &adw::Application) {
    use naivepost::ui::{cut_tracks, cut_view, window};
    release_last_window();
    let root = std::env::temp_dir().join(format!("naivepost-sec03wave-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch root");
    std::env::set_current_dir(&root).expect("cwd pinned to the scratch root");
    let session = naivepost::startup::session_dir(&root);
    let mut seed = naivepost::project::load(&fixture_dir()).expect("the snapshot fixture loads");
    seed.sources
        .iter_mut()
        .for_each(|source| source.footage = true);
    std::fs::create_dir_all(&session).expect("session folder");
    naivepost::project::save(&seed, &session).expect("the session is a real project on disk");
    let window = ui::build_window(app, &seed, "Cut");
    window.set_default_size(shell::WINDOW_MIN_W, shell::WINDOW_MIN_H);
    hold_last_window(window.clone());
    window.present();
    common::wait_for_stable_layout(&window);

    let scene = cut_view::band_scene_for();
    let rows = cut_tracks::rows_for_press(&scene);
    let x = 600.0;
    let line = rows.wave_top(0);
    assert_eq!(
        ui::band_cursor_at(x, line),
        Some("row-resize"),
        "the line offers the grip"
    );
    assert_ne!(
        ui::band_cursor_at(x, line - 10.0),
        Some("row-resize"),
        "the pictures do not"
    );

    let status = || {
        ui::find_status(window.upcast_ref())
            .expect("the status line")
            .text()
            .to_string()
    };
    let was = cut_tracks::row_wave_px();
    let now = window::press_wave(&window, was + 10.0);
    assert_eq!(now, was + 10.0, "the drag's height is the strip's");
    assert_eq!(
        cut_tracks::row_wave_top(0),
        line - 10.0,
        "and the line moved with the hand"
    );
    assert_eq!(status(), format!("sound strip {} px", now.round()));
    window::press_wave(&window, 10_000.0);
    assert!(status().contains("at its largest"), "{}", status());
    window::press_wave(&window, 0.0);
    assert!(status().contains("at its smallest"), "{}", status());
    window::press_wave(&window, was);
    window.close();
}

/// §1 "the toolbar, the tracks, the scrollbar": the Cut page's bottom half stays inside the page however its height
/// is taken (divider dragged down, log opened taller); the picture gives way.
fn check_the_cut_bottom_half_keeps_its_floor(app: &adw::Application) {
    release_last_window();
    let root = std::env::temp_dir().join(format!("naivepost-sec03cut-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch root");
    std::env::set_current_dir(&root).expect("cwd pinned to the scratch root");
    let session = naivepost::startup::session_dir(&root);
    let mut seed = naivepost::project::load(&fixture_dir()).expect("the snapshot fixture loads");
    seed.sources
        .iter_mut()
        .for_each(|source| source.footage = true);
    std::fs::create_dir_all(&session).expect("session folder");
    naivepost::project::save(&seed, &session).expect("the session is a real project on disk");
    let window = ui::build_window(app, &seed, "Cut");
    window.set_default_size(shell::WINDOW_MIN_W, shell::WINDOW_MIN_H);
    hold_last_window(window.clone());
    window.present();
    window.set_size_request(BIG_W, BIG_H);
    common::wait_for_stable_layout(&window);
    let split: gtk::Paned = ui::find_source_widget(&window, "cut-page-split")
        .expect("the Cut page's divider")
        .downcast()
        .expect("a paned");
    let holds = |when: &str| {
        let (_, y, _, height) = drawn(&window, "cut-bottom");
        let (_, split_y, _, split_h) = drawn(&window, "cut-page-split");
        assert!(
            y + height <= split_y + split_h + 1.0,
            "{when}: the bottom half ends at {} but the page ends at {}: the tape's lower rows and the scrollbar are cut off",
            y + height,
            split_y + split_h
        );
    };
    split.set_position(split.height());
    common::wait_for_stable_layout(&window);
    holds("with the divider dragged all the way down");

    let log: gtk::Expander = ui::find_source_widget(&window, "log-expander")
        .expect("the log expander")
        .downcast()
        .expect("an expander");
    log.set_expanded(true);
    common::wait_for_stable_layout(&window);
    let main = divider(&window);
    main.set_position(main.position() - 300);
    common::wait_for_stable_layout(&window);
    holds("with the open log dragged taller");
    window.close();
}

#[test]
fn sec_03_shell_1_the_window_s1h_above_the_minimum_the_preview_grows_with_the_room() {
    common::pin_private_cwd();
    common::one_app_round(|app| {
        check_the_preview_grows_with_the_room(app);
        check_the_bottom_band_keeps_its_own_height(app);
        check_the_open_log_takes_the_extra_height(app);
        check_the_cut_bottom_half_keeps_its_floor(app);
        check_the_sound_strip_grip_sizes_the_strip(app);
        check_every_page_keeps_the_same_margins(app);
    });
    assert!(
        RAN_GROWTH.load(Ordering::SeqCst),
        "the growth round never ran"
    );
}

/// §1: with the log open, a growing window or a handle dragged up gives the log the room, and its text box
/// reaches the band's bottom margin with no empty space under it.
fn check_the_open_log_takes_the_extra_height(app: &adw::Application) {
    release_last_window();
    let root = std::env::temp_dir().join(format!("naivepost-sec03log-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch root");
    std::env::set_current_dir(&root).expect("cwd pinned to the scratch root");
    let session = naivepost::startup::session_dir(&root);
    let seed = naivepost::project::load(&fixture_dir()).expect("the snapshot fixture loads");
    std::fs::create_dir_all(&session).expect("session folder");
    naivepost::project::save(&seed, &session).expect("the session is a real project on disk");
    let window = ui::build_window(app, &seed, "Prepare");
    window.set_default_size(shell::WINDOW_MIN_W, shell::WINDOW_MIN_H);
    hold_last_window(window.clone());
    window.present();
    window.set_size_request(shell::WINDOW_MIN_W, shell::WINDOW_MIN_H);
    common::wait_for_stable_layout(&window);
    let log: gtk::Expander = ui::find_source_widget(&window, "log-expander")
        .expect("the log expander")
        .downcast()
        .expect("an expander");
    log.set_expanded(true);
    common::wait_for_stable_layout(&window);
    let fills = |when: &str| {
        let (_, ey, _, eh) = drawn(&window, "log-expander");
        let win_h = window.height() as f64;
        assert!(
            (ey + eh + MARGIN - win_h).abs() <= 2.0,
            "\u{a7}1, {when}: the open log reaches the band's bottom margin: it ends at {:.0} in a {win_h:.0} px window",
            ey + eh
        );
        drawn(&window, "log-scroller").3
    };
    let at_min = fills("at the minimum");

    window.set_size_request(BIG_W, BIG_H);
    common::wait_for_stable_layout(&window);
    let grown = fills("in a taller window");
    assert!(
        grown > at_min + 100.0,
        "\u{a7}1: the open log takes some of the extra height: {at_min} -> {grown}"
    );

    let d = divider(&window);
    d.set_position(d.position() - 300);
    common::wait_for_stable_layout(&window);
    let dragged = fills("with the handle dragged up");
    assert!(
        dragged >= grown + 250.0,
        "\u{a7}1: a handle dragged up 300 px gives the log that room: {grown} -> {dragged}"
    );
    window.close();
}
