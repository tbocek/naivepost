//! Print where the shell's bottom band landed in a shot, so a missing run bar is a number, not a guess.
//! Reads bounds and the divider's position; decides no rule (§03-shell §1).

use adw::prelude::*;
use gtk4 as gtk;

use crate::ui;

const BAND: [&str; 4] = ["main-divider", "run-bar", "inputs-readout", "log-expander"];

/// §05-cut's track region, printed only when the page has it: a blank band must say which missed the pane.
const CUT_TRACKS: [&str; 6] = [
    "page-scroll-Cut",
    "cut-page-split",
    "cut-bottom",
    "track-layers",
    "track-scrollbar",
    "camera-rows",
];

/// Ask the divider's resting split, as a drag would (headless, nothing drags it). Run after the caller's
/// own size ask and before the pixels.
pub fn rest_band(window: &adw::ApplicationWindow) {
    if let Some(divider) =
        ui::find_source_widget(window, "main-divider").and_then(|w| w.downcast::<gtk::Paned>().ok())
    {
        ui::window_shot::opened_px(&divider);
    }
}

/// Each run-bar child as `name x=.. w=..`: one can be in the tree and still drawn under the progress bar.
fn row_children(row: &gtk::Widget) -> String {
    let mut said = String::new();
    for (name, x, w) in crate::ui::window_run_scroller::drawn_row_widths(row) {
        said.push_str(&format!(", {name} x={x:.0} w={w:.0}"));
    }
    said
}

pub fn report(window: &adw::ApplicationWindow) -> Option<String> {
    let found = |name: &str| ui::find_source_widget(window, name);
    let paned_handle = found("main-divider")?;
    if let Some(paned) = paned_handle.downcast_ref::<gtk::Paned>() {
        // A log still closed gets the collapsed pair asked here, so the band does not float mid-window (§1).
        if ui::window_shot::opened_px(paned).is_none() {
            crate::ui::window_divider::rest_split(paned);
        }
    }
    let mut line = format!(
        "band | window {}x{}, asked shot {}x{}",
        window.width(),
        window.height(),
        crate::snapshot_face::asked_shot_wh().0,
        crate::snapshot_face::asked_shot_wh().1
    );
    for name in BAND {
        let Some(widget) = found(name) else {
            line.push_str(&format!(", {name} MISSING"));
            continue;
        };
        match widget.compute_bounds(window) {
            Some(b) => line.push_str(&format!(
                ", {name} y={:.0}..{:.0} h={:.0}",
                b.y(),
                b.y() + b.height(),
                b.height()
            )),
            None => line.push_str(&format!(", {name} unmapped")),
        }
    }
    if let Some(row) = found("run-bar") {
        line.push_str(&row_children(&row));
    }
    // A `set_visible(false)` bar is in the tree with a zero box, so print the mapped state too.
    for name in CUT_TRACKS {
        let Some(widget) = found(name) else { continue };
        match widget.compute_bounds(window) {
            Some(b) => line.push_str(&format!(
                ", {name} y={:.0}..{:.0} h={:.0} shown={}",
                b.y(),
                b.y() + b.height(),
                b.height(),
                widget.is_visible()
            )),
            None => line.push_str(&format!(", {name} unmapped shown={}", widget.is_visible())),
        }
        // A pane taller than its children's allocation pushes its last child (badge 31) past the window's edge.
        if name == "cut-bottom" {
            if let Some(parent) = widget.parent() {
                for child in parent
                    .observe_children()
                    .iter::<glib::Object>()
                    .filter_map(Result::ok)
                    .filter_map(|c| c.downcast::<gtk::Widget>().ok())
                {
                    let tail = match child.compute_bounds(window) {
                        Some(b) => format!(
                            "\n           PAGE {} y={:.0}..{:.0} h={:.0} shown={}",
                            child.widget_name(),
                            b.y(),
                            b.y() + b.height(),
                            b.height(),
                            child.is_visible()
                        ),
                        None => format!("\n           PAGE {} unmapped", child.widget_name()),
                    };
                    line.push_str(&tail);
                }
            }
        }
        if name == "cut-bottom" {
            for child in widget
                .observe_children()
                .iter::<glib::Object>()
                .filter_map(Result::ok)
                .filter_map(|c| c.downcast::<gtk::Widget>().ok())
            {
                let tail = match child.compute_bounds(window) {
                    Some(b) => format!(
                        "\n           {} y={:.0}..{:.0} h={:.0} shown={}",
                        child.widget_name(),
                        b.y(),
                        b.y() + b.height(),
                        b.height(),
                        child.is_visible()
                    ),
                    None => format!(
                        "\n           {} unmapped shown={}",
                        child.widget_name(),
                        child.is_visible()
                    ),
                };
                line.push_str(&tail);
            }
        }
    }
    // A wrong split and a page minimum that swallows the band look identical in the PNG.
    if let Some(paned) = found("main-divider").and_then(|w| w.downcast::<gtk::Paned>().ok()) {
        line.push_str(&format!(
            ", divider pos={} of {}",
            paned.position(),
            paned.height()
        ));
        // What the halves were given: `pos` alone cannot tell a correct split from a clamped one.
        for (which, child) in [("page", paned.start_child()), ("band", paned.end_child())] {
            if let Some(child) = child {
                line.push_str(&format!(
                    ", {which} h={} min={}",
                    child.height(),
                    child.measure(gtk::Orientation::Vertical, -1).0
                ));
            }
        }
        if let Some(log) = found("log-expander").and_then(|w| w.downcast::<gtk::Expander>().ok()) {
            line.push_str(&format!(", log open={}", log.is_expanded()));
        }
    }
    Some(line)
}
