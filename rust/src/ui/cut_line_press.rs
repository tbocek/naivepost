//! F2.4 S1/S1b — one press on the painted band, read where it actually landed. The rule is `crate::cut_line`'s;
//! every number comes from the painter's own doors, so reach, row and seconds agree with the screen.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut::{self, Cut};
use crate::cut_delete;
use crate::cut_line::{self, Hit};
use crate::cut_select::{self, Surface};
use crate::play_back;
use crate::ui::{self, cut_picture, cut_tracks, cut_view};

/// The placeholder strip (`select-surface`), not the painted band: one picture row at `SELECT_SURFACE_PPS`, no gutter.
pub fn press_strip(
    window: &adw::ApplicationWindow,
    x_px: f64,
    y_px: f64,
    now_ms: u64,
) -> cut_line::ClickOutcome {
    let at = crate::ui::cut_strip_view::seconds_at(x_px);
    // §7: a selection is of what it was drawn on, so the y resolves against the strip's own split, not
    // `cut_tracks::bands_for` (which measures the painted band and would send every click past the last row).
    let surface = cut_select::surface_at(y_px, &cut_select::PLACEHOLDER_BANDS, STRIP_PICTURE_ROWS);
    let on_picture = matches!(surface, Surface::PictureRow(_));
    let row = match surface {
        Surface::PictureRow(row) => row,
        _ => cut_line::PICTURE_ROW,
    };
    press_in(window, at, on_picture, row, false, now_ms)
}

pub fn surface_at_band(y_px: f64) -> Surface {
    let cut_ = ui::window_preview::newest_review_cut();
    let bands = cut_tracks::bands_for(crate::fx_lane::row_count(&cut_.fx));
    cut_select::surface_at(
        y_px,
        &bands,
        crate::timeline::row_count(&ui::page_recordings(), &cut_),
    )
}

pub fn press(
    window: &adw::ApplicationWindow,
    x_px: f64,
    y_px: f64,
    now_ms: u64,
) -> cut_line::ClickOutcome {
    let cut_ = ui::window_preview::newest_review_cut();
    let scene = cut_view::band_scene_for();
    let at = cut_tracks::band_t_at(&scene, x_px);
    // §B's gutter is the band's left 30 px: a press there sizes rows, moves no line, watches nothing (S1).
    let gutter = x_px < cut_view::gutter_px();

    // The lane's row count must come from the same source as its painted height, or rows shift under the pointer.
    let surface = surface_at_band(y_px);
    let on_picture = matches!(surface, Surface::PictureRow(_));
    let row = match surface {
        Surface::PictureRow(row) => row,
        _ => cut_line::PICTURE_ROW,
    };
    let outcome = press_in(window, at, on_picture, row, gutter, now_ms);

    if cut_line::press_tries_reach(on_picture, gutter, outcome.takes_scene) {
        pick_on_band(&cut_, &scene, x_px);
    }

    if outcome.line_moved {
        cut_picture::note_line_moved(window, outcome.line_at);
        cut_view::repaint_page(window);
    }
    if let Some(row) = outcome.watches {
        crate::ui::cut_cameras::press_watch_row(window, row as i32);
    }
    outcome
}

fn press_in(
    window: &adw::ApplicationWindow,
    at: f64,
    on_picture: bool,
    row: usize,
    gutter: bool,
    now_ms: u64,
) -> cut_line::ClickOutcome {
    let cut_ = ui::window_preview::newest_review_cut();
    let recordings = ui::page_recordings();

    // A scene counts when it covers the second and belongs to that row (`Seg::cam`); see `cut_line`'s module note.
    let on_scene_picture = on_picture && scene_on_row(&cut_, &recordings, row, at);

    let hit = Hit {
        at,
        row,
        on_picture,
        on_scene_picture,
        playing: something_playing(),
        sources: !recordings.is_empty(),
        gutter,
    };
    crate::ui::window::place_line_press(window, hit, now_ms)
}

fn scene_on_row(
    cut_: &Cut,
    recordings: &[crate::timeline::Recording],
    row: usize,
    at: f64,
) -> bool {
    // Counted from the top, not read from the recording's name (`cam<N>`): files are not named like the cut's rows.
    let drawn = crate::timeline::rows_for(recordings, cut_).contains(&row);
    drawn
        && cut_delete::scene_under(&cut_.segs, at).is_some_and(|seg| seg.cam.max(0) as usize == row)
}

fn something_playing() -> bool {
    ui::preview_player().transport.playing || play_back::running()
}

/// S1b on the drawn geometry: nearest edge within [`cut_line::EDGE_REACH_PX`], else the box's border, else the clip.
/// Boxes move into on-screen pixels by subtracting the scroll origin.
fn pick_on_band(cut_: &cut::Cut, scene: &cut_tracks::Scene, x_px: f64) {
    let boxes = cut_tracks::band_boxes(scene);
    let mut nearest: Option<(f64, usize)> = None;
    for (index, (x, w)) in boxes.iter().enumerate() {
        let left = x - scene.origin;
        let right = left + w;
        let edge_px = (x_px - left).abs().min((x_px - right).abs());
        let better = nearest.map(|(best, _)| edge_px < best).unwrap_or(true);
        if better {
            nearest = Some((edge_px, index));
        }
    }
    let Some((edge_px, index)) = nearest else {
        return;
    };
    let (x, w) = boxes[index];
    let left = x - scene.origin;
    let inside = x_px >= left && x_px <= left + w;
    let pick = cut_line::first_press_pick(edge_px, inside);
    ui::apply_pick(pick, cut_.segs.get(index).cloned());
}

pub fn attach(window: &adw::ApplicationWindow, band: &gtk::Widget) {
    let gesture = gtk::GestureClick::new();
    gesture.set_button(1);
    let win = window.clone();
    // A release past the drag slop ended a drag, not a click. No stored press (a test emitting the signal alone) is
    // measured as the click it stands for.
    let pressed_at: std::rc::Rc<std::cell::Cell<Option<(f64, f64)>>> = Default::default();
    let at_press = pressed_at.clone();
    gesture.connect_pressed(move |_g, _n_press, x, y| at_press.set(Some((x, y))));
    gesture.connect_released(move |_g, _n_press, x, y| {
        if let Some((px, py)) = pressed_at.take() {
            if crate::cut_select::is_drag((x - px).abs())
                || crate::cut_select::is_drag((y - py).abs())
            {
                return;
            }
        }
        if crate::ui::cut_band_marks::press_at(&win, x, y) {
            return;
        }
        press(&win, x, y, ui::window_line_step::now_ms());
    });
    band.add_controller(gesture.clone());
    crate::ui::window::store_band_line_gesture(gesture);
}

pub const STRIP_PICTURE_ROWS: usize = 1;
