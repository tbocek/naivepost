//! 03-shell §1: on every page the window's minimum is exactly 1240×900 and the page scroller has no travel left.
//! Per-widget minimums print with `--nocapture`, to name the widget that moved the floor.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::fixture_dir;
use gtk4 as gtk;
use naivepost::shell::Page;
use naivepost::ui;

static RAN_PAGES: AtomicBool = AtomicBool::new(false);

/// Every named widget under `node` with its minimum width and height; the window itself is left out, since it
/// reports the sum of its children.
fn floors(node: &gtk::Widget, out: &mut Vec<(String, i32, i32)>) {
    let name = node.widget_name();
    if !name.is_empty() && node.parent().is_some() {
        let w = node.measure(gtk::Orientation::Horizontal, -1).0;
        let h = node.measure(gtk::Orientation::Vertical, -1).0;
        out.push((name.to_string(), w, h));
    }
    for child in node
        .observe_children()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
    {
        if let Some(widget) = child.downcast_ref::<gtk::Widget>() {
            floors(widget, out);
        }
    }
}

fn window_floor(window: &adw::ApplicationWindow) -> (i32, i32) {
    (
        window.measure(gtk::Orientation::Horizontal, -1).0,
        window.measure(gtk::Orientation::Vertical, -1).0,
    )
}

/// The minimums read after this do not depend on the size it lays out at.
fn lay_out(window: &adw::ApplicationWindow) {
    common::size_to_minimum(window);
}

/// Measured alone so a failure blames one page (`AdwViewStack` measures homogeneously).
fn visible_page(window: &adw::ApplicationWindow) -> gtk::Widget {
    fn find_stack(node: &gtk::Widget) -> Option<adw::ViewStack> {
        if let Some(stack) = node.downcast_ref::<adw::ViewStack>() {
            return Some(stack.clone());
        }
        for child in node
            .observe_children()
            .iter::<glib::Object>()
            .filter_map(Result::ok)
        {
            if let Some(widget) = child.downcast_ref::<gtk::Widget>() {
                if let Some(stack) = find_stack(widget) {
                    return Some(stack);
                }
            }
        }
        None
    }
    let stack =
        find_stack(window.upcast_ref()).expect("the shell switches pages through an AdwViewStack");
    stack.visible_child().expect("a page is always visible")
}

/// The shell's bottom box, found by its run bar since it carries no name.
fn bottom_box(window: &adw::ApplicationWindow) -> gtk::Widget {
    fn find_run_row(node: &gtk::Widget) -> Option<gtk::Widget> {
        if node.widget_name() == "run-bar" {
            return node.parent();
        }
        for child in node
            .observe_children()
            .iter::<glib::Object>()
            .filter_map(Result::ok)
        {
            if let Some(widget) = child.downcast_ref::<gtk::Widget>() {
                if let Some(found) = find_run_row(widget) {
                    return Some(found);
                }
            }
        }
        None
    }
    find_run_row(window.upcast_ref()).expect("the shell has a run bar inside its bottom box")
}

/// `upper - page_size` of the visible tab's scroller: zero means the whole page is on screen.
fn page_travel(window: &adw::ApplicationWindow, page: Page) -> f64 {
    let name = format!("page-scroll-{}", page.label());
    let scroller = common::widget_in(window, &name)
        .unwrap_or_else(|| {
            panic!("the shell wraps {page:?}'s content in a named `{name}` scroller")
        })
        .downcast::<gtk::ScrolledWindow>()
        .expect("the page's wrapper is a gtk::ScrolledWindow");
    let adjustment = scroller.vadjustment();
    (adjustment.upper() - adjustment.page_size()).max(0.0)
}

fn check_every_page_shrinks(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    lay_out(&window);

    for page in [Page::Prepare, Page::Cut, Page::Narrate, Page::Produce] {
        ui::tab_button(&window, page)
            .unwrap_or_else(|| panic!("the shell has a {page:?} tab"))
            .emit_clicked();
        lay_out(&window);
        let (min_w, min_h) = window_floor(&window);
        let travel = page_travel(&window, page);
        let mut held: Vec<(String, i32, i32)> = Vec::new();
        floors(&visible_page(&window), &mut held);
        floors(&bottom_box(&window), &mut held);
        held.sort_by_key(|(_, w, h)| -(w.max(h)));
        eprintln!(
            "{page:?}: window minimum {min_w}x{min_h}, page scroll travel {travel:.0} px\n  widest/tallest holders:\n{}",
            held.iter()
                .take(12)
                .map(|(name, w, h)| format!("    {name}: min {w}x{h}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
        // Below means `build_window` stopped asking for it; above means this page holds the shell open.
        assert_eq!(
            min_w,
            naivepost::shell::WINDOW_MIN_W,
            "the {page:?} page moves the window's minimum WIDTH off §1's 1240 px (measured {min_w}): \
             the top holders are {:?}",
            &held[..held.len().min(6)]
        );
        assert_eq!(
            min_h,
            naivepost::shell::WINDOW_MIN_H,
            "the {page:?} page moves the window's minimum HEIGHT off §1's 900 px (measured {min_h}): \
             the top holders are {:?}",
            &held[..held.len().min(6)]
        );
        assert_eq!(
            (window.default_width(), window.default_height()),
            (
                naivepost::shell::WINDOW_MIN_W,
                naivepost::shell::WINDOW_MIN_H
            ),
            "§1: the window OPENS at its minimum"
        );
        assert!(
            travel <= 1.0,
            "§1: at the minimum size every control and lane a page names is on screen at once, but \
             {page:?}'s own scroller still has {travel:.0} px to scroll: the tallest holders are {:?}",
            &held[..held.len().min(6)]
        );
    }
    window.close();
}

#[test]
fn sec_03_shell_1_the_window_the_window_opens_at_its_minimum_and_no_page_scrolls_as_a_whole() {
    common::pin_private_cwd();
    common::one_app_round(|app| {
        check_every_page_shrinks(app);
        RAN_PAGES.store(true, Ordering::SeqCst);
    });
    assert!(
        RAN_PAGES.load(Ordering::SeqCst),
        "the shrinkability round never ran"
    );
}
