//! §03-shell.md §1: the bottom row must not be the thing that holds the window wide.

use crate::ui::window_divider::find_in;
use adw::prelude::*;
use gtk4 as gtk;

pub fn wrap_controls(controls: gtk::Widget) -> gtk::ScrolledWindow {
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_widget_name("run-controls");
    // `Never` makes the buttons this row's floor, so long readouts beside them cannot squeeze them to nothing.
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_vscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_child(Some(&controls));
    // Expands only as filler: `hand_the_free_width_to` gives badge 13 the free width first.
    scroller.set_hexpand(true);
    scroller.set_vexpand(false);
    scroller
}

/// Give §1's free width to the progress bar alone: expand it and the controls' scroller, clear every other child.
pub fn hand_the_free_width_to(row: &gtk::Widget) {
    for child in children_of(row) {
        let keeps = matches!(
            child.widget_name().as_str(),
            "run-progress" | "run-controls"
        );
        child.set_hexpand(keeps);
        if !keeps {
            clear_below(&child);
        }
        if child.widget_name() == PROGRESS {
            share_the_free_width(row, &child);
        }
    }
}

/// The widths GTK gave the run-bar row's parts, as `(name, left edge, width)` in window coordinates.
pub fn drawn_row_widths(row: &gtk::Widget) -> Vec<(String, f64, f64)> {
    children_of(row)
        .iter()
        .filter(|child| !child.widget_name().is_empty())
        .filter_map(|child| {
            let b = child.compute_bounds(row)?;
            Some((
                child.widget_name().to_string(),
                b.x() as f64,
                b.width() as f64,
            ))
        })
        .collect()
}

/// Size the progress bar from what the row has left, which is what "the row's free width" means (§1 badge 13).
fn share_the_free_width(row: &gtk::Widget, bar: &gtk::Widget) {
    let badges_floor = find_in(row, "run-controls-inner")
        .map(|w| w.measure(gtk::Orientation::Horizontal, -1).0.max(0))
        .unwrap_or_default();
    let controls_w = badges_floor;
    let readouts: i32 = children_of(row)
        .iter()
        .filter(|child| {
            !matches!(
                child.widget_name().as_str(),
                "run-progress" | "run-controls"
            )
        })
        .map(|child| child.measure(gtk::Orientation::Horizontal, -1).1.max(0))
        .sum();
    let gaps = 6 * children_of(row).len() as i32;
    if let Some(scroller) = find_in(row, "run-controls") {
        if let Some(scroller) = scroller.downcast_ref::<gtk::ScrolledWindow>() {
            let others = controls_w + readouts + gaps;
            let serves_it = row.width() > 1 && row.width() >= others;
            scroller.set_min_content_width(if serves_it { controls_w.max(0) } else { 0 });
        }
    }
    bar.set_size_request(super::window_run_bar_fit::PROGRESS_MIN_PX, -1);
}

fn children_of(row: &gtk::Widget) -> Vec<gtk::Widget> {
    row.downcast_ref::<gtk::Box>()
        .expect("the run bar row is a horizontal box")
        .observe_children()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .filter_map(|o| o.downcast_ref::<gtk::Widget>().cloned())
        .collect()
}

const PROGRESS: &str = "run-progress";

fn clear_below(node: &gtk::Widget) {
    node.set_hexpand(false);
    let Some(box_) = node.downcast_ref::<gtk::Box>() else {
        return;
    };
    for child in box_
        .observe_children()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .filter_map(|o| o.downcast_ref::<gtk::Widget>().cloned())
    {
        clear_below(&child);
    }
}
