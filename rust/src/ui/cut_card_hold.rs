//! F2.12 S6: a double left-click on a card holds it and Insert becomes Edit. Its own gesture, apart from
//! [`crate::ui::cut_line_press`] whose second press runs F2.4 S1b's footage pick-up, which S6 must ignore.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut::Seg;
use crate::cut_insert;
use crate::prepare::base_name as card_name;
use crate::timeline;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::{self, cut_tracks, cut_view};

/// A miss says nothing and changes nothing, so the footage pick-up the same double click makes keeps its sentence.
pub const NOTHING: &str = "no card there";

/// The second or later left click; the right button takes an insert out (§06 §2), so it holds nothing.
pub fn holds_card(clicks: u32) -> bool {
    clicks >= 2
}

/// Exactly the ink [`crate::ui::cut_tracks_draw::draw_insert_bands`] paints (marker, frame or name plate), not the
/// card's seconds, which are the footage's. One laid over answers the piece under the pointer.
pub fn card_drawn_at(scene: &cut_tracks::Scene, x: f64, y: f64) -> Option<Seg> {
    let rows = cut_tracks::rows_for_press(scene);
    let tape_x = x + scene.origin;
    let bottom = rows.pictures + rows.camera_rows(scene) as f64 * rows.row_h;
    let boxes = cut_tracks::band_boxes(scene);
    crate::ui::cut_tracks_draw::insert_boxes(scene)
        .into_iter()
        .find(|(index, bx, w)| {
            let (px, py, pw, ph) =
                crate::ui::cut_tracks_draw::insert_plate(scene, rows, *index, *bx, *w);
            let on_plate = tape_x >= px && tape_x <= px + pw && y >= py && y <= py + ph;
            let on_band = tape_x >= *bx && tape_x <= bx + w && y >= rows.pictures && y < bottom;
            on_plate || on_band
        })
        .map(|(index, _, _)| {
            let piece = crate::cut_over_span::span_of(&scene.segs, index)
                .and_then(|span| {
                    span.pieces.iter().copied().find(|&piece| {
                        boxes
                            .get(piece)
                            .is_some_and(|(bx, bw)| tape_x >= *bx && tape_x <= bx + bw)
                    })
                })
                .unwrap_or(index);
            scene.segs[piece].clone()
        })
}

/// Returns the sentence it printed, or [`NOTHING`] (printed nowhere) when no card is drawn there.
pub fn press_at(window: &adw::ApplicationWindow, x: f64, y: f64) -> String {
    let Some(card) = card_drawn_at(&cut_view::band_scene_for(), x, y) else {
        return NOTHING.to_string();
    };
    let name = card_name(&card.ins).to_string();
    ui::set_held_clip(Some(card));
    ui::refresh_insert_button(window);
    let said = format!(
        "{name} is held \u{2014} {} now re-opens it",
        cut_insert::edit_verb(true)
    );
    if let Some(status) = ui::window::find_status(window.upcast_ref()) {
        status.set_text(&said);
    }
    said
}

pub fn card_hold_gesture_for_test() -> Option<gtk::GestureClick> {
    CUT_PAGE.with(
        |CutPage {
             card_hold_clicks: cell,
             ..
         }| cell.borrow().clone(),
    )
}

/// Its own left-button gesture beside the line-placing one, because [`holds_card`] decides which presses count.
pub fn wire(window: &adw::ApplicationWindow, surface: &gtk::DrawingArea) {
    let gesture = gtk::GestureClick::new();
    gesture.set_button(1);
    let win = window.clone();
    gesture.connect_released(move |_gesture, n_press, x, y| {
        if !holds_card(n_press.max(0) as u32) {
            return;
        }
        press_at(&win, x, y);
    });
    surface.add_controller(gesture.clone());
    CUT_PAGE.with(
        |CutPage {
             card_hold_clicks: cell,
             ..
         }| *cell.borrow_mut() = Some(gesture),
    );
}

pub fn span_of_for_test() -> timeline::Span {
    cut_tracks::band_span(&cut_view::band_scene_for())
}
