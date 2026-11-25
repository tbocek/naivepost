//! F2.6 S1/S2/S3 — the selection gesture on the PAINTED band, read where it actually landed.

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut_select::{self, Part, Surface};
use crate::timeline;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::{cut_folds, cut_tracks, cut_view, window as ui};

/// The band's geometry for one press, so the widget handler and a test answer with the same numbers.
#[derive(Debug, Clone)]
pub struct Geometry {
    /// Each surface is measured at the zoom it is drawn at (`cut_view::strip_pps` / `cut_view::pps`).
    pub pps: f64,
    /// Px into the timeline (`cut_view::origin`).
    pub origin: f64,
    /// From the painter's own row arithmetic (`cut_tracks::bands_for`).
    pub bands: crate::cut_select::SurfaceBands,
    pub row_count: usize,
    /// The painter's layout (`cut_tracks::band_span`): folds and gaps between recordings take no width.
    pub span: timeline::Span,
}

impl Geometry {
    pub fn of() -> Self {
        let cut_ = ui::newest_review_cut();
        let scene = cut_view::band_scene_for();
        Geometry {
            pps: scene.pps,
            origin: scene.origin,
            bands: cut_tracks::bands_for(crate::fx_lane::row_count(&cut_.fx)),
            row_count: timeline::row_count(&cut_folds::page_recordings(), &cut_),
            span: cut_tracks::band_span(&scene),
        }
    }

    /// The painter's own inverse (`cut_tracks::span_t_at`, scroll added back), never negative.
    pub fn second_at(&self, x_px: f64) -> f64 {
        cut_tracks::span_t_at(&self.span, x_px + self.origin)
    }

    /// In the band's own pixels, where `part_at` measures grips.
    pub fn px_of(&self, seconds: f64) -> f64 {
        cut_tracks::span_x_of(&self.span, seconds) - self.origin
    }

    pub fn surface_at(&self, y_px: f64) -> Surface {
        cut_select::surface_at(y_px, &self.bands, self.row_count)
    }

    /// S1: a row, the ruler, a lane or the selection band — not the blank gutter outside the rows.
    pub fn names_ground(&self, y_px: f64) -> bool {
        if self.row_count == 0 || y_px < 0.0 {
            return false;
        }
        // Ruler through the last row; the selection band, the lanes above and any lanes below are named too.
        y_px <= self.bands.first_picture
            + self.row_count as f64 * (self.bands.row_height + self.bands.wave_height)
    }

    pub fn part_of_on(&self, x_px: f64, band: &cut_select::Selection, surface: Surface) -> Part {
        cut_select::part_at_reach(
            x_px,
            self.px_of(band.start),
            self.px_of(band.end),
            cut_select::grip_px(surface),
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Press {
    Draws { from: f64, surface: Surface },
    Adjusts { part: Part },
    Click,
}

pub fn press_at(
    geo: &Geometry,
    x_px: f64,
    y_px: f64,
    held_band: Option<&cut_select::Selection>,
) -> Press {
    // S1's one refusal: the effects lane never takes a selection.
    let surface = geo.surface_at(y_px);
    if surface == Surface::FxLane {
        return Press::Draws {
            from: geo.second_at(x_px),
            surface,
        };
    }
    // S2 before S1: a hand that lands on the band is adjusting it, not drawing over it.
    if let Some(band) = held_band {
        let part = geo.part_of_on(x_px, band, surface);
        if part != Part::Outside {
            return Press::Adjusts { part };
        }
    }
    Press::Draws {
        from: geo.second_at(x_px),
        surface,
    }
}

/// S1: the wave strip under row N is `cam<N>` (§B), whether or not a scene sits on it; an undrawn row names
/// nothing.
pub fn camera_for_row(row_count: usize, row: usize) -> Option<String> {
    (row < row_count).then(|| format!("cam{row}"))
}

fn row_of(geo: &Geometry, y_px: f64) -> usize {
    let pitch = geo.bands.row_height + geo.bands.wave_height;
    if pitch <= 0.0 || y_px < geo.bands.first_picture {
        return 0;
    }
    (((y_px - geo.bands.first_picture) / pitch).floor().max(0.0)) as usize
}

/// A wave strip names the camera of the row it hangs under.
pub fn sound_scope(geo: &Geometry, surface: Surface, y_px: f64) -> Option<String> {
    match surface {
        Surface::WaveStrip => camera_for_row(geo.row_count, row_of(geo, y_px)),
        _ => None,
    }
}

pub(crate) fn set_drag_begin(at: f64) {
    CUT_PAGE.with(
        |CutPage {
             drag_begins: slots, ..
         }| {
            let mut slots = slots.borrow_mut();
            if let Some(slot) = slots.last_mut() {
                *slot = Some(at);
            } else {
                slots.push(Some(at));
            }
        },
    );
}

/// `None` before any press.
pub(crate) fn drag_begin() -> Option<f64> {
    CUT_PAGE.with(
        |CutPage {
             drag_begins: slots, ..
         }| slots.borrow().last().copied().flatten(),
    )
}

#[derive(Debug, Clone)]
pub(crate) struct Drag {
    from: f64,
    /// Chosen at begin and never re-chosen (S1: scope is what it was DRAWN on).
    surface: Surface,
    part: Option<Part>,
    start_x: f64,
}

fn current_drag() -> std::rc::Rc<std::cell::RefCell<Option<Drag>>> {
    CUT_PAGE.with(
        |CutPage {
             select_press_drags: slots,
             ..
         }| {
            if let Some(slot) = slots.borrow().last() {
                return slot.clone();
            }
            let fresh = std::rc::Rc::new(std::cell::RefCell::new(None));
            slots.borrow_mut().push(fresh.clone());
            fresh
        },
    )
}

/// By value: borrowing the cell while a handler runs would outlive the caller's borrow.
fn held_drag() -> Option<Drag> {
    current_drag().borrow().clone()
}

pub fn begin(window: &adw::ApplicationWindow, x_px: f64, y_px: f64) -> Press {
    let scene = crate::ui::cut_view::band_scene_for();
    let rows = crate::ui::cut_tracks::rows_for_press(&scene);
    if crate::ui::cut_band_marks::pressed_mark_at(&scene, rows, x_px, y_px).is_some() {
        *current_drag().borrow_mut() = None;
        return Press::Click;
    }
    let geo = Geometry::of();
    let held = ui::selection();
    let press = press_at(&geo, x_px, y_px, held.as_ref());
    match &press {
        Press::Draws { from, surface } => {
            if *surface == Surface::FxLane {
                // A click on an effect's bar or icon opens its form; with an effect in hand it puts it down (F2.6 S1).
                if crate::ui::cut_hand::held_effect().is_none() {
                    if let Some(index) =
                        crate::ui::cut_tracks_draw::effect_at(&scene, rows, x_px, y_px)
                    {
                        if let Some(fx) = scene.fx.get(index) {
                            crate::ui::window_selection::close_any_effect_form(window);
                            crate::ui::window_selection::open_effect_form(window, fx);
                            crate::ui::cut_form_frame::set_pinned(
                                window,
                                Some(&format!(
                                    "edit {}",
                                    crate::fx_record::label_of(
                                        fx.effect_kind().unwrap_or(crate::cut::EffectKind::Zoom)
                                    )
                                )),
                            );
                        }
                        *current_drag().borrow_mut() = None;
                        return press;
                    }
                }
                ui::press_fx_lane(window);
                *current_drag().borrow_mut() = None;
                return press;
            }
            *current_drag().borrow_mut() = Some(Drag {
                from: *from,
                surface: *surface,
                part: None,
                start_x: x_px,
            });
        }
        Press::Adjusts { part } => {
            *current_drag().borrow_mut() = Some(Drag {
                from: held.map(|band| band.start).unwrap_or(0.0),
                surface: ui::selection_surface(),
                part: Some(*part),
                start_x: x_px,
            });
        }
        Press::Click => {
            // F2.6 S1: a click on ground the band cannot name selects nothing, and says so.
            if !geo.names_ground(y_px) {
                ui::clear_selection(window);
            }
            *current_drag().borrow_mut() = None;
        }
    }
    press
}

pub fn update(window: &adw::ApplicationWindow, x_px: f64, y_px: f64) {
    let Some(drag) = held_drag() else {
        return;
    };
    if !cut_select::is_drag((x_px - drag.start_x).abs()) {
        return;
    }
    let geo = Geometry::of();
    let at = geo.second_at(x_px);
    if let Some(part) = drag.part {
        ui::nudge_selection(window, part, at, geo.pps);
        return;
    }
    let surface = cut_select::keep_started_surface(Some(drag.surface), geo.surface_at(y_px));
    let recording = sound_scope(&geo, surface, y_px);
    ui::draw_selection(window, surface, recording.as_deref(), drag.from, at);
}

/// The last update's band is the answer: nothing to commit, only the drag dropped.
pub fn end(window: &adw::ApplicationWindow) {
    *current_drag().borrow_mut() = None;
    cut_view::repaint_page(window);
}

pub fn recording_for_surface(surface: Surface, y_px: f64) -> Option<String> {
    sound_scope(&Geometry::of(), surface, y_px)
}

pub fn attach(window: &adw::ApplicationWindow) {
    let Some(content) = window.content() else {
        return;
    };
    let Some(found) = crate::ui::window::find_widget_by_name(&content, "track-band") else {
        return;
    };
    let Ok(band) = found.downcast::<gtk::DrawingArea>() else {
        return;
    };
    let gesture = gtk::GestureDrag::new();
    gesture.set_button(1);
    let win = window.clone();
    // GTK hands `drag-update` the OFFSET from the press, so the press point is kept.
    let pressed: std::rc::Rc<std::cell::Cell<(f64, f64)>> = Default::default();
    let at_press = pressed.clone();
    gesture.connect_drag_begin(move |_g, x, y| {
        at_press.set((x, y));
        begin(&win, x, y);
    });
    let upd = window.clone();
    gesture.connect_drag_update(move |_g, dx, dy| {
        let (x, y) = pressed.get();
        update(&upd, x + dx, y + dy);
    });
    let done = window.clone();
    gesture.connect_drag_end(move |_g, _x, _y| {
        end(&done);
    });
    band.add_controller(gesture.clone());
    CUT_PAGE.with(
        |CutPage {
             band_select_gestures: cell,
             ..
         }| *cell.borrow_mut() = Some(gesture),
    );
}

pub fn band_selection_gesture_for_test() -> Option<gtk::GestureDrag> {
    CUT_PAGE.with(
        |CutPage {
             band_select_gestures: cell,
             ..
         }| cell.borrow().clone(),
    )
}
