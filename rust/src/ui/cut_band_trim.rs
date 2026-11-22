//! F2.8 on the PAINTED band: the left button drags a clip border it lands within 6 px of (on the picture row, its
//! sound strip or the green bar). The first rewrite wired the trim only to `track-strip`, a placeholder strip
//! packed under the band, so on the band a person sees no border could be dragged: a real drag there drew a
//! selection. The rules are the strip's own (`cut_trim_press`), measured here at the band's zoom and scroll.
//! The right button drags nothing (the right-drag slide was removed 2026-11-19).

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut_select::Surface;
use crate::cut_trim;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::cut_select_press::Geometry;
use crate::ui::{cut_trim_press, cut_view};

/// One border drag in hand: which clip, which end, and the press it started from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BorderDrag {
    index: usize,
    border: cut_trim::Border,
    press_x: f64,
    scrubbed_ms: Option<u64>,
    pushed: bool,
}

/// The kept scenes as the band draws them (`cut_tracks::band_boxes`: the gutter, the folds, the gaps between
/// recordings and the hand corrections counted), unscrolled.
fn boxes() -> Vec<cut_trim::Box_> {
    let scene = cut_view::band_scene_for();
    crate::ui::cut_tracks::band_boxes(&scene)
        .into_iter()
        .zip(scene.segs.iter())
        .enumerate()
        .map(|(index, ((x, w), seg))| cut_trim::Box_ {
            x,
            w,
            index,
            // Any insert, spliced or laid over: an over-insert's edges resize it (`cut_insert_edge`), and taken as a
            // clip's they dropped the footage it uncovered from the cut (2026-11-19).
            insert: !seg.ins.is_empty(),
        })
        .collect()
}

/// The border a press at band pixel `x` grabs, if it is within reach and not an insert's (inserts are files,
/// never trimmed: rule 8).
fn border_under(geo: &Geometry, x: f64) -> Option<(usize, cut_trim::Border)> {
    let boxes = boxes();
    let (index, border) = cut_trim::border_at(&boxes, x + geo.origin)?;
    let insert = boxes
        .iter()
        .find(|b| b.index == index)
        .is_some_and(|b| b.insert);
    (!insert).then_some((index, border))
}

/// Move the dragged border to band pixel `x`, one Undo step for the whole hold (S1), the picture scrubbing.
fn trim_to(window: &adw::ApplicationWindow, drag: &mut BorderDrag, x: f64, last: bool) {
    let geo = Geometry::of();
    let to = geo.second_at(x);
    if last {
        crate::ui::window_trim_strip::press_trim_border(window, drag.index, drag.border, to);
    } else {
        let now = crate::ui::window_trim_strip::now_millis();
        if !cut_trim::scrubs(drag.scrubbed_ms, now) {
            return;
        }
        let first = !drag.pushed;
        drag.scrubbed_ms = Some(now);
        drag.pushed = true;
        cut_trim_press::press_border_move(window, drag.index, drag.border, to, first);
    }
    let landed = cut_trim_press::edge_second(drag.index, drag.border);
    cut_trim_press::scrub_picture(landed);
    cut_view::repaint_page(window);
}

/// Where a press near a clip border takes it: the pictures, the row's sound strip under them (the border is drawn
/// down through it) and the green bar. First rewrite: the sound strip was left out, so a border could not be
/// dragged there and the press drew a sound selection.
fn on_trim_ground(surface: Surface) -> bool {
    matches!(
        surface,
        Surface::PictureRow(_) | Surface::WaveStrip | Surface::SelectionBand
    )
}

pub fn cursor_at(x: f64, y: f64) -> Option<&'static str> {
    use crate::ui::cut_band_marks::{mark_at, Mark};
    let scene = cut_view::band_scene_for();
    let rows = crate::ui::cut_tracks::rows_for_press(&scene);
    // An effect bar's two ends on the effects lane resize it (F3.8, 2026-11-20); asked first, as the press asks it
    // first, so where the end's reach meets its round ✕ the pointer says what a press takes.
    if crate::ui::cut_effect_edge::edge_under(x, y).is_some() {
        return Some("col-resize");
    }
    // A clip's grip moves the clip (F2.10 S5), asked before what lies under it, as the press asks it.
    if crate::ui::cut_clip_place::plate_under(x, y).is_some() {
        return Some(if crate::ui::cut_clip_place::held() {
            "grabbing"
        } else {
            "grab"
        });
    }
    let mark = mark_at(&scene, rows, x, y);
    // A badge is the hand; a box item (a bar, an insert's plate) lets a clip border at its edge show first.
    if mark.as_ref().is_some_and(|mark| !mark.is_box()) {
        return Some("pointer");
    }
    // §1 badge 2: the bottom edge of a picture row sizes the thumbnails, the line above the sound strip the strip.
    if crate::ui::cut_tracks::grip_at(&scene, y).is_some() {
        return Some("row-resize");
    }
    let geo = Geometry::of();
    let surface = geo.surface_at(y);
    if on_trim_ground(surface)
        && (crate::ui::cut_insert_edge::edge_under(&geo, x).is_some()
            || border_under(&geo, x).is_some())
    {
        return Some("col-resize");
    }
    mark.filter(Mark::claims_click).map(|_| "pointer")
}

/// §06 §2 Badges: the mark under the pointer at band pixel `at` (`None`: the pointer left) becomes the hovered one;
/// the band repaints and its tooltip changes only when that mark changes.
fn hover_at(band: &gtk::Widget, at: Option<(f64, f64)>) {
    let scene = cut_view::band_scene_for();
    let mark = at.and_then(|(x, y)| {
        let rows = crate::ui::cut_tracks::rows_for_press(&scene);
        crate::ui::cut_band_marks::mark_at(&scene, rows, x, y)
    });
    if !crate::ui::cut_band_marks::set_hovered(mark.clone()) {
        return;
    }
    let tip = mark
        .as_ref()
        .and_then(|mark| crate::ui::cut_band_marks::tooltip_of(&scene, mark));
    band.set_tooltip_text(tip.as_deref());
    band.queue_draw();
}

fn show_cursor(band: &gtk::Widget, name: Option<&'static str>) {
    if CUT_PAGE.with(|CutPage { shown, .. }| shown.replace(name)) == name {
        return;
    }
    band.set_cursor_from_name(name);
}

/// Attach the pointer and the left-button gesture to `track-band`.
pub(crate) fn wire(window: &adw::ApplicationWindow) {
    let Some(band) = window
        .content()
        .and_then(|content| crate::ui::window::find_widget_by_name(&content, "track-band"))
    else {
        return;
    };

    // The pointer follows what a press here would take (§F2.8 S1); a mark under it is ringed (§06 §2 Badges).
    let motion = gtk::EventControllerMotion::new();
    let over = band.clone();
    motion.connect_motion(move |_m, x, y| {
        show_cursor(&over, cursor_at(x, y));
        hover_at(&over, Some((x, y)));
    });
    let over = band.clone();
    motion.connect_leave(move |_m| {
        show_cursor(&over, None);
        hover_at(&over, None);
    });
    band.add_controller(motion.clone());
    CUT_PAGE.with(|CutPage { band_motion, .. }| *band_motion.borrow_mut() = Some(motion));

    // §06 §2: a right-click on an item (an effect's badge or bar, an insert's plate, a lane's file) takes it out.
    let right = gtk::GestureClick::new();
    right.set_button(3);
    let win = window.clone();
    right.connect_pressed(move |gesture, _n, x, y| {
        if crate::ui::cut_band_marks::right_press_at(&win, x, y) {
            gesture.set_state(gtk::EventSequenceState::Claimed);
        }
    });
    band.add_controller(right.clone());
    CUT_PAGE.with(
        |CutPage {
             right_gesture: held,
             ..
         }| *held.borrow_mut() = Some(right),
    );

    let left = gtk::GestureDrag::new();
    left.set_button(1);
    let win_begin = window.clone();
    left.connect_drag_begin(move |gesture, x, y| {
        // §1 badge 2: the bottom edge of a picture row sizes the thumbnails; nothing else takes that press. The
        // line above the sound strip sizes the strip, unless a badge stands on it (the pointer says the same).
        let scene = cut_view::band_scene_for();
        let grip = crate::ui::cut_tracks::grip_at(&scene, y);
        let above = match grip {
            Some(crate::ui::cut_tracks::Grip::Row(above)) => Some(above),
            _ => None,
        };
        let rows = crate::ui::cut_tracks::rows_for_press(&scene);
        let wave = grip == Some(crate::ui::cut_tracks::Grip::Wave)
            && crate::ui::cut_band_marks::pressed_mark_at(&scene, rows, x, y).is_none();
        CUT_PAGE.with(|CutPage { grip: held, .. }| {
            held.set(above.map(|above| (above, crate::ui::cut_tracks::thumb_px())))
        });
        CUT_PAGE.with(
            |CutPage {
                 wave_grip: held, ..
             }| held.set(wave.then(crate::ui::cut_tracks::row_wave_px)),
        );
        if above.is_some() || wave {
            CUT_PAGE.with(|CutPage { left: cell, .. }| *cell.borrow_mut() = None);
            gesture.set_state(gtk::EventSequenceState::Claimed);
            return;
        }
        // An effect bar's end on the effects lane resizes the effect (F3.8, 2026-11-20); its press is not a click
        // on the bar (that opens its form).
        if let Some((index, end)) = crate::ui::cut_effect_edge::edge_under(x, y) {
            CUT_PAGE.with(|CutPage { left: cell, .. }| *cell.borrow_mut() = None);
            crate::ui::cut_effect_edge::take(&win_begin, index, end, x);
            gesture.set_state(gtk::EventSequenceState::Claimed);
            return;
        }
        // A clip's grip places the clip (F2.10 S5): the drag is the grip's, nothing under it is pressed.
        if let Some(base) = crate::ui::cut_clip_place::plate_under(x, y) {
            CUT_PAGE.with(|CutPage { left: cell, .. }| *cell.borrow_mut() = None);
            crate::ui::cut_clip_place::take(base, x);
            gesture.set_state(gtk::EventSequenceState::Claimed);
            return;
        }
        // Its middle: a click (the band's mark opens the form) until the hand travels, then a move (F3.8 S2,
        // `cut_band_press`); not claimed here, or the click could not be one.
        if let Some((index, bar_x, width)) = crate::ui::cut_band_press::middle_under(x, y) {
            CUT_PAGE.with(|CutPage { left: cell, .. }| *cell.borrow_mut() = None);
            crate::ui::cut_band_press::begin(index, x, bar_x, width);
            return;
        }
        let geo = Geometry::of();
        // An over-insert's outer edge resizes the insert, the footage following (2026-11-19); it is looked for
        // first, so a clip border at the same pixel does not take the press from it.
        let ground = on_trim_ground(geo.surface_at(y));
        if let Some((span, border)) = ground
            .then(|| crate::ui::cut_insert_edge::edge_under(&geo, x))
            .flatten()
        {
            CUT_PAGE.with(|CutPage { left: cell, .. }| *cell.borrow_mut() = None);
            crate::ui::cut_insert_edge::take(&win_begin, span, border, x);
            gesture.set_state(gtk::EventSequenceState::Claimed);
            return;
        }
        let taken = ground.then(|| border_under(&geo, x)).flatten();
        CUT_PAGE.with(|CutPage { left: cell, .. }| {
            *cell.borrow_mut() = taken.map(|(index, border)| BorderDrag {
                index,
                border,
                press_x: x,
                scrubbed_ms: None,
                pushed: false,
            })
        });
        if taken.is_some() {
            // The border is the press's: the selection drag and the line click on this band stand down.
            gesture.set_state(gtk::EventSequenceState::Claimed);
        }
    });
    let win = window.clone();
    left.connect_drag_update(move |gesture, dx, dy| {
        if let Some((above, was)) = CUT_PAGE.with(|page| page.grip.get()) {
            crate::ui::window_history_zoom::press_thumb(
                &win,
                crate::cut_screen::thumb_dragged(was, above, dy),
            );
            return;
        }
        // The line stays under the hand: up makes the strip taller by what the hand moved.
        if let Some(was) = CUT_PAGE.with(|page| page.wave_grip.get()) {
            crate::ui::window_history_zoom::press_wave(&win, was - dy);
            return;
        }
        if crate::ui::cut_effect_edge::held() {
            crate::ui::cut_effect_edge::drag_to(&win, dx, false);
            return;
        }
        if crate::ui::cut_clip_place::held() {
            crate::ui::cut_clip_place::drag_to(&win, dx, false);
            return;
        }
        if crate::ui::cut_band_press::held() {
            if crate::ui::cut_band_press::update(&win, dx, dy) {
                gesture.set_state(gtk::EventSequenceState::Claimed);
            }
            return;
        }
        if crate::ui::cut_insert_edge::held() {
            crate::ui::cut_insert_edge::drag_to(&win, dx, false);
            return;
        }
        let held = CUT_PAGE.with(|CutPage { left: cell, .. }| *cell.borrow());
        if let Some(mut drag) = held {
            let x = drag.press_x + dx;
            trim_to(&win, &mut drag, x, false);
            CUT_PAGE.with(|CutPage { left: cell, .. }| *cell.borrow_mut() = Some(drag));
        }
    });
    let win = window.clone();
    left.connect_drag_end(move |_g, dx, dy| {
        if let Some((above, was)) = CUT_PAGE.with(|CutPage { grip: held, .. }| held.take()) {
            crate::ui::window_history_zoom::press_thumb(
                &win,
                crate::cut_screen::thumb_dragged(was, above, dy),
            );
            return;
        }
        if let Some(was) = CUT_PAGE.with(
            |CutPage {
                 wave_grip: held, ..
             }| held.take(),
        ) {
            crate::ui::window_history_zoom::press_wave(&win, was - dy);
            return;
        }
        if crate::ui::cut_effect_edge::held() {
            crate::ui::cut_effect_edge::drag_to(&win, dx, true);
            return;
        }
        if crate::ui::cut_clip_place::held() {
            crate::ui::cut_clip_place::drag_to(&win, dx, true);
            return;
        }
        if crate::ui::cut_band_press::held() {
            crate::ui::cut_band_press::end(&win);
            return;
        }
        if crate::ui::cut_insert_edge::held() {
            crate::ui::cut_insert_edge::drag_to(&win, dx, true);
            return;
        }
        if let Some(mut drag) = CUT_PAGE.with(|CutPage { left: cell, .. }| cell.borrow_mut().take())
        {
            let x = drag.press_x + dx;
            trim_to(&win, &mut drag, x, true);
        }
    });
    band.add_controller(left.clone());
    CUT_PAGE.with(
        |CutPage {
             left_gesture: held, ..
         }| *held.borrow_mut() = Some(left),
    );
}

/// The PAINTED band's pointer follower ([`wire`]). Test-only reader.
pub fn band_motion_for_test() -> Option<gtk::EventControllerMotion> {
    CUT_PAGE.with(|CutPage { band_motion, .. }| band_motion.borrow().clone())
}

/// The PAINTED band's right-click ([`wire`]): an effect badge's removal. Test-only reader.
pub fn band_right_gesture_for_test() -> Option<gtk::GestureClick> {
    CUT_PAGE.with(
        |CutPage {
             right_gesture: held,
             ..
         }| held.borrow().clone(),
    )
}

/// The PAINTED band's left-button drag ([`wire`]): the thumbnail-size grip, the clip borders, the ends of an
/// over-insert and of an effect's bar. Test-only
/// reader: the page wires the gesture and never asks for it back.
pub fn band_left_gesture_for_test() -> Option<gtk::GestureDrag> {
    CUT_PAGE.with(
        |CutPage {
             left_gesture: held, ..
         }| held.borrow().clone(),
    )
}
