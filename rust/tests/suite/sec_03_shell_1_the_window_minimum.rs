//! §03-shell §1: the window's floor, the whole-window shot on every tab, the log header moving the divider,
//! the collapsed band's two rows, and the divider's arithmetic.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::shell;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, settle};

const ITEM: &str = "sec_03_shell_1_the_window";

/// The four tabs in §1's order, each with its page's first control.
const TABS: [(&str, &str); 4] = [
    ("Prepare", "add-sources-menu"),
    ("Cut", "cut-toolbar"),
    ("Narrate", "narrate-upper"),
    ("Produce", "produce-left"),
];

static RAN_MINIMUM: AtomicBool = AtomicBool::new(false);
static RAN_TABS: AtomicBool = AtomicBool::new(false);

/// The band's drawn height: what the divider's bottom half actually got.
fn band_px(window: &adw::ApplicationWindow) -> f64 {
    let (_, _, _, h) =
        ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), "bottom-bar")
            .unwrap_or_else(|| panic!("{ITEM}: the shell draws no bottom band"));
    h
}

fn divider(window: &adw::ApplicationWindow) -> gtk::Paned {
    ui::find_source_widget(window, "main-divider")
        .unwrap_or_else(|| {
            panic!("{ITEM}: §1 makes the page and the bottom bar two halves of a divider")
        })
        .downcast::<gtk::Paned>()
        .expect("the shell's divider is a gtk::Paned")
}

/// §1's two collapsed rows as drawn: the run-bar row and the log expander's header.
fn two_rows_px(window: &adw::ApplicationWindow) -> (f64, f64) {
    let box_of = |name: &str| {
        ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), name)
            .unwrap_or_else(|| panic!("{ITEM}: {name} is not drawn at the minimum size"))
    };
    (box_of("run-bar").3, box_of("log-header").3)
}

/// A window on `page` at §1's minimum, its band at rest; `footage` unlocks the Cut tab.
fn minimum_window(app: &adw::Application, page: &str, footage: bool) -> adw::ApplicationWindow {
    release_last_window();
    let mut model = naivepost::project::load(&fixture_dir()).expect("the snapshot fixture loads");
    if footage {
        model
            .sources
            .iter_mut()
            .for_each(|source| source.footage = true);
        assert!(
            model.sources.iter().any(|source| source.footage),
            "{ITEM}: the fixture must carry a footage row or the Cut tab stays locked"
        );
    }
    let window = ui::build_window(app, &model, page);
    window.set_default_size(shell::WINDOW_MIN_W, shell::WINDOW_MIN_H);
    hold_last_window(window.clone());
    common::size_to_minimum(&window);
    window
}

/// §1: "Its minimum size is 1240×900: it opens at that size and cannot be made smaller."
fn s1i_opens_at_the_minimum_and_cannot_go_smaller(app: &adw::Application) {
    let window = minimum_window(app, "Prepare", false);
    assert_eq!(
        (window.default_width(), window.default_height()),
        (shell::WINDOW_MIN_W, shell::WINDOW_MIN_H),
        "{ITEM} §1: 1240×900 is the size the window OPENS at"
    );
    // Read back the app's own size request, not a fresh `measure`: a test's request would overwrite the floor.
    let (req_w, req_h) = window.size_request();
    let floor_w = window.measure(gtk::Orientation::Horizontal, -1).0;
    let floor_h = window.measure(gtk::Orientation::Vertical, -1).0;
    println!("{ITEM} s1i: requested floor {req_w}x{req_h}, content floor {floor_w}x{floor_h} (want {}x{})",
        shell::WINDOW_MIN_W, shell::WINDOW_MIN_H);
    assert_eq!(
        (req_w, req_h),
        (shell::WINDOW_MIN_W, shell::WINDOW_MIN_H),
        "{ITEM} §1: the shell must REQUEST 1240x900 as its floor or a window manager will take it smaller: {req_w}x{req_h}"
    );
    assert!(
        floor_h <= shell::WINDOW_MIN_H,
        "{ITEM} §1: the shell must fit §1's 900 px minimum; its own floor is {floor_h} px, so a page \
         holds the window taller than the spec's number"
    );
    window.close();
}

/// §1: at 1240×900 every tab draws header bar, page, run bar and log header inside the window.
fn s1j_every_tab_is_shot_as_the_whole_window(app: &adw::Application) {
    for (page, first_control) in TABS {
        let footage = page == "Cut";
        let window = minimum_window(app, page, footage);
        let win_h = window.height() as f64;
        let win_w = window.width() as f64;
        // GTK gives the window its own decoration (10 px less per side): bounds are checked on the drawn window.
        println!(
            "{ITEM} s1j: {page} window drawn at {win_w:.0}x{win_h:.0} (asked {}x{})",
            shell::WINDOW_MIN_W,
            shell::WINDOW_MIN_H
        );
        // The header bar has no name of its own: it is the first child of the window's top box.
        let header = window
            .content()
            .expect("the window has content")
            .first_child()
            .expect("the top box starts with the header bar");
        let header_box = header.compute_bounds(window.upcast_ref::<gtk::Widget>());
        println!("{ITEM} s1j: header bar box {header_box:?}");
        assert!(
            header_box.is_some(),
            "{ITEM} §1: on {page}, the header bar was given no box, so a shot of this page is not the whole window"
        );
        for name in [
            "run-bar",
            "log-header",
            "inputs-readout",
            "outputs-readout",
            first_control,
        ] {
            let bounds = ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), name);
            assert!(
                ui::window_shot::is_on_screen_for_test(window.upcast_ref(), name),
                "{ITEM} §1: on {page}, {name} is not drawn at the minimum size, so a shot of this page \
                 is not the whole window: {bounds:?}"
            );
            let (x, y, w, h) = bounds.expect("just checked");
            assert!(
                y + h <= win_h + 4.0,
                "{ITEM} §1: on {page}, {name} ends at y={y:.0}..{:.0}, below the bottom of a \
                 {win_h:.0} px window — the shot loses the run bar / log header",
                y + h
            );
            assert!(
                x >= -4.0 && x + w <= win_w + 4.0,
                "{ITEM} §1: on {page}, {name} is drawn outside the window's width: x={x:.0} w={w:.0} \
                 in a {win_w:.0} px window"
            );
        }
        let header_y = header_box.expect("just checked").y() as f64;
        let page_y = ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), first_control)
            .unwrap()
            .1;
        let run_y = ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), "run-bar")
            .unwrap()
            .1;
        let log_y = ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), "log-header")
            .unwrap()
            .1;
        println!("{ITEM} s1j: {page} header y={header_y:.0} page y={page_y:.0} run y={run_y:.0} log y={log_y:.0}");
        assert!(
            header_y <= page_y + 1.0,
            "{ITEM} §1: the page sits above the header on {page}"
        );
        assert!(
            page_y < run_y,
            "{ITEM} §1: the run bar sits above the page on {page}"
        );
        assert!(
            run_y < log_y,
            "{ITEM} §1: the log header sits above the run bar on {page}"
        );
        window.close();
    }
    RAN_TABS.store(true, Ordering::SeqCst);
}

/// The log body's room as (mapped, scroller's min height): inside an expander `compute_bounds` is `None` and
/// `height()` stays 0 headless.
fn body_room(expander: &gtk::Expander) -> (bool, i32) {
    let Some(body) = expander.child() else {
        return (false, 0);
    };
    let asks = body
        .downcast_ref::<gtk::ScrolledWindow>()
        .map(|scroller| scroller.min_content_height())
        .unwrap_or_default();
    (body.is_mapped(), asks.max(body.height()))
}

fn log_is_open(window: &adw::ApplicationWindow) -> bool {
    ui::log_expander(window).is_some_and(|expander| expander.is_expanded())
}

/// §1: "Expanding the log moves the divider up so the log gets room of its own; collapsing it returns that
/// height to the page."
fn s1k_opening_the_log_through_the_expander_moves_the_divider(app: &adw::Application) {
    let window = minimum_window(app, "Prepare", false);
    let paned = divider(&window);
    let expander =
        ui::log_expander(&window).expect("§1 badge 16: the shell carries a log expander");
    assert!(
        !expander.is_expanded(),
        "{ITEM} §1: the log starts collapsed, so the band is only its two rows"
    );
    let rest_handle = paned.position();
    let rest_band = band_px(&window);
    let (row_h, header_h) = two_rows_px(&window);
    println!("{ITEM} s1k: resting handle {rest_handle}, band {rest_band:.0} px (run {row_h:.0} + header {header_h:.0})");

    // GTK 4's expander has no `activate` signal: a header press is this toggle of `expanded`.
    expander.set_expanded(true);
    settle();
    let open_handle = paned.position();
    let open_band = band_px(&window);
    let (body_mapped, body_room_px) = body_room(&expander);
    println!("{ITEM} s1k: opened handle {open_handle}, band {open_band:.0} px, room {body_room_px} px mapped {body_mapped}");
    assert!(expander.is_expanded(), "{ITEM} §1: the log opens");
    assert!(
        open_handle <= rest_handle,
        "{ITEM} §1: opening the log takes its room out of the PAGE, so the handle cannot go down: \
         {rest_handle} -> {open_handle}"
    );
    // GTK clamps the handle to the page half's minimum, so the move is checked as "never below the handle".
    assert!(
        body_mapped && body_room_px > 0,
        "{ITEM} §1: an opened log has \"room of its own\": it holds {body_room_px} px (mapped {body_mapped})"
    );
    let open_now = log_is_open(&window);
    settle();
    println!("{ITEM} s1k: log open after the press -> {open_now}");
    assert!(
        open_now,
        "{ITEM} §1: the log is open after its header press"
    );
    assert!(
        open_handle < rest_handle || open_band > rest_band,
        "{ITEM} §1: opening the log changed nothing: handle {rest_handle} -> {open_handle}, band \
         {rest_band:.0} -> {open_band:.0} px (two rows {row_h:.0} + body {body_room_px})"
    );
    expander.set_expanded(false);
    common::wait_until(
        "{ITEM} §1: collapsing the log never handed its room back to the page",
        || !expander.is_expanded() && (paned.position() - rest_handle).abs() <= 20,
    );
    common::wait_for_stable_layout(&window);
    let back_handle = paned.position();
    let back_band = band_px(&window);
    println!("{ITEM} s1k: closed again handle {back_handle}, band {back_band:.0} px");
    assert!(
        !expander.is_expanded(),
        "{ITEM} §1: closing the log again collapses it"
    );
    assert!(
        (back_band - (row_h + header_h)).abs() <= 20.0,
        "{ITEM} §1: back to the collapsed band of just its two rows: {back_band:.0} px vs {:.0} px",
        row_h + header_h
    );
    assert!(
        (back_handle - rest_handle).abs() <= 20,
        "{ITEM} §1: after a close the handle sits where it rested: {rest_handle} -> {back_handle}"
    );
    let body = expander.child().expect("the expander holds the log body");
    assert!(
        !body.is_mapped(),
        "{ITEM} §1: a collapsed log keeps its body off screen"
    );
    window.close();
}

/// §1 collapsed: the bottom half is exactly the two rows plus their 8 px gap, and the page half is the handle.
fn s1l_collapsed_band_counts_only_its_two_rows(app: &adw::Application) {
    let window = minimum_window(app, "Prepare", false);
    let paned = divider(&window);
    let (row_h, header_h) = two_rows_px(&window);
    let (x, y, w, h) =
        ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), "bottom-bar")
            .expect("the bottom band is drawn");
    println!("{ITEM} s1l: band y={y:.0} h={h:.0} in a {} px window (run {row_h:.0} + header {header_h:.0})", window.height());
    let gap = naivepost::ui::margins::BAR_GAP_PX as f64;
    assert!(
        (h - (row_h + gap + header_h)).abs() <= 20.0,
        "{ITEM} §1: the collapsed bottom half is the run-bar row + the 8 px gap + the log header and nothing \
         else: {h:.0} px vs {:.0} px", row_h + gap + header_h
    );
    let margin = naivepost::ui::margins::BAR_EDGE_PX as f64;
    assert!(
        (y + h + margin - window.height() as f64).abs() <= 2.0,
        "{ITEM} §1: no empty space under the collapsed log but its 12 px margin — the band ends at {:.0} in a \
         {} px window",
        y + h, window.height()
    );
    assert!(
        x >= 0.0 && w > 0.0,
        "{ITEM} §1: the band is a real box: x={x:.0} w={w:.0}"
    );
    let page_h = paned
        .start_child()
        .expect("the divider has a page half")
        .height();
    println!(
        "{ITEM} s1l: page half {page_h} px vs handle {}",
        paned.position()
    );
    assert!(
        (page_h - paned.position()).abs() <= 2,
        "{ITEM} §1: the page half is exactly the divider's position: {page_h} vs {}",
        paned.position()
    );
    window.close();
}

/// One `adw::Application::run` per process, so every widget check runs inside this round.
#[test]
fn sec_03_shell_1_the_window_minimum_the_shell_keeps_its_minimum_and_its_shot() {
    common::pin_private_cwd();
    common::one_app_round(|app| {
        s1i_opens_at_the_minimum_and_cannot_go_smaller(app);
        s1j_every_tab_is_shot_as_the_whole_window(app);
        s1k_opening_the_log_through_the_expander_moves_the_divider(app);
        s1l_collapsed_band_counts_only_its_two_rows(app);
        RAN_MINIMUM.store(true, Ordering::SeqCst);
    });
    assert!(
        RAN_MINIMUM.load(Ordering::SeqCst),
        "{ITEM}: the widget round never ran"
    );
    assert!(
        RAN_TABS.load(Ordering::SeqCst),
        "{ITEM}: the four-tab shot check never ran"
    );
}
