//! §03-shell §1 measured on drawn boxes, not the widget tree (a zero-width box is still in the tree): the run-bar
//! badges in order, nothing drawn between page and run bar. No `context.iteration(true)`: headless it blocks.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::shell;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window};

const ITEM: &str = "sec_03_shell_1_the_window_screen";

/// Set once the round ran: `one_app_round` swallows a panicking closure.
static RAN: AtomicBool = AtomicBool::new(false);

/// How far a child may spill past its parent's y-range: GTK rounds each allocation.
const SLACK_PX: f64 = 4.0;

/// §1 badges 10 and 12, left to right; the progress bar (13) takes the row's free width after them.
const RUN_BUTTONS: [&str; 2] = ["play-button", "stop-button"];

/// The row's children in §1's order and nothing else.
const ROW_CHILDREN: [&str; 3] = ["run-controls", "run-progress", "readout-row"];
fn minimum_window(app: &adw::Application, page: &str) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("the snapshot fixture loads");
    let window = ui::build_window(app, &model, page);
    window.set_default_size(shell::WINDOW_MIN_W, shell::WINDOW_MIN_H);
    hold_last_window(window.clone());
    common::size_to_minimum(&window);
    window
}

/// Where `named` was drawn as (x, y, w, h); panics if it has no box.
fn drawn(window: &adw::ApplicationWindow, named: &str) -> (f64, f64, f64, f64) {
    let bounds = ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), named);
    assert!(
        bounds.is_some_and(|(_, _, w, h)| w > 0.0 && h > 0.0),
        "{ITEM}: {named} was given no room at §1's minimum size ({bounds:?}) — a name lookup would still find \
         it in the tree, which is exactly the bug this file exists to catch"
    );
    bounds.expect("just checked")
}

fn s1_badges_10_to_15_are_drawn_in_the_run_bar_row(app: &adw::Application) {
    let window = minimum_window(app, "Prepare");
    let (bar_x, bar_y, bar_w, bar_h) = drawn(&window, "run-bar");
    println!("{ITEM} s1: run-bar box x={bar_x:.0} y={bar_y:.0} w={bar_w:.0} h={bar_h:.0}");
    let row = common::widget_in(&window, "run-bar").expect("§1 draws a run-bar row");
    for child in row
        .downcast_ref::<gtk::Box>()
        .expect("the run bar row is a horizontal box")
        .observe_children()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .filter_map(|o| o.downcast_ref::<gtk::Widget>().cloned())
    {
        let b = child.compute_bounds(window.upcast_ref::<gtk::Widget>());
        println!(
            "{ITEM} s1: row child {} exp={} box {:?}",
            child.widget_name(),
            child.hexpands(),
            b.map(|r| (
                r.x() as i32,
                r.y() as i32,
                r.width() as i32,
                r.height() as i32
            ))
        );
    }
    let mut previous_right = f64::MIN;
    let mut previous_name = String::new();
    // ⏹'s right edge: the progress bar must start right of it, not be drawn over the badges.
    let mut last_badge_right = f64::MIN;
    for name in RUN_BUTTONS {
        // The handle may land somewhere else after a resize, so the row's own box is re-read each time.
        let (x, y, w, h) = drawn(&window, name);
        println!("{ITEM} s1: {name} box x={x:.0} y={y:.0} w={w:.0} h={h:.0}");
        assert!(
            w > 0.0 && h > 0.0,
            "{ITEM} §1 badge: {name} was given an EMPTY box — it is not visible"
        );
        assert!(
            y >= bar_y - SLACK_PX && y + h <= bar_y + bar_h + SLACK_PX,
            "{ITEM} §1: {name} is drawn at y={y:.0}..{:.0}, outside the run-bar row's y={bar_y:.0}..{:.0}",
            y + h,
            bar_y + bar_h
        );
        assert!(
            x >= previous_right - SLACK_PX,
            "{ITEM} §1: {name} starts at x={x:.0}, at or left of {previous_name}'s right edge \
             ({previous_right:.0}) — §1's order is play, stop"
        );
        inside_window(&window, name, x, w);
        previous_right = x + w;
        last_badge_right = x + w;
        previous_name = name.to_string();
    }
    let (bar_x, _by, bw, _bh) = drawn(&window, "run-progress");
    println!("{ITEM} s1: run-progress box x={bar_x:.0} w={bw:.0}, stop-button right edge {last_badge_right:.0}");
    assert!(
        bar_x >= last_badge_right - SLACK_PX,
        "{ITEM} §1 badge 13: the progress bar starts at x={bar_x:.0}, LEFT of ⏹'s right edge \n         ({last_badge_right:.0}) — it takes more than the row's free width and is drawn over the buttons"
    );
    let mut previous_right = f64::MIN;
    let mut previous_name = String::new();
    for name in ROW_CHILDREN {
        let (x, y, w, h) = drawn(&window, name);
        println!("{ITEM} s1: {name} box x={x:.0} y={y:.0} w={w:.0} h={h:.0}");
        assert!(
            w > 0.0 && h > 0.0,
            "{ITEM} §1: {name} was given an EMPTY box in the row"
        );
        assert!(
            y >= bar_y - SLACK_PX && y + h <= bar_y + bar_h + SLACK_PX,
            "{ITEM} §1: {name} is drawn at y={y:.0}..{:.0}, outside the run-bar row's y={bar_y:.0}..{:.0}",
            y + h,
            bar_y + bar_h
        );
        assert!(
            x >= previous_right - SLACK_PX,
            "{ITEM} §1: {name} starts at x={x:.0}, at or left of {previous_name}'s right edge \
             ({previous_right:.0}) — §1's row order is controls, progress, readouts"
        );
        inside_window(&window, name, x, w);
        previous_right = x + w;
        previous_name = name.to_string();
    }
    // All three readouts on screen and in order; at §1's minimum GTK squeezes the count label, which ellipsizes.
    let (row_x, _ry, row_w, _rh) = drawn(&window, "readout-row");
    let mut previous_right = row_x;
    for name in [
        "inputs-readout",
        "outputs-label",
        "outputs-folder-button",
        "outputs-readout",
    ] {
        let (x, _y, w, h) = drawn_or_share(&window, name);
        println!("{ITEM} s1: {name} box x={x:.0} w={w:.0} h={h:.0}");
        assert!(
            h > 0.0 && x >= -SLACK_PX && x + w <= window.width() as f64 + SLACK_PX,
            "{ITEM} §1 badge: {name} is not on screen at §1's minimum ({x:.0},{w:.0},{h:.0})"
        );
        assert!(
            x >= previous_right - SLACK_PX,
            "{ITEM} §1: {name} starts at x={x:.0}, left of the previous badge's right edge {previous_right:.0}"
        );
        previous_right = x + w;
    }
    assert!(
        previous_right <= row_x + row_w + SLACK_PX,
        "{ITEM} §1: the readouts run to {:.0}, past their row's right edge {:.0}",
        previous_right,
        row_x + row_w
    );
    window.close();
}

/// A label §1 lets ellipsize (badges 4 and 15): it needs a height and a place in the window, not a width.
fn drawn_or_share(window: &adw::ApplicationWindow, named: &str) -> (f64, f64, f64, f64) {
    ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), named)
        .unwrap_or_else(|| panic!("{ITEM}: {named} has no drawn box at all at §1's minimum size"))
}

/// `named`'s box lies wholly inside the window's width (a clipped widget is still in the tree).
fn inside_window(window: &adw::ApplicationWindow, named: &str, x: f64, w: f64) {
    assert!(
        x >= -SLACK_PX && x + w <= window.width() as f64 + SLACK_PX,
        "{ITEM} §1: {named} is drawn from x={x:.0} to {:.0}, which reaches outside the {} px window — \
         it is not on screen at §1's minimum size",
        x + w,
        window.width()
    );
}

fn s1_nothing_is_drawn_between_the_page_and_the_run_bar(app: &adw::Application) {
    let window = minimum_window(app, "Prepare");
    let (bar_x, bar_y, bar_w, bar_h) = drawn(&window, "run-bar");
    let split_bottom = {
        let split = common::widget_in(&window, "prepare-split")
            .expect("§4 draws Prepare as a split")
            .compute_bounds(window.upcast_ref::<gtk::Widget>())
            .expect("the Prepare split is drawn");
        println!(
            "{ITEM} s1: prepare-split box x={:.0} y={:.0} w={:.0} h={:.0}",
            split.x(),
            split.y(),
            split.width(),
            split.height()
        );
        split.y() as f64 + split.height() as f64
    };
    let bar_top = bar_y;
    println!(
        "{ITEM} s1: prepare-split ends at y={split_bottom:.0}, run-bar starts at y={bar_top:.0} \
              (gap {:.0} px)",
        bar_top - split_bottom
    );
    assert!(
        bar_top >= split_bottom - SLACK_PX,
        "{ITEM} §1: the run bar starts ABOVE the bottom of the page split — the two overlap \
         (split bottom {split_bottom:.0}, run-bar top {bar_top:.0})"
    );
    let mut strays: Vec<String> = Vec::new();
    fn walk(
        node: &gtk::Widget,
        window: &adw::ApplicationWindow,
        from: f64,
        to: f64,
        out: &mut Vec<String>,
    ) {
        // The divider's own handle sits inside the strip (8 px above the bar) and is not a stray.
        if node.widget_name() != ""
            && node.widget_name() != "main-divider"
            && node.widget_name() != "bottom-bar"
            && node.widget_name() != "GtkPanedHandle"
        {
            if let Some(b) = node.compute_bounds(window.upcast_ref::<gtk::Widget>()) {
                let y = b.y() as f64;
                let h = b.height() as f64;
                if h > 0.0
                    && y >= from + SLACK_PX
                    && y + h <= to - SLACK_PX
                    && to - from > 2.0 * SLACK_PX
                {
                    out.push(format!("{} y={y:.0} h={h:.0}", node.widget_name(),));
                }
            }
        }
        if let Some(child) = node.first_child() {
            let mut cursor = Some(child);
            while let Some(current) = cursor {
                walk(&current, window, from, to, out);
                cursor = current.next_sibling();
            }
        }
    }
    walk(
        window.upcast_ref::<gtk::Widget>(),
        &window,
        split_bottom,
        bar_top,
        &mut strays,
    );
    println!(
        "{ITEM} s1: widgets drawn in the strip between the page and the run bar: {:?}",
        strays
    );
    assert!(
        strays.is_empty(),
        "{ITEM} §1: something is drawn between the page and the run bar — §1 puts the page directly above \
         it, and a duplicate block hides here: {strays:?}"
    );
    println!("{ITEM} s1: run-bar box x={bar_x:.0} y={bar_y:.0} w={bar_w:.0} h={bar_h:.0}");
    window.close();
}

/// §1 badge 5: the tab row is drawn in the header's centre and its four words are not ellipsized.
fn s2_the_tab_row_sits_in_the_header_centre(app: &adw::Application) {
    let window = minimum_window(app, "Prepare");
    let (x, _y, w, h) = drawn(&window, "page-tabs");
    let tabs_centre = x + w / 2.0;
    let window_centre = window.width() as f64 / 2.0;
    println!(
        "{ITEM} s2: page-tabs box x={x:.0} y={_y:.0} w={w:.0} h={h:.0} centre={tabs_centre:.0}, window centre={window_centre:.0}"
    );
    assert!(
        (tabs_centre - window_centre).abs() <= CENTRE_SLACK_PX,
        "{ITEM} §1: the tab row is drawn with its centre at {tabs_centre:.0}, the window's centre is \
         {window_centre:.0} — §1 wants the tab row in the header bar's centre"
    );
    for page in shell::Page::all() {
        let word = page.label();
        let button = ui::tab_button(&window, page)
            .unwrap_or_else(|| panic!("{ITEM}: the tab row has no {word} button"));
        // A switcher button holds its label in a box of its own, so the walk goes through every child.
        fn find_label(node: &gtk::Widget, word: &str) -> Option<gtk::Label> {
            for child in node.observe_children().iter::<glib::Object>() {
                let Ok(child) = child else { continue };
                let Ok(widget) = child.downcast::<gtk::Widget>() else {
                    continue;
                };
                if let Ok(label) = widget.clone().downcast::<gtk::Label>() {
                    if label.text() == word {
                        return Some(label);
                    }
                }
                if let Some(found) = find_label(&widget, word) {
                    return Some(found);
                }
            }
            None
        }
        let label = find_label(button.upcast_ref(), word)
            .unwrap_or_else(|| panic!("{ITEM}: the {word} tab holds no label saying {word:?}"));
        assert_eq!(
            label.ellipsize(),
            gtk::pango::EllipsizeMode::None,
            "{ITEM} §1: the {word} tab may be shown as an ellipsis"
        );
        let natural = label.measure(gtk::Orientation::Horizontal, -1).1;
        let button_w = button
            .compute_bounds(window.upcast_ref::<gtk::Widget>())
            .map(|b| b.width() as f64)
            .unwrap_or_default();
        println!("{ITEM} s2: tab {word} natural={natural} drawn w={button_w:.1} (row w={w:.0})");
        assert!(
            button_w >= f64::from(natural),
            "{ITEM} §1: the {word} tab was given {button_w:.1} px for a {natural} px word, so it prints truncated"
        );
    }
    window.close();
}

/// GTK rounds allocations and Adwaita pads the header's ends, so a centred row is a pixel or two off.
const CENTRE_SLACK_PX: f64 = 8.0;

fn child_names(widget: &gtk::Widget) -> Vec<String> {
    widget
        .observe_children()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
        .map(|child| child.widget_name().to_string())
        .collect()
}

/// §2's run bar holds exactly what its list says, checked on the Cut page.
fn s1_the_run_bar_holds_only_what_section_two_lists(app: &adw::Application) {
    let window = minimum_window(app, "Cut");
    let (bar_x, bar_y, bar_w, bar_h) = drawn(&window, "run-bar");
    println!("{ITEM} s1: Cut run-bar box x={bar_x:.0} y={bar_y:.0} w={bar_w:.0} h={bar_h:.0}");
    assert_eq!(
        child_names(&common::widget_in(&window, "run-bar").expect("§1 draws a run-bar row")),
        vec!["run-controls", "run-progress", "readout-row"],
        "{ITEM} §1/§2: the run-bar row holds something §2 does not list"
    );
    assert_eq!(
        child_names(
            &common::widget_in(&window, "run-controls-inner")
                .expect("the controls sit in their scrolling box")
        ),
        vec!["play-button", "stop-button", "reset-button"],
        "{ITEM} §2: the run bar's controls are not exactly \u{25b6} , \u{23f9} , \u{21ba}"
    );
    assert_eq!(
        child_names(
            &common::widget_in(&window, "readout-row").expect("the readouts share the run row")
        ),
        vec![
            "inputs-readout",
            "outputs-label",
            "outputs-folder-button",
            "outputs-readout"
        ],
        "{ITEM} §1 badge 14/15: the readouts are not exactly Inputs, Outputs label, folder button, count"
    );
    for name in [
        "policy-button",
        "captions-pass-button",
        "speeds-pass-button",
        "decorations-pass-button",
    ] {
        assert!(
            common::widget_in(&window, name).is_none(),
            "{ITEM} §1: {name} is in the window tree — no spec section puts a control for it on the run bar"
        );
    }
    window.close();
}

/// §1 badge 12: ⏹ is drawn inside the `run-controls` viewport; the order checks pass a badge pushed out of it.
fn s12_the_stop_button_is_drawn_inside_its_scroller(app: &adw::Application) {
    let window = minimum_window(app, "Prepare");
    let (stop_x, _sy, stop_w, stop_h) = drawn(&window, "stop-button");
    let (view_x, view_y, view_w, view_h) = drawn(&window, "run-controls");
    println!(
        "{ITEM} s12: stop-button box x={stop_x:.0} w={stop_w:.0} h={stop_h:.0}; run-controls viewport x={view_x:.0} w={view_w:.0} y={view_y:.0} h={view_h:.0}"
    );
    assert!(
        stop_x + stop_w <= view_x + view_w + SLACK_PX,
        "{ITEM} §1 badge 12: ⏹ runs from x={stop_x:.0} to {:.0}, past its scroller's right edge {:.0} — GTK \
         scrolled it out of the viewport, so the rendered run bar has no stop button even though the widget is \
         in the tree",
        stop_x + stop_w,
        view_x + view_w
    );
    assert!(
        stop_x >= view_x - SLACK_PX,
        "{ITEM} §1 badge 12: ⏹ starts at x={stop_x:.0}, left of its scroller's left edge {view_x:.0}"
    );
    window.close();
}

#[test]
fn sec_03_shell_1_the_window_screen_the_run_bar_row_is_drawn() {
    common::pin_private_cwd();
    common::one_app_round(|app| {
        s1_badges_10_to_15_are_drawn_in_the_run_bar_row(app);
        s12_the_stop_button_is_drawn_inside_its_scroller(app);
        s1_nothing_is_drawn_between_the_page_and_the_run_bar(app);
        s2_the_tab_row_sits_in_the_header_centre(app);
        s1_the_run_bar_holds_only_what_section_two_lists(app);
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(
        RAN.load(Ordering::SeqCst),
        "{ITEM}: the widget round never ran"
    );
}

/// The band rule's arithmetic: `set_position` panics on an inverted range, so both degenerate asks are answered.
#[test]
fn sec_03_shell_1_the_window_s1_band_rule_arithmetic() {
    use naivepost::ui::window_shot::rest_position;
    assert_eq!(
        rest_position(844, 54),
        790,
        "§1: an 844 px divider with a 54 px band gives the page 790"
    );
    assert_eq!(
        rest_position(844, 0),
        844,
        "no band: the page keeps the whole divider"
    );
    assert_eq!(
        rest_position(5, 274),
        0,
        "a band taller than the divider cannot eat below zero"
    );
    assert_eq!(
        rest_position(844, 844),
        0,
        "a band the divider's own height leaves the page nothing"
    );
    assert_eq!(
        rest_position(0, 0),
        0,
        "an unallocated divider has no split to honour"
    );
    for (total, band) in [(844, 1), (844, 843), (100, 100), (1, 1), (10, 0)] {
        let handle = rest_position(total, band);
        assert!(
            handle >= 0 && handle <= total,
            "§1: a resting handle must sit inside the divider: {total} - {band} = {handle}"
        );
    }
}
