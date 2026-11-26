//! §03 §1, §05#4: every named control of a laid-out page sits inside the 1280×900 window; a column that does not
//! fit scrolls inside itself. With the log closed, the band leaves the page a little over 340 px.

use gtk4 as gtk;
use gtk4::prelude::*;

/// The size §01#1 opens the app at, and its minimum.
pub const WINDOW_SIZE: (i32, i32) = (1280, 900);

/// How far past a boundary counts as clipped: a text line can overrun its box by a pixel or two.
pub const SLACK_PX: f64 = 4.0;

/// Shows `window` at [`WINDOW_SIZE`] and waits for its layout: an unmapped window measures as an empty box.
pub fn show_and_lay_out(window: &adw::ApplicationWindow) {
    window.set_default_size(WINDOW_SIZE.0, WINDOW_SIZE.1);
    window.present();
    super::wait_for_stable_layout(window);
    let surface = window.surface().expect("a presented window has a surface");
    assert_eq!(
        (surface.width(), surface.height()),
        WINDOW_SIZE,
        "the window laid out at another size than it opens at: its content asks for more"
    );
}

/// Every named widget under `root`; `widget_name` does not inherit, so the whole subtree is walked.
pub fn named_inside(root: &gtk4::Widget) -> Vec<(String, gtk4::Widget)> {
    let mut out = Vec::new();
    walk(root, &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn walk(widget: &gtk4::Widget, out: &mut Vec<(String, gtk4::Widget)>) {
    let name = widget.widget_name();
    if !name.is_empty() {
        out.push((name.to_string(), widget.clone()));
    }
    if let Some(scroller) = widget.downcast_ref::<gtk4::ScrolledWindow>() {
        if let Some(child) = scroller.child() {
            walk(child.upcast_ref(), out);
        }
        return;
    }
    if let Some(list_box) = widget.downcast_ref::<gtk4::ListBox>() {
        let model = list_box.observe_children();
        for i in 0..model.n_items() {
            if let Some(row) = model
                .item(i)
                .and_then(|o| o.downcast::<gtk4::Widget>().ok())
            {
                walk(&row, out);
            }
        }
        return;
    }
    if let Some(paned) = widget.downcast_ref::<gtk4::Paned>() {
        if let Some(start) = paned.start_child() {
            walk(start.upcast_ref(), out);
        }
        if let Some(end) = paned.end_child() {
            walk(end.upcast_ref(), out);
        }
        return;
    }
    if let Some(box_) = widget.downcast_ref::<gtk::Box>() {
        let model = box_.observe_children();
        for i in 0..model.n_items() {
            if let Some(child) = model
                .item(i)
                .and_then(|o| o.downcast::<gtk4::Widget>().ok())
            {
                walk(&child, out);
            }
        }
    }
}

/// The on-screen box in window coordinates (`compute_bounds`, so scrolled content reports where it sits).
pub fn window_box(widget: &gtk4::Widget) -> (f64, f64, f64, f64) {
    widget
        .compute_bounds(&widget.clone().upcast::<gtk4::Widget>())
        .map_or(
            (
                0.0,
                0.0,
                f64::from(widget.width()),
                f64::from(widget.height()),
            ),
            |r| {
                (
                    f64::from(r.x()),
                    f64::from(r.y()),
                    f64::from(r.width()),
                    f64::from(r.height()),
                )
            },
        )
}

/// The box the tab `page_name` ("Prepare", "Cut", …) shows.
pub fn page_of(window: &adw::ApplicationWindow, page_name: &str) -> gtk4::Widget {
    let stack = find_stack(window.upcast_ref())
        .and_then(|w| w.downcast::<adw::ViewStack>().ok())
        .unwrap_or_else(|| panic!("no view stack in the window"));
    let page = stack
        .child_by_name(page_name)
        .unwrap_or_else(|| panic!("no page named {page_name}"));
    // Only the visible tab is laid out, so page X has to be shown before it is measured.
    if stack.visible_child().as_ref() != Some(page.upcast_ref()) {
        stack.set_visible_child_name(page_name);
        super::wait_for_stable_layout(window);
    }
    page
}

/// Via `first_child`/`next_sibling`, which works whatever the container's kind.
fn widget_children(widget: &gtk4::Widget) -> Vec<gtk4::Widget> {
    let mut out = Vec::new();
    let mut cursor = gtk4::Widget::first_child(widget);
    while let Some(child) = cursor {
        out.push(child.clone());
        cursor = child.next_sibling();
    }
    out
}

fn find_stack(root: &gtk4::Widget) -> Option<gtk4::Widget> {
    if root.downcast_ref::<adw::ViewStack>().is_some() {
        return Some(root.clone());
    }
    // `observe_children` hands back a `ListModel` (not an iterator), and only `gtk::Box` exposes it.
    let kids: Vec<gtk4::Widget> = if let Some(b) = root.downcast_ref::<gtk::Box>() {
        let model = b.observe_children();
        (0..model.n_items())
            .filter_map(|i| {
                model
                    .item(i)
                    .and_then(|o| o.downcast::<gtk4::Widget>().ok())
            })
            .collect()
    } else {
        let mut kids: Vec<gtk4::Widget> = [
            root.downcast_ref::<gtk::CenterBox>()
                .and_then(|c| c.start_widget()),
            root.downcast_ref::<gtk::CenterBox>()
                .and_then(|c| c.center_widget()),
            root.downcast_ref::<gtk::CenterBox>()
                .and_then(|c| c.end_widget()),
            root.downcast_ref::<gtk::HeaderBar>()
                .and_then(|h| h.title_widget()),
            root.downcast_ref::<gtk::Paned>()
                .and_then(|p| p.start_child()),
            root.downcast_ref::<gtk::Paned>()
                .and_then(|p| p.end_child()),
            root.downcast_ref::<gtk::ScrolledWindow>()
                .and_then(|s| s.child()),
            root.downcast_ref::<gtk::Overlay>().and_then(|o| o.child()),
        ]
        .into_iter()
        .flatten()
        .collect();
        // A header bar's buttons live in its internal box, exposed as the bar's descendants.
        kids.extend(widget_children(root));
        kids
    };
    for child in kids {
        if let Some(found) = find_stack(&child) {
            return Some(found);
        }
    }
    None
}

pub fn assert_all_inside(page_label: &str, window: &adw::ApplicationWindow, page: &gtk4::Widget) {
    let (_, _, win_w, win_h) = window_box(window.upcast_ref());
    assert!(
        win_w > 100.0 && win_h > 100.0,
        "{page_label}: the window was never allocated a real size, so \"nothing clipped\" would prove nothing"
    );
    let mut problems: Vec<String> = Vec::new();
    for (name, widget) in named_inside(page) {
        let (x, y, w, h) = window_box(&widget);
        if w <= 0.0 || h <= 0.0 {
            // Not drawn (0×0): a widget the page keeps off on purpose is that page's own rule.
            continue;
        }
        if x + SLACK_PX < 0.0
            || y + SLACK_PX < 0.0
            || x + w - SLACK_PX > win_w
            || y + h - SLACK_PX > win_h
        {
            problems.push(format!(
                "`{name}` sits at x={x:.0}..{:.0}, y={y:.0}..{:.0} while the window is 0..{win_w:.0}, 0..{win_h:.0}",
                x + w,
                y + h
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "{page_label} is clipped at {}x{} — {} widget(s) fall outside the window:\n  {}",
        WINDOW_SIZE.0,
        WINDOW_SIZE.1,
        problems.len(),
        problems.join("\n  ")
    );
}

/// True when some `ScrolledWindow` above `widget` would scroll it (§1's "scrolls inside itself").
pub fn under_a_scroller(widget: &gtk4::Widget) -> bool {
    widget
        .ancestor(gtk4::ScrolledWindow::static_type())
        .is_some()
}
