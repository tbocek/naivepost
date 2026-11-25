//! F2.10's own picture — `spec/img/05-rows.png`: TWO recordings running at the same time, one row each.

use std::path::Path;

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::cut_line;
use crate::snapshot_face::seed_snapshot_frame;
use crate::timeline::Recording;
use crate::ui;
use crate::ui::window::find_widget_by_name;

/// Badge 1 names it "camera 1 (17-25-06, 0:00–0:37)"; footage names carry `YYYY-MM-DD_HH-MM-SS` (§1).
pub const CAM1: &str = "2026-09-16_17-25-06";
pub const CAM2: &str = "2026-09-16_17-25-45";
pub const CAM2_SHIFT: f64 = -19.0;
pub const CAM2_STAMP: f64 = 39.0;
pub const CAM2_FILE_SECOND: f64 = -14.0;

pub const PREVIEW_SHOT_W: f64 = 240.0;
pub const PREVIEW_SHOT_H: f64 = 160.0;
pub const SHOT_TRACKS_W: i32 = 1200;
pub const SHOT_TRACKS_H: i32 = 170;
pub const SHOT_SPLIT_POS: i32 = 160;

pub const SHOT_UPPER_CAP_H: i32 = 200;
pub const SHOT_LOWER_CAP_H: i32 = 470;
pub const SHOT_SCROLL_DOWN: f64 = 900.0;
pub const SHELL_PAGE_PX: i32 = 560;
/// Inside the overlap, so the watch sentence is owed (badge 7) and the preview has a kept scene.
pub const LINE_T: f64 = 25.0;
/// What the band's red line paints (`band_scene_for` reads the player, not the line state).
pub const LINE_PLAYHEAD: f64 = 25.0;

fn recordings() -> Vec<Recording> {
    vec![
        Recording {
            base: CAM1.to_string(),
            start: 0.0,
            end: 37.0,
        },
        Recording {
            base: CAM2.to_string(),
            start: CAM2_STAMP + CAM2_SHIFT,
            end: CAM2_STAMP + CAM2_SHIFT + 37.0,
        },
    ]
}

/// One kept scene, 0–37, from camera 1 (badge 6), with the microphone under it and camera 2's shift.
fn figure() -> cut::Cut {
    cut::Cut {
        segs: vec![cut::Seg {
            s: 0.0,
            e: 37.0,
            cam: 0,
            ..Default::default()
        }],
        shift: [(CAM2.to_string(), CAM2_SHIFT)].into_iter().collect(),
        ..Default::default()
    }
}

pub const SHOT_ROWS: [&str; 2] = ["camera-row-1", "camera-row-2"];

pub fn row_top(window: &adw::ApplicationWindow, name: &str) -> Option<i32> {
    let row: usize = name
        .strip_prefix("camera-row-")?
        .parse::<usize>()
        .ok()?
        .checked_sub(1)?;
    let scene = crate::ui::cut_view::band_scene_for();
    if row >= scene.row_count.max(1) {
        return None;
    }
    let band = find_widget_by_name(window.upcast_ref(), "track-band")?;
    let native = band.native()?;
    // Into the native: GTK's documented walk to the painted surface `write_png` captures.
    #[allow(deprecated)] // the shot's own walk; gtk 4.12's replacement needs a surface node
    let (_, band_top) = band.translate_coordinates(&native, 0.0, 0.0)?;
    let rows = crate::ui::cut_tracks::rows_for_press(&scene);
    Some((band_top + rows.pictures + row as f64 * rows.row_h) as i32)
}

/// Through its `gtk::Adjustment`, as a wheel does (the shell wraps every page in `page-scroll-‹tab›`).
pub fn scroll_page(window: &adw::ApplicationWindow, dy: f64) {
    let Some(scroller) = page_scroller(window) else {
        return;
    };
    let adjustment = scroller.vadjustment();
    let top = (adjustment.upper() - adjustment.page_size()).max(0.0);
    adjustment.set_value((adjustment.value() + dy).clamp(0.0, top));
    crate::snapshot_face::pump_context(32);
}

/// Printed by `stage`: "the rows are in the frame" is a claim about the scroll position too.
pub fn scroll_value(window: &adw::ApplicationWindow) -> f64 {
    let adjustment = page_scroller(window).map(|s| s.vadjustment());
    let (value, upper, page) = match adjustment {
        Some(a) => (a.value(), a.upper(), a.page_size()),
        None => return 0.0,
    };
    println!("scroll value {value:.0} of upper {upper:.0} page {page:.0}");
    value
}

pub fn scroll_travel(window: &adw::ApplicationWindow) -> f64 {
    page_scroller(window).map_or(0.0, |scroller| {
        let adjustment = scroller.vadjustment();
        (adjustment.upper() - adjustment.page_size()).max(0.0)
    })
}

pub fn raise_shell_split(window: &adw::ApplicationWindow, page_px: i32) {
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
    let Some(bottom) = find_run_row(window.upcast_ref()) else {
        return;
    };
    let mut candidate = bottom.parent();
    while let Some(paned) = candidate {
        let holds = paned
            .observe_children()
            .iter::<glib::Object>()
            .filter_map(Result::ok)
            .any(|child| child == bottom.clone().upcast::<glib::Object>());
        if holds {
            if let Some(split) = paned.downcast_ref::<gtk::Paned>() {
                split.set_position(page_px);
            }
            break;
        }
        candidate = paned.parent();
    }
    crate::snapshot_face::pump_context(32);
}

fn page_scroller(window: &adw::ApplicationWindow) -> Option<gtk::ScrolledWindow> {
    ["page-scroll-Cut"]
        .iter()
        .find_map(|name| find_widget_by_name(window.upcast_ref(), name))
        .and_then(|widget| widget.downcast::<gtk::ScrolledWindow>().ok())
}

/// True when the band `shot_top`..`shot_top + shot_height` reaches every one of [`SHOT_ROWS`] in `window`:
pub fn shot_covers(window: &adw::ApplicationWindow, shot_top: i32, shot_height: i32) -> bool {
    let bottom = shot_top + shot_height;
    SHOT_ROWS.iter().all(|name| {
        row_place(window, name)
            .is_some_and(|(top, painted)| top >= shot_top && top < bottom && painted)
    })
}

fn row_place(window: &adw::ApplicationWindow, name: &str) -> Option<(i32, bool)> {
    let band = find_widget_by_name(window.upcast_ref(), "track-band")?;
    let top = row_top(window, name)?;
    let painted = top >= 0 && top < window.height() && band.height() > 0;
    Some((top, painted))
}

fn page_tops(window: &adw::ApplicationWindow) -> Vec<String> {
    [
        "preview-panel",
        "cut-toolbar",
        "track-layers",
        "track-strip",
        "selection-row",
        "camera-rows",
    ]
    .iter()
    .filter_map(|name| row_top(window, name).map(|top| format!("{name} y={top}")))
    .collect()
}

pub fn row_tops(window: &adw::ApplicationWindow) -> [i32; 2] {
    [
        row_top(window, SHOT_ROWS[0]).unwrap_or(i32::MAX),
        row_top(window, SHOT_ROWS[1]).unwrap_or(i32::MAX),
    ]
}

pub fn rows_in_order(window: &adw::ApplicationWindow) -> Option<bool> {
    let first = row_top(window, SHOT_ROWS[0])?;
    let second = row_top(window, SHOT_ROWS[1])?;
    Some(first < second)
}

pub fn stage(window: &adw::ApplicationWindow, dir: &Path) -> Vec<String> {
    if let Some(panel) = ui::find_source_widget(window, "preview-panel") {
        crate::ui::cut_preview_panel::grow_to(&panel, PREVIEW_SHOT_W, PREVIEW_SHOT_H);
        panel.set_size_request(PREVIEW_SHOT_W as i32, PREVIEW_SHOT_H as i32);
        panel.set_vexpand(false);
    }
    // Keep §A's opening width: headless GTK settles a paned at its minima.
    if let Some(top) = find_widget_by_name(window.upcast_ref(), "cut-top")
        .and_then(|widget| widget.downcast::<gtk::Paned>().ok())
    {
        top.set_position(crate::ui::cut_page_layout::SELF_SPLIT_PREVIEW_PX);
    }
    // The tape gets a short box: left alone it takes every pixel of the lower pane.
    if let Some(layers) = find_widget_by_name(window.upcast_ref(), "track-layers") {
        layers.set_size_request(SHOT_TRACKS_W, SHOT_TRACKS_H);
        layers.set_vexpand(false);
    }
    if let Some(band) = find_widget_by_name(window.upcast_ref(), "track-band") {
        band.set_size_request(-1, SHOT_TRACKS_H);
    }
    if let Some(paned) = find_widget_by_name(window.upcast_ref(), "cut-page-split")
        .and_then(|widget| widget.downcast::<gtk::Paned>().ok())
    {
        paned.set_position(SHOT_SPLIT_POS);
        // Both panes capped, or the leftover height goes to the picture and the rows stay below the frame.
        paned.set_size_request(-1, SHOT_UPPER_CAP_H);
        if let Some(end) = paned.end_child() {
            end.set_size_request(-1, SHOT_LOWER_CAP_H);
        }
    }
    // Declared before the seed, so the seed cannot trade these spans for its segments' (`SESSION_DECLARED`).
    ui::set_session_recordings(&recordings());

    ui::seed_review_cut(&figure());
    // The band paints the preview's playhead, so `set_line_position` alone draws no red line.
    ui::set_playhead(window, LINE_PLAYHEAD);
    seed_snapshot_frame(dir, CAM2, CAM2_FILE_SECOND);
    seed_snapshot_frame(dir, CAM1, LINE_T);
    ui::cut_picture::set_preview_camera_base(CAM2);
    ui::cut_picture::set_snapshot_dir(dir);
    ui::set_line_position(window, cut_line::LinePos { t: LINE_T });
    let watched = ui::press_watch_row(window, 1).unwrap_or_default();
    ui::refresh_camera_rows(window);
    // The page does not scroll (a `Never` vertical policy, §1), so [`scroll_page`] lands on 0.
    crate::snapshot_face::pump_context(32);
    raise_shell_split(window, SHELL_PAGE_PX);
    scroll_page(window, SHOT_SCROLL_DOWN);
    crate::snapshot_face::pump_context(32);
    raise_shell_split(window, SHELL_PAGE_PX);
    scroll_page(window, SHOT_SCROLL_DOWN);
    crate::snapshot_face::pump_context(32);
    ui::refresh_camera_rows(window);

    let plate = |name: &str| {
        find_widget_by_name(window.upcast_ref(), name)
            .and_then(|widget| widget.downcast::<gtk::Button>().ok())
            .map(|button| button.label().unwrap_or_default().to_string())
            .unwrap_or_else(|| format!("<{name} missing>"))
    };
    vec![
        format!("plate 1 {}", plate("watch-row-1")),
        format!("plate 2 {}", plate("watch-row-2")),
        format!("line {:.2}", LINE_T),
        format!(
            "scrolled {:.0}/{:.0} px",
            scroll_value(window),
            scroll_travel(window)
        ),
        page_tops(window).join(" "),
        watched,
    ]
}
