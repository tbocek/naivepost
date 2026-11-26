//! §03-shell §1's bottom band (run-bar row and log expander), measured where drawn, and how tall it rests.

use adw::prelude::*;
use gtk4 as gtk;

/// The band's resting height: the run-bar row plus the log expander's header, nothing else.
pub fn height_px(run_row: &gtk::Widget, log: &gtk::Expander) -> i32 {
    let row = run_row.measure(gtk::Orientation::Vertical, -1).0;
    // An expander's `measure` reports its OPEN height; the collapsed header is the label widget's own height.
    let header = log
        .label_widget()
        .map(|label| label.measure(gtk::Orientation::Vertical, -1).0)
        .unwrap_or_default();
    (row + header + crate::ui::margins::BAR_SPACING_PX).max(1)
}

pub fn height_ask(run_row: &gtk::Widget, log: &gtk::Expander) -> i32 {
    if log.is_expanded() {
        return band_px(run_row, log);
    }
    height_px(run_row, log)
}

pub fn band_px(run_row: &gtk::Widget, log: &gtk::Expander) -> i32 {
    let collapsed = height_px(run_row, log);
    if !log.is_expanded() {
        return collapsed;
    }
    // §10: the open log asks for this, but its scroller's minimum is `LOG_MIN_BODY_PX`, so it gives way.
    collapsed + super::window_bench::LOG_OPEN_PX
}

pub fn opened_px(divider: &gtk::Paned) -> Option<i32> {
    let bottom = divider.end_child()?;
    let log = super::window_divider::find_in(&bottom, "log-expander")?
        .downcast::<gtk::Expander>()
        .ok()?;
    // Collapsed is `rest_split`'s case; asking here would move a shot that never opened its log.
    if !log.is_expanded() {
        return None;
    }
    let run_row = bottom.first_child()?;
    let total = divider.height();
    if total <= 1 {
        return None;
    }
    let body = band_px(&run_row, &log).clamp(1, total - 1);
    bottom.set_size_request(-1, body - crate::ui::margins::BAR_MARGINS_PX);
    let band = body;
    let reposition = |divider: &gtk::Paned| {
        divider.set_position(rest_position(divider.height(), band));
    };
    reposition(divider);
    for _ in 0..3 {
        let context = gtk::glib::MainContext::default();
        for _ in 0..16 {
            while context.pending() {
                context.iteration(false);
            }
        }
        reposition(divider);
    }
    Some(band)
}

/// Clamped inside the paned: a tiny window has no room for both halves.
pub fn rest_position(total: i32, band: i32) -> i32 {
    (total - band).clamp(0, total)
}

pub fn bounds_in_window_for_test(
    window: &gtk::Widget,
    named: &str,
) -> Option<(f64, f64, f64, f64)> {
    let widget = crate::ui::window::find_widget_by_name(window, named)?;
    let rect = widget.compute_bounds(window)?;
    Some((
        rect.x() as f64,
        rect.y() as f64,
        rect.width() as f64,
        rect.height() as f64,
    ))
}

pub fn is_on_screen_for_test(window: &gtk::Widget, named: &str) -> bool {
    let Some((x, y, w, h)) = bounds_in_window_for_test(window, named) else {
        return false;
    };
    let (win_w, win_h) = (window.width() as f64, window.height() as f64);
    w > 0.0 && h > 0.0 && x >= -0.5 && y >= -0.5 && x < win_w && y < win_h
}
