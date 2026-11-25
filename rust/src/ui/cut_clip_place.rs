//! 05 F2.10 S5: placing a clip from elsewhere. It starts at 0:00 on a row of its own; a grip at its first second
//! drags it sideways (snapping to the red line within reach) and writes `placed` in `cut.json`, one ↶ per drag.

use std::cell::RefCell;
use std::collections::BTreeMap;

use adw::prelude::*;

use crate::cut::Cut;
use crate::timeline::Recording;
use crate::ui::cut_select_press::Geometry;
use crate::ui::cut_tracks::{self, Rows, Scene};
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};
use crate::ui::{cut_view, window};

pub const GRIP: &str = "\u{21d4}";
/// The grip's height on the band, px.
pub const PLATE_H: f64 = 14.0;
const FONT_PX: f64 = 9.0;
const BACKING: (f64, f64, f64) = (0.93, 0.66, 0.18);
const BACKING_HELD: (f64, f64, f64) = (1.0, 0.80, 0.35);
const INK: (f64, f64, f64) = (0.08, 0.08, 0.08);

/// One grip in hand. Each move is read through the band as laid out at the press, so a clip that moves the tape
/// under the hand does not move the hand's seconds.
#[derive(Debug, Clone)]
struct ClipDrag {
    base: String,
    press_x: f64,
    from: f64,
    geo: Geometry,
    cut: Cut,
    pushed: bool,
}

thread_local! {
    static HELD: RefCell<Option<ClipDrag>> = const { RefCell::new(None) };
    /// The placement the page's recordings were laid out with ([`follow`] moves clips by the difference).
    static LAID: RefCell<BTreeMap<String, f64>> = const { RefCell::new(BTreeMap::new()) };
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plate {
    pub base: String,
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Plate {
    fn holds(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
}

pub fn clip_bases() -> Vec<String> {
    WINDOW_PAGE.with(|WindowPage { session: slots, .. }| {
        let slots = slots.borrow();
        let Some(project) = slots.last() else {
            return Vec::new();
        };
        let Ok(project) = project.try_borrow() else {
            return Vec::new();
        };
        project
            .sources
            .iter()
            .filter(|source| source.clip && source.footage)
            .map(|source| crate::audio_task::source_lane(&source.path))
            .collect()
    })
}

/// Measured in the painter's face, so the press reads the box the painter drew.
fn text_width(text: &str) -> f64 {
    let rough = 7.0 * text.chars().count() as f64;
    let Ok(surface) = cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1) else {
        return rough;
    };
    let Ok(cr) = cairo::Context::new(&surface) else {
        return rough;
    };
    let (_, logical) = crate::ui::cut_lane_paint::layout(&cr, text, FONT_PX).pixel_extents();
    f64::from(logical.width())
}

/// On the bottom of the clip's pictures, held inside the view's left edge while any of the clip is on screen.
pub fn plates(scene: &Scene, rows: Rows, clips: &[String]) -> Vec<Plate> {
    let left = crate::cut_screen::GUTTER_PX + 2.0;
    scene
        .recordings
        .iter()
        .enumerate()
        .filter(|(_, recording)| clips.contains(&recording.base))
        .filter_map(|(index, recording)| {
            let start = cut_tracks::band_x(scene, recording.start) - scene.origin;
            let end = cut_tracks::band_x(scene, recording.end) - scene.origin;
            let x = start.max(left);
            if end <= x {
                return None;
            }
            let row = scene.row_of(index);
            let top = rows.pictures + row as f64 * rows.row_h;
            let text = format!("{GRIP} {}", recording.base);
            Some(Plate {
                base: recording.base.clone(),
                w: text_width(&text) + 8.0,
                text,
                x,
                y: (rows.wave_top(row) - PLATE_H - 2.0).max(top),
                h: PLATE_H,
            })
        })
        .collect()
}

pub fn draw(cr: &cairo::Context, scene: &Scene, rows: Rows) {
    let clips = clip_bases();
    if clips.is_empty() {
        return;
    }
    let held = HELD.with(|held| held.borrow().as_ref().map(|drag| drag.base.clone()));
    for plate in plates(scene, rows, &clips) {
        let backing = if held.as_deref() == Some(plate.base.as_str()) {
            BACKING_HELD
        } else {
            BACKING
        };
        cr.set_source_rgb(backing.0, backing.1, backing.2);
        cr.rectangle(plate.x, plate.y, plate.w, plate.h);
        let _ = cr.fill();
        // Through Pango: cairo's own text call has no fallback and drew ⇔ as a box.
        cr.set_source_rgb(INK.0, INK.1, INK.2);
        let layout = crate::ui::cut_lane_paint::layout(cr, &plate.text, FONT_PX);
        let (_, logical) = layout.pixel_extents();
        cr.move_to(
            plate.x + 4.0,
            plate.y + (plate.h - f64::from(logical.height())) / 2.0,
        );
        pangocairo::functions::show_layout(cr, &layout);
    }
}

pub fn plate_under(x: f64, y: f64) -> Option<String> {
    let clips = clip_bases();
    if clips.is_empty() {
        return None;
    }
    let scene = cut_view::band_scene_for();
    let rows = cut_tracks::rows_for_press(&scene);
    plates(&scene, rows, &clips)
        .into_iter()
        .find(|plate| plate.holds(x, y))
        .map(|plate| plate.base)
}

pub fn take(base: String, press_x: f64) {
    let cut_ = window::newest_review_cut();
    let from = cut_.placed.get(&base).copied().unwrap_or(0.0);
    HELD.with(|held| {
        *held.borrow_mut() = Some(ClipDrag {
            base,
            press_x,
            from,
            geo: Geometry::of(),
            cut: cut_,
            pushed: false,
        })
    });
}

pub fn held() -> bool {
    HELD.with(|held| held.borrow().is_some())
}

/// A clip at 0:00 is where an unplaced one stands, so it carries no entry.
pub fn placed_at(cut: &Cut, base: &str, at: f64) -> Cut {
    let mut next = cut.clone();
    let at = (at.max(0.0) * 100.0).round() / 100.0;
    if at == 0.0 {
        next.placed.remove(base);
    } else {
        next.placed.insert(base.to_string(), at);
    }
    next
}

/// The hand's seconds read through the band as the press saw it, onto the red line when within reach.
pub fn dragged_to(geo: &Geometry, from: f64, press_x: f64, dx: f64, line: f64) -> f64 {
    let moved = geo.second_at(press_x + dx) - geo.second_at(press_x);
    crate::cut_select::snap((from + moved).max(0.0), &[line], geo.pps)
}

/// Its start as the ruler reads it (footage, F2.2).
pub fn placed_status(base: &str, reading: f64) -> String {
    let tenth = ((reading.max(0.0) * 10.0).round() as u64) % 10;
    format!(
        "{base} placed at {}.{tenth} \u{2014} \u{21b6} Undo takes it back",
        crate::tools::mm_ss(reading)
    )
}

/// `last`: the release. The first move spends the drag's one ↶, every later one amends it.
pub fn drag_to(window: &adw::ApplicationWindow, dx: f64, last: bool) {
    let Some(mut drag) = HELD.with(|held| {
        if last {
            held.borrow_mut().take()
        } else {
            held.borrow().clone()
        }
    }) else {
        return;
    };
    let line = crate::ui::window_selection::preview_playhead();
    let at = dragged_to(&drag.geo, drag.from, drag.press_x, dx, line);
    let next = placed_at(&drag.cut, &drag.base, at);
    if next != window::newest_review_cut() {
        if drag.pushed {
            crate::ui::window_history_zoom::amend_edit(window, &next);
        } else {
            window::record_edit(window, &next);
            drag.pushed = true;
        }
    }
    if !last {
        HELD.with(|held| *held.borrow_mut() = Some(drag.clone()));
    }
    if drag.pushed {
        let landed = next.placed.get(&drag.base).copied().unwrap_or(0.0);
        let reading = crate::timeline::filmed_seconds(&cut_view::band_scene_for().runs(), landed);
        if let Some(status) = window::find_status(window.upcast_ref()) {
            status.set_text(&placed_status(&drag.base, reading));
        }
    }
    if last {
        crate::ui::cut_folds::refresh_fold_badges(window);
        crate::ui::cut_cameras::refresh_camera_rows(window);
        crate::ui::refresh_effects_lane(window);
    }
    cut_view::repaint_page(window);
}

pub fn moved(
    recordings: &[Recording],
    clips: &[String],
    laid: &BTreeMap<String, f64>,
    now: &BTreeMap<String, f64>,
) -> Vec<Recording> {
    recordings
        .iter()
        .map(|recording| {
            if !clips.contains(&recording.base) {
                return recording.clone();
            }
            let at = |placement: &BTreeMap<String, f64>| {
                placement.get(&recording.base).copied().unwrap_or(0.0)
            };
            let by = at(now) - at(laid);
            Recording {
                base: recording.base.clone(),
                start: recording.start + by,
                end: recording.end + by,
            }
        })
        .collect()
}

pub fn laid_with(placement: &BTreeMap<String, f64>) {
    LAID.with(|laid| *laid.borrow_mut() = placement.clone());
}

/// Every door a cut takes onto the page calls this, so ↶ takes a clip back to where it stood.
pub fn follow(cut_: &Cut) {
    let laid = LAID.with(|laid| laid.borrow().clone());
    if laid == cut_.placed {
        return;
    }
    let recordings = crate::ui::cut_folds::page_recordings();
    if !recordings.is_empty() {
        let clips = clip_bases();
        crate::ui::cut_folds::move_session_recordings(&moved(
            &recordings,
            &clips,
            &laid,
            &cut_.placed,
        ));
    }
    laid_with(&cut_.placed);
}
