//! F2.12 S6 (`double left-click a card → holds it, Insert becomes Edit`) — the press that picks a card UP
//! instead of placing the line. A right-click takes an insert out (§06 §2), so it holds nothing.
//!
//! Kept apart from [`crate::ui::cut_line_press`]: its second left press runs F2.4 S1b's footage pick-up reach,
//! which S6 must ignore. This rides its own left-button gesture and answers only when [`holds_card`] says the
//! press means a hold, and only on a card's ink ([`card_drawn_at`]), read through the layout the band painted.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut::Seg;
use crate::cut_insert;
use crate::prepare::base_name as card_name;
use crate::timeline;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::{self, cut_tracks, cut_view};

/// What [`press_at`] answers when the press landed on no card: nothing is said and nothing changes, so the
/// footage pick-up the same double click makes (F2.4 S1b) keeps its own sentence on the status line (first
/// rewrite: every miss overwrote it with "no card there").
pub const NOTHING: &str = "no card there";

/// Which presses mean "hold that card": the second or later click of a multi-click, on the hold's gesture, which
/// is the LEFT button's ([`wire`]). The right button takes an insert OUT (§06 §2,
/// `cut_band_marks::right_press_at`); the first rewrite held the card on that same press too, so a right-click both
/// removed it and put it in the hand.
pub fn holds_card(clicks: u32) -> bool {
    clicks >= 2
}

/// The band's second under `x_px`, through the span the bars were painted from. [`timeline::Span`] already
/// carries `cut_view::gutter_px()`, so only the scroll comes off, here rather than at each caller.
pub fn second_at(x_px: f64) -> f64 {
    let scene = cut_view::band_scene_for();
    cut_tracks::band_t_at(&scene, x_px)
}

/// The card drawn under band pixel `(x, y)`: its marker (a spliced card) or frame (one laid over) over the
/// picture rows, or its name plate, exactly what [`crate::ui::cut_tracks_draw::draw_insert_bands`] paints. One laid
/// over answers the piece under the pointer. First rewrite: a press anywhere in a spliced card's seconds, at any
/// height, held it, though those seconds are the footage's and the card is drawn as a mark at its start.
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

/// The hold itself: a double click on a card's ink, and it comes into the hand with `insert-button` re-worded
/// underneath. Returns the sentence it printed, or [`NOTHING`] (printed nowhere) when no card is drawn there.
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

/// The band's card-hold gesture. Test-only reader (as `ui::zoom_gesture`).
pub fn card_hold_gesture_for_test() -> Option<gtk::GestureClick> {
    CUT_PAGE.with(
        |CutPage {
             card_hold_clicks: cell,
             ..
         }| cell.borrow().clone(),
    )
}

/// Attach the hold to a painted band: the left button, on its own gesture beside the line-placing one, because
/// [`holds_card`] decides which of its presses count.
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

/// The span a scene draws its bars through. Test-only reader: a check presses at the x the ink was painted at.
pub fn span_of_for_test() -> timeline::Span {
    cut_tracks::band_span(&cut_view::band_scene_for())
}
