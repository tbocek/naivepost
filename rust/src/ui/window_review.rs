//! F3.12's review-cut doors: holding effects to the cut and rewriting the segment list.

use adw::prelude::*;

use crate::cut;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

/// F3.12 S1–S5: hold this window's effects to the cut as it will play ([`crate::cut_clamp`]) and say what went.
/// A no-op writes nothing, not even a history entry, so it takes no Undo step.
pub fn clamp_effects_to_cut(window: &adw::ApplicationWindow) -> String {
    let before = super::window_preview::newest_review_cut();
    let clamped = crate::cut_clamp::clamp_to_cut(&before);
    if clamped.dropped == 0 && clamped.kept == before.fx {
        return "nothing to clamp \u{2014} every effect sits inside the footage the cut keeps"
            .to_string();
    }
    let mut cut_ = before;
    cut_.fx = clamped.kept.clone();
    // Amended onto the step the segments just took (§F3.12: "same Undo step as the segments").
    super::window_history_zoom::amend_edit(window, &cut_);
    super::cut_lane_rows::refresh_effects_lane(window);
    let said = if clamped.dropped > 0 {
        if let Some(line) = crate::cut_clamp_line::dropped_log(&clamped) {
            super::window_logs::log_line(&line);
        }
        if let Some(names) = crate::cut_clamp_line::dropped_names(&clamped) {
            super::window_logs::log_line(&names);
        }
        // §9: a stop among the dropped owes its own reason, as there was no frame to hold.
        for unholdable in crate::cut_clamp::refused_stops(&clamped) {
            super::window_logs::log_line(&crate::effect_overlap::no_frame(unholdable));
        }
        format!(
            "effects clamped to the cut \u{2014} {} dropped",
            clamped.dropped
        )
    } else {
        format!("effects trimmed to the cut \u{2014} {} kept", cut_.fx.len())
    };
    if let Some(status_line) = super::window_doors::find_status(window.upcast_ref()) {
        status_line.set_text(&said);
    }
    said
}

/// Write this window's cut's segment list, keeping lanes, shifts, rows and folds as they were.
pub(crate) fn set_review_segs(segs: &[cut::Seg]) {
    WINDOW_PAGE.with(
        |WindowPage {
             review_cuts: slots, ..
         }| {
            if let Some(slot) = slots.borrow().last() {
                slot.borrow_mut().segs = segs.to_vec();
            }
        },
    );
    crate::ui::cut_cut_play::repaint_soon();
}
