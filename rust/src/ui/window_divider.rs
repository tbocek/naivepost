//! §03-shell §1: page and bottom bar are two halves of a draggable divider; collapsing the log expander
//! returns its height to the page.

use adw::prelude::*;
use gtk4 as gtk;

/// The starting split in pixels of page height; never a floor, the user's drag replaces it.
const START_PAGE_PX: i32 = 480;

pub fn install(
    into: &gtk::Box,
    page: &gtk::Widget,
    run_row: &gtk::Widget,
    readout_row: &gtk::Widget,
    log: &gtk::Widget,
) {
    let divider = gtk::Paned::new(gtk::Orientation::Vertical);
    divider.set_widget_name("main-divider");
    divider.set_wide_handle(false);
    // Neither half shrinks: a shrinkable page is crushed to its floor and the band takes the rest. Needs
    // `set_vhomogeneous(false)` in `window.rs`, or every tab's minimum is charged to the page.
    let log = log
        .downcast_ref::<gtk::Expander>()
        .expect("the log is an expander")
        .clone();
    divider.set_shrink_start_child(false);
    divider.set_shrink_end_child(false);
    // The page takes the EXTRA height, the band keeps its own (§1).
    divider.set_resize_start_child(true);
    divider.set_start_child(Some(page));
    page.set_vexpand(true);
    // The band does not expand: a paned hands its leftover to the halves that do.
    let bottom = bottom_of(run_row, &log.upcast_ref::<gtk::Widget>().clone());
    // The band asks for the collapsed two rows (the collapsed body is hidden); an open log gets room from the handle.
    bottom.set_size_request(
        -1,
        super::window_shot::height_ask(run_row, &log) - crate::ui::margins::BAR_MARGINS_PX,
    );
    let log = log
        .downcast_ref::<gtk::Expander>()
        .expect("the log is an expander")
        .clone();
    let run_row_held = run_row.clone();
    run_row
        .downcast_ref::<gtk::Box>()
        .expect("the run bar is a horizontal box")
        .append(readout_row);
    divider.set_resize_start_child(true);
    divider.set_end_child(Some(&bottom));
    into.append(&divider);
    // Every resting ask reads the band at that moment; before the first allocation the collapsed band is the guess.
    divider.set_position(START_PAGE_PX);
    // `set_position` alone never changes the children's asks, so the ask moves with the log toggle.
    connect_band_rest(&divider, &run_row_held, &log);
    // Once more at the real size: an unmapped paned answers 1 px, and headless nothing resizes after the map.
    connect_first_allocation(&divider);
    // And on every later resize, so a growing window gives the extra to the page, not blank space under the log.
    connect_every_layout(&divider);
}

/// Re-ask the resting split the first time the paned is allocated a real height, then never again.
fn connect_first_allocation(divider: &gtk::Paned) {
    let asked = std::rc::Rc::new(std::cell::Cell::new(false));
    // A one-shot idle: `connect_realize` fires before the allocation, and `notify::height` never runs headless.
    let held = divider.clone();
    glib::idle_add_local_once(move || {
        if held.height() <= 1 || asked.get() {
            return;
        }
        asked.set(true);
        rest_split(&held);
    });
}

/// Re-ask the resting split whenever the window is laid out at a new height (the surface's `layout` signal).
fn connect_every_layout(divider: &gtk::Paned) {
    let seen = std::rc::Rc::new(std::cell::Cell::new(0));
    let share = std::rc::Rc::new(std::cell::Cell::new(0.0_f64));
    divider.connect_position_notify({
        let (seen, share) = (seen.clone(), share.clone());
        move |d| {
            let height = d.height();
            if height > 1 && height == seen.get() && open_log(d).is_some() {
                share.set(f64::from(height - d.position()) / f64::from(height));
            }
        }
    });
    divider.connect_realize(move |d| {
        let Some(surface) = d.native().and_then(|native| native.surface()) else {
            return;
        };
        let held = d.downgrade();
        let (seen, share) = (seen.clone(), share.clone());
        surface.connect_layout(move |_, _, _| {
            let Some(d) = held.upgrade() else { return };
            let height = d.height();
            // Only a height not seen yet: the re-ask moves the handle, which lays the window out again.
            if height <= 1 || seen.get() == height {
                return;
            }
            seen.set(height);
            collapse_without_room(&d);
            match open_log(&d) {
                Some((run_row, log)) if share.get() > 0.0 => {
                    let kept = (share.get() * f64::from(height)).round() as i32;
                    let band = kept
                        .max(super::window_shot::band_px(&run_row, &log))
                        .clamp(1, height - 1);
                    d.set_position(super::window_shot::rest_position(height, band));
                    crate::ui::window_run_scroller::hand_the_free_width_to(&run_row);
                }
                _ => rest_split(&d),
            }
        });
    });
}

/// Too little room for an open log: it collapses on the next idle (this runs mid-layout); header and run bar stay.
fn collapse_without_room(divider: &gtk::Paned) {
    let held = divider.clone();
    glib::idle_add_local_once(move || {
        let Some((run_row, log)) = open_log(&held) else {
            return;
        };
        let Some(page) = held.start_child() else {
            return;
        };
        let page_floor = page.measure(gtk::Orientation::Vertical, -1).0;
        let rows = super::window_shot::height_px(&run_row, &log);
        if held.height() > 1
            && held.height() - page_floor - rows < super::window_bench::LOG_MIN_BODY_PX
        {
            log.set_expanded(false);
        }
    });
}

fn open_log(divider: &gtk::Paned) -> Option<(gtk::Widget, gtk::Expander)> {
    let bottom = divider.end_child()?;
    let log = find_in(&bottom, "log-expander")?
        .downcast::<gtk::Expander>()
        .ok()?;
    if !log.is_expanded() {
        return None;
    }
    Some((bottom.first_child()?, log))
}

/// §1's resting split: the band keeps its height for the log's state and the page takes the rest.
pub fn rest_split(divider: &gtk::Paned) {
    let Some(bottom) = divider.end_child() else {
        return;
    };
    let Some(log) =
        find_in(&bottom, "log-expander").and_then(|w| w.downcast::<gtk::Expander>().ok())
    else {
        return;
    };
    let Some(run_row) = bottom.first_child() else {
        return;
    };
    // No open-height size request (a request is a floor): the handle alone does the work, at `total − band`.
    let total = divider.height();
    if total <= 1 {
        return;
    }
    // Clamped: `set_position` panics when its range is inverted.
    let band = super::window_shot::band_px(&run_row, &log).clamp(1, total - 1);
    divider.set_position(super::window_shot::rest_position(total, band));
    // The run-bar row now has a width, so the progress bar's ask is re-made from it (§1 badge 13).
    crate::ui::window_run_scroller::hand_the_free_width_to(&run_row);
}

pub(crate) fn find_in(node: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if node.widget_name() == name {
        return Some(node.clone());
    }
    for child in node
        .observe_children()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
    {
        if let Some(widget) = child
            .downcast_ref::<gtk::Widget>()
            .and_then(|w| find_in(w, name))
        {
            return Some(widget);
        }
    }
    None
}

/// Re-ask the resting split whenever the log opens or closes.
fn connect_band_rest(divider: &gtk::Paned, run_row: &gtk::Widget, log: &gtk::Expander) {
    divider.connect_realize({
        let (d, run_row, log) = (divider.clone(), run_row.clone(), log.clone());
        move |_d| {
            let total = d.height().max(1);
            d.set_position(super::window_shot::rest_position(
                total,
                crate::ui::window_shot::height_ask(&run_row, &log),
            ));
        }
    });
    log.connect_expanded_notify({
        let (d, run_row) = (divider.clone(), run_row.clone());
        move |l| {
            let total = d.height().max(1);
            let band = if l.is_expanded() {
                collapse_without_room(&d);
                super::window_shot::band_px(&run_row, l)
            } else {
                crate::ui::window_shot::height_ask(&run_row, l)
            };
            d.set_position(super::window_shot::rest_position(total, band));
        }
    });
}

fn bottom_of(run_row: &gtk::Widget, log: &gtk::Widget) -> gtk::Box {
    // 03-shell §1: 8 px between run row and log header, 8 px under the divider, 12 px from the other edges.
    let bottom = gtk::Box::new(gtk::Orientation::Vertical, crate::ui::margins::BAR_GAP_PX);
    bottom.set_widget_name("bottom-bar");
    bottom.set_margin_top(crate::ui::margins::BAR_TOP_PX);
    bottom.set_margin_bottom(crate::ui::margins::BAR_EDGE_PX);
    bottom.set_margin_start(crate::ui::margins::BAR_EDGE_PX);
    bottom.set_margin_end(crate::ui::margins::BAR_EDGE_PX);
    bottom.append(run_row);
    bottom.append(log);
    bottom
}
