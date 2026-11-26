//! §05-cut#1-screen: the Cut page's own order (`spec/inventory/cut.md` §A / §1) — preview beside the reading column,
//! then toolbar, tracks, scrollbar, status. Re-parents what `window.rs` built, so names and handlers survive.

use adw::prelude::*;
use gtk4 as gtk;

const BELOW_PANED: [&str; 5] = [
    "cut-toolbar",
    "track-layers",
    "selection-row",
    "camera-rows",
    "fold-all-holder",
];

const HELD_UNSEEN: [&str; 3] = ["selection-row", "camera-rows", "fold-all-holder"];

const NO_FILL: [&str; 2] = ["cut-form-frame", "selection-row"];

/// The toolbar spans the page's width: with `halign(Start)` it stopped at its groups' natural widths and clipped them.
const TOOLBAR_SPANS_PAGE: bool = true;

const PREVIEW: &str = "preview-panel";
fn form_names(page: &str) -> Vec<String> {
    [
        "zoom",
        "speed",
        "text",
        "svg",
        "volume",
        "label",
        "audioshift",
    ]
    .into_iter()
    .map(|kind| format!("{kind}-form-{page}"))
    .chain(std::iter::once("insert-form".to_string()))
    .collect()
}

/// §A's opening width for the left/right divider (`paned 660/380`).
pub const SELF_SPLIT_PREVIEW_PX: i32 = 660;

pub const SELF_SPLIT_TOP_PX: i32 = 380;

/// §A's "GtkPicture contain-fit, min height 160"; the panel is built at 135 and grows once the pane offers more.
pub const PREVIEW_FLOOR_H: f64 = 160.0;

/// `cut-bottom`'s minimum height: a `Paned` will not place its handle past its end child's minimum, so on a short
/// window the picture gives, not the tape.
pub const CUT_BOTTOM_FLOOR_PX: i32 = 196;

/// An ask above [`SELF_SPLIT_TOP_PX`] becomes the start-pane minimum, the handle clamps, and §1's first reading clips.
pub fn preview_ask_ceiling(pane_h: i32) -> i32 {
    pane_h.clamp(1, SELF_SPLIT_TOP_PX)
}

const PANED_HANDLE_GAP_PX: i32 = 1;

fn cut_bottom_floor_px(band_ask: i32) -> i32 {
    band_ask
        + (cut_toolbar_min_px() + CUT_TRACK_GAP_PX * 2 + scrollbar_ask_px())
            .max(CUT_BOTTOM_FLOOR_PX - band_ask)
}

fn cut_toolbar_min_px() -> i32 {
    TOOLBAR_ASK_PX
}

const TOOLBAR_ASK_PX: i32 = 34;
const CUT_TRACK_GAP_PX: i32 = 4;
const SCROLLBAR_ASK_PX: i32 = 14;

fn scrollbar_ask_px() -> i32 {
    SCROLLBAR_ASK_PX
}

/// Below what the idle readings cost, the column opened on its tail, the first reading above the visible edge.
pub const IDLE_ROWS_MIN_HEIGHT: i32 = ROW_PITCH_PX * IDLE_ROW_COUNT as i32;
const ROW_PITCH_PX: i32 = 29;
pub const IDLE_ROW_COUNT: usize = 7;
pub const FORM_COLUMN_MIN_W: i32 = 300;
pub const FORM_COLUMN_MIN_H: i32 = IDLE_ROWS_MIN_HEIGHT + COLUMN_FRAME_PX;
const COLUMN_FRAME_PX: i32 = 40;
/// Uncapped, the scroller asked for the whole page and pushed the tracks down.
const IDLE_ROWS_CAP_H: i32 = 300;

pub fn arrange(page_box: &gtk::Box, window: &adw::ApplicationWindow) {
    arrange_priced(
        page_box,
        crate::ui::cut_tracks::idle_band_height(),
        Some(window),
    );
}

pub fn arrange_priced(page_box: &gtk::Box, band_ask: i32, window: Option<&adw::ApplicationWindow>) {
    let pane_floor_px = cut_bottom_floor_px(band_ask);
    let title_row = match page_box.first_child() {
        Some(first) => first,
        None => return,
    };
    let page = crate::shell::Page::Cut.label();
    let forms = form_names(page);
    let mut wanted: Vec<String> = vec!["cut-form-frame".to_string(), "track-scrollbar".to_string()];
    wanted.push(PREVIEW.to_string());
    wanted.extend(forms.iter().cloned());
    wanted.extend(BELOW_PANED.iter().map(|name| name.to_string()));
    let detached = detach(page_box, &wanted);
    let fold_all = page_box
        .observe_children()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
        .find(|child| child.widget_name() == "fold-all-holder");
    if let Some(strip) = page_box
        .observe_children()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
        .find(|child| child.widget_name() == "track-strip")
    {
        strip.set_visible(false);
    }
    let mut detached = detached;
    if let Some(holder) = &fold_all {
        page_box.remove(holder);
        detached.push(holder.clone());
    }

    let preview = detached
        .iter()
        .find(|w| w.widget_name() == PREVIEW)
        .cloned();
    // The scroller vexpands by design, which inside a paned asked for the whole page's height.
    let form_frame = detached
        .iter()
        .find(|w| w.widget_name() == "cut-form-frame")
        .cloned();
    if let Some(frame) = &form_frame {
        frame.set_vexpand(false);
        frame.set_hexpand(false);
        frame.set_size_request(FORM_COLUMN_MIN_W, FORM_COLUMN_MIN_H);
        if let Some(scroller) = frame
            .observe_children()
            .iter::<glib::Object>()
            .filter_map(Result::ok)
            .filter_map(|child| child.downcast::<gtk::ScrolledWindow>().ok())
            .find(|child| child.widget_name() == "cut-form-scroller")
        {
            scroller.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
            scroller.set_vexpand(false);
            let rows_h = IDLE_ROWS_MIN_HEIGHT.max(idle_rows_height(frame));
            scroller.set_min_content_height(rows_h);
            scroller.set_max_content_height(IDLE_ROWS_CAP_H.max(rows_h));
            // The ask goes on the scroller alone: on the frame it is charged to the page box and the page scrolls
            // (§1). Capped here, not after the map, to fit §A's 380 px opening: a headless window is allocated once.
            frame.set_valign(gtk::Align::Start);
            frame.set_size_request(
                FORM_COLUMN_MIN_W,
                (rows_h + COLUMN_FRAME_PX).min(SELF_SPLIT_TOP_PX),
            );
            scroller.set_propagate_natural_height(true);
            if let Some(window) = window {
                crate::ui::cut_form_frame::scroll_to_top(window);
            }
            rest_scroll_once(&scroller);
        }
        if let Some(grid) = frame
            .observe_children()
            .iter::<glib::Object>()
            .filter_map(Result::ok)
            .filter_map(|child| child.downcast::<gtk::Grid>().ok())
            .find(|grid| grid.widget_name() == "cut-form")
        {
            grid.set_halign(gtk::Align::Fill);
            grid.set_hexpand(true);
        }
    }
    // Hidden holders still cost 4 px box spacing, so they stay in the page box; only the readings come into the paned.
    let mut form_widgets: Vec<gtk::Widget> = Vec::new();
    if let Some(readings) = form_frame {
        // §A's one column: the scroller holds either the idle rows or a form body, so holders go inside it.
        let body = find_named_box(&readings, crate::ui::cut_form_frame::BODY_NAME);
        for name in &forms {
            if let Some(holder) = detached.iter().find(|w| &w.widget_name() == name) {
                holder.set_hexpand(false);
                // A `Grid` keeps children privately, so the holder goes into the frame where a tree walk finds it.
                if let Some(body) = &body {
                    body.append(holder);
                }
            }
        }
        form_widgets.push(readings);
    }
    let forms = form_widgets;
    if preview.is_none() && forms.is_empty() {
        return;
    }
    let split = gtk::Paned::new(gtk::Orientation::Horizontal);
    split.set_widget_name("cut-top");
    split.set_wide_handle(false);
    split.set_hexpand(true);
    split.set_vexpand(false);
    if let Some(preview) = &preview {
        split.set_start_child(Some(preview));
        split.set_resize_start_child(true);
        // §A: only the layout grows; drag fractions are measured against the panel's declared pin, not an allocation.
        preview.set_vexpand(true);
        preview.set_valign(gtk::Align::Fill);
        preview.set_hexpand(true);
        preview.set_halign(gtk::Align::Fill);
    }
    if !forms.is_empty() {
        // Resize on the end child with shrink off makes GTK honour the column's pinned width.
        split.set_end_child(Some(&forms[0]));
        split.set_resize_end_child(true);
        split.set_shrink_end_child(false);
    }
    let vsplit = gtk::Paned::new(gtk::Orientation::Vertical);
    vsplit.set_widget_name("cut-page-split");
    vsplit.set_wide_handle(false);
    vsplit.set_vexpand(true);
    vsplit.set_start_child(Some(&split));
    vsplit.set_resize_start_child(true);
    vsplit.set_shrink_start_child(false);
    // `cut-top` asks for less than 380 px, so both panes must be allowed to grow or the divider never reaches 380.
    split.set_vexpand(true);
    vsplit.set_position(SELF_SPLIT_TOP_PX);
    // A `gtk::Paned` clamps its position into `[start minimum, height − end minimum]` and §1 forbids page scrolling, so
    // the pixels come out of the picture: the bottom floor is the tape plus toolbar and bar.
    vsplit.set_size_request(
        -1,
        SELF_SPLIT_TOP_PX
            + pane_floor_px
            + PANED_HANDLE_GAP_PX
            + 2 * crate::ui::margins::DIVIDER_GAP_PX,
    );
    let bottom = gtk::Box::new(gtk::Orientation::Vertical, 4);
    bottom.set_widget_name("cut-bottom");
    // Not `vexpand`: a Paned shares leftover between expanding children, and the handle settled at 29 px.
    bottom.set_valign(gtk::Align::Fill);
    // Without a minimum the `DrawingArea` clips the wave rows; the floor comes from `cut_tracks`.
    bottom.set_size_request(-1, pane_floor_px);

    vsplit.set_end_child(Some(&bottom));
    page_box.insert_child_after(&vsplit, Some(&title_row));
    // One pair of rules for the start half: a second `set_resize_start_child(false)` cancels the `true`.
    split.set_position(SELF_SPLIT_PREVIEW_PX);
    split.set_resize_start_child(true);
    split.set_shrink_start_child(false);
    // §A's 380 px is an opening and the ask above was clamped for lack of height: re-ask at every allocation.
    rest_opening_once(&vsplit);

    for name in BELOW_PANED {
        if let Some(widget) = detached.iter().find(|w| w.widget_name() == name).cloned() {
            widget.set_hexpand(TOOLBAR_SPANS_PAGE || !NO_FILL.contains(&name));
            widget.set_halign(gtk::Align::Fill);
            widget.set_visible(!HELD_UNSEEN.contains(&name));
            bottom.append(&widget);
        }
    }
    if let Some(bar) = detached
        .iter()
        .find(|w| w.widget_name() == "track-scrollbar")
        .cloned()
    {
        bottom.append(&bar);
    }
    vsplit.set_shrink_start_child(true);
    vsplit.set_resize_end_child(false);
    vsplit.set_shrink_end_child(false);
    if let Some(panel) = preview.as_ref() {
        crate::ui::cut_preview_panel::grow_to(
            panel
                .downcast_ref::<gtk::Widget>()
                .expect("the preview panel is a widget"),
            crate::ui::window::PREVIEW_PANEL_W,
            PREVIEW_FLOOR_H,
        );
    }
}

fn idle_rows_height(frame: &gtk::Widget) -> i32 {
    find_grid(frame)
        .map(|grid| grid.measure(gtk::Orientation::Vertical, -1).0)
        .unwrap_or(0)
}

fn find_named_box(node: &gtk::Widget, name: &str) -> Option<gtk::Box> {
    if node.widget_name() == name {
        return node.downcast_ref::<gtk::Box>().cloned();
    }
    node.observe_children()
        .iter::<glib::Object>()
        .flatten()
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
        .find_map(|child| find_named_box(&child, name))
}

fn find_grid(node: &gtk::Widget) -> Option<gtk::Grid> {
    if node.widget_name() == "cut-form" {
        return node.downcast_ref::<gtk::Grid>().cloned();
    }
    for child in node.observe_children().iter::<glib::Object>().flatten() {
        if let Some(grid) = find_grid(child.downcast_ref::<gtk::Widget>()?) {
            return Some(grid);
        }
    }
    None
}

fn detach(page_box: &gtk::Box, names: &[String]) -> Vec<gtk::Widget> {
    let mut found: Vec<gtk::Widget> = Vec::new();
    let mut node = page_box.first_child();
    while let Some(child) = node {
        node = child.next_sibling();
        if names.iter().any(|name| &child.widget_name() == name)
            && child.parent().as_ref() == Some(&page_box.clone().upcast::<gtk::Widget>())
        {
            page_box.remove(&child);
            found.push(child);
        }
    }
    let mut ordered: Vec<gtk::Widget> = Vec::with_capacity(found.len());
    for name in names {
        if let Some(widget) = found.iter().find(|w| &w.widget_name() == name) {
            ordered.push(widget.clone());
        }
    }
    ordered
}

pub fn rest_scroll_once(scroller: &gtk::ScrolledWindow) {
    crate::ui::settle::once_sized(
        "the form column at the top of its readings",
        scroller,
        |scroller| {
            crate::ui::cut_form_frame::scroll_to_top_of(scroller);
        },
    );
}

/// `set_position` clamps, and before the first allocation the paned is 1 px tall.
pub fn rest_opening_once(divider: &gtk::Paned) {
    crate::ui::settle::once_sized("the Cut page's split at its opening", divider, |divider| {
        divider.set_position(divider.height().max(SELF_SPLIT_TOP_PX));
    });
}
