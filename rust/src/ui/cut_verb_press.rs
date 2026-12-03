//! F2.7 (Add, Split, Remove, ⌦) — the doors the buttons and ⌦ fire, what each writes, and the ✕ badges.

use adw::prelude::*;

use crate::cut::Seg;
use crate::cut_select::{Scope, Selection};
use crate::cut_verbs::{self, Badge};
use crate::ui::cut_folds;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::wave_snap;
use crate::ui::window as ui;

/// What a Split left in the hand.
pub fn verb_hand() -> Option<Selection> {
    CUT_PAGE.with(
        |CutPage {
             verb_hand: cell, ..
         }| cell.borrow().clone(),
    )
}

pub fn take_into_hand(band: Option<Selection>) {
    CUT_PAGE.with(
        |CutPage {
             verb_hand: cell, ..
         }| *cell.borrow_mut() = band,
    );
}

/// F2.7 ＋ Add's snap candidates: the cut's borders and the wave's edges, each only within
/// [`crate::cut_select::SNAP_PX`] of an end of the band at the band's zoom, so an end drawn on purpose stays put.
pub fn add_snap_points(band: Option<&Selection>) -> Vec<f64> {
    let Some(band) = band else {
        return Vec::new();
    };
    let reach =
        crate::cut_select::SNAP_PX / crate::ui::cut_select_press::Geometry::of().pps.max(0.001);
    let cut_ = ui::newest_review_cut();
    let mut points: Vec<f64> = cut_.segs.iter().flat_map(|seg| [seg.s, seg.e]).collect();
    points.extend(wave_snap::snap_points(Some(band)));
    points.retain(|at| (at - band.start).abs() <= reach || (at - band.end).abs() <= reach);
    points.sort_by(f64::total_cmp);
    points.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    points
}

/// F2.7 ⌦: a held effect, then a held clip, then the selection, then the scene under the line.
pub fn press_delete_key(window: &adw::ApplicationWindow) -> cut_verbs::Outcome {
    let segs = ui::newest_review_cut().segs;
    let band = ui::selection();
    let scene = held_scene_under_line();
    // An over-insert piece in hand or under the line goes whole and gives the footage back (F2.8 S3).
    if crate::ui::cut_hand::held_effect().is_none() {
        let piece = match crate::ui::cut_hand::held_clip_or_edge() {
            Some(held) => Some(held),
            None if band.is_none() => scene.clone(),
            None => None,
        };
        if let Some(index) = piece
            .and_then(|piece| segs.iter().position(|seg| *seg == piece))
            .filter(|index| crate::cut_over_span::span_of(&segs, *index).is_some())
        {
            let said = crate::ui::window_insert::remove_insert_at(window, index);
            crate::ui::cut_hand::clear_all();
            let outcome = cut_verbs::Outcome::Applied {
                status: said,
                segs: ui::newest_review_cut().segs,
                keeps_selection: false,
                into_hand: false,
            };
            report_verb(window, &outcome);
            return outcome;
        }
    }
    let outcome = cut_verbs::delete_verb(
        crate::ui::cut_hand::held_effect().as_ref(),
        crate::ui::cut_hand::held_clip_or_edge().as_ref(),
        band.as_ref(),
        scene.as_ref(),
        &segs,
    );
    report_verb(window, &outcome);
    if matches!(outcome, cut_verbs::Outcome::Applied { .. })
        && crate::ui::cut_hand::held_effect().is_none()
        && crate::ui::cut_hand::held_clip_or_edge().is_some()
    {
        crate::ui::cut_hand::clear_all();
    }
    outcome
}

pub fn press_add(window: &adw::ApplicationWindow) -> cut_verbs::Outcome {
    let band = ui::selection();
    let cut_ = ui::newest_review_cut();
    let points = add_snap_points(band.as_ref());
    let outcome = cut_verbs::add(band.as_ref(), &cut_.segs, &points);
    report_verb(window, &outcome);
    outcome
}

/// F2.7 | Split: a border at each end of the band, or one at the red line, whose right half goes into the hand.
pub fn press_split(window: &adw::ApplicationWindow) -> cut_verbs::Outcome {
    let band = ui::selection();
    let cut_ = ui::newest_review_cut();
    let line = ui::preview_playhead();
    let outcome = cut_verbs::split(band.as_ref(), line, &cut_.segs);
    // The hand is filled from the answer's own segments before `report_verb` clears the band.
    if let cut_verbs::Outcome::Applied {
        segs, into_hand, ..
    } = &outcome
    {
        if *into_hand {
            take_into_hand(right_half_at_line(segs, line));
        }
    }
    report_verb(window, &outcome);
    outcome
}

fn right_half_at_line(segs: &[Seg], line: f64) -> Option<Selection> {
    let scene = segs
        .iter()
        .find(|seg| seg.ins.is_empty() && (seg.s - line).abs() < 1e-6)
        .or_else(|| {
            segs.iter()
                .find(|seg| seg.ins.is_empty() && seg.s <= line && seg.e > line)
        })?;
    Some(Selection {
        start: scene.s.max(line),
        end: scene.e,
        scope: Scope::Footage {
            row: scene.cam.max(0) as usize,
        },
    })
}

pub fn press_remove(window: &adw::ApplicationWindow) -> cut_verbs::Outcome {
    let band = ui::selection();
    let cut_ = ui::newest_review_cut();
    let outcome = cut_verbs::remove(band.as_ref(), &cut_.segs);
    report_verb(window, &outcome);
    outcome
}

fn held_scene_under_line() -> Option<Seg> {
    let cut_ = ui::newest_review_cut();
    crate::cut_delete::scene_under(&cut_.segs, ui::preview_playhead()).cloned()
}

pub fn report_verb(window: &adw::ApplicationWindow, outcome: &cut_verbs::Outcome) {
    if let Some(status_line) = ui::find_status(window.upcast_ref()) {
        status_line.set_text(outcome.status());
    }
    match outcome {
        cut_verbs::Outcome::Applied {
            segs,
            keeps_selection,
            ..
        } => {
            if *segs != ui::newest_review_cut().segs {
                ui::set_review_segs(segs);
                let now = ui::newest_review_cut();
                ui::save_insert_cut(&now);
                ui::record_edit(window, &now);
                ui::clamp_effects_to_cut(window);
                // The gap just made is a folded gap: without this the badges show the tape before the Remove.
                cut_folds::refresh_fold_badges(window);
                crate::ui::cut_cameras::refresh_camera_rows(window);
            }
            if !keeps_selection {
                ui::clear_selection(window);
            }
        }
        cut_verbs::Outcome::Refused(_) => {}
    }
}

pub fn press_badge(window: &adw::ApplicationWindow, badge: Badge, target: usize) -> String {
    match badge {
        Badge::Selection => {
            ui::clear_selection(window);
            cut_verbs::badge_action(Badge::Selection).to_string()
        }
        Badge::EmptyRow => cut_folds::press_row_cross(window, target).unwrap_or_else(|| {
            "this row still has footage \u{2014} nothing to remove here".to_string()
        }),
        Badge::GreenBar => remove_scene_at(window, target),
    }
}

/// The green bar's ✕: take one scene out the way every cut edit does (write, one Undo step, repaint).
pub fn remove_scene_at(window: &adw::ApplicationWindow, index: usize) -> String {
    let mut cut_ = ui::newest_review_cut();
    if index >= cut_.segs.len() {
        return "that scene is gone \u{2014} nothing to remove".to_string();
    }
    let was = cut_.segs.len();
    cut_.segs.remove(index);
    ui::save_insert_cut(&cut_);
    ui::record_edit(window, &cut_);
    ui::clamp_effects_to_cut(window);
    cut_folds::refresh_fold_badges(window);
    crate::ui::cut_cameras::refresh_camera_rows(window);
    ui::refresh_effects_lane(window);
    let said =
        format!("removed \u{2014} 1 segment(s), was {was} \u{2014} \u{21b6} Undo takes it back");
    if let Some(status_line) = ui::find_status(window.upcast_ref()) {
        status_line.set_text(&said);
    }
    said
}

/// The scene ✕ uses the effect ✕'s threshold: a bar too narrow to carry a ✕ clear of its grips offers none.
pub fn scene_cross_live(dur: f64) -> bool {
    crate::fx_band::kill_open(ui::cut_bar_width_px(dur))
}
