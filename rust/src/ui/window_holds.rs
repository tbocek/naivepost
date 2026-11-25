//! §F2.4 / §F2.9: what the hand holds (effect, clip, edge) and which picture row this window watches.

use crate::cut::{self};
use crate::cut_line;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

/// What ⌦ would take first: the effect in hand. `None` puts the effect down and nothing else.
pub fn set_held_effect(effect: Option<cut::Fx>) {
    match effect {
        Some(fx) => {
            crate::ui::cut_hand::pick_up(crate::ui::cut_hand::Hand::Effect(fx));
        }
        None => crate::ui::cut_hand::clear_all(),
    };
}

/// What ⌦ takes next: the clip in hand, the only way to remove a spliced card (§J rule 8).
pub fn set_held_clip(seg: Option<cut::Seg>) {
    match seg {
        Some(seg) => {
            crate::ui::cut_hand::pick_up(crate::ui::cut_hand::Hand::Clip(seg));
        }
        None => crate::ui::cut_hand::clear_all(),
    };
}

pub fn set_held_edge(seg: Option<cut::Seg>) {
    match seg {
        Some(seg) => {
            crate::ui::cut_hand::pick_up(crate::ui::cut_hand::Hand::Edge(seg));
        }
        None => crate::ui::cut_hand::clear_all(),
    };
}

/// F2.4 S1b: an edge pick holds only that border for a frame step; a border or whole-clip pick takes the clip.
pub fn apply_pick(pick: cut_line::PressPick, seg: Option<cut::Seg>) {
    match pick {
        cut_line::PressPick::Edge => set_held_edge(seg),
        cut_line::PressPick::Border | cut_line::PressPick::Clip => set_held_clip(seg),
    }
}

pub fn watched_row() -> Option<usize> {
    WINDOW_PAGE.with(
        |WindowPage {
             watched_row: cell, ..
         }| *cell.borrow(),
    )
}

pub fn set_watched_row(row: Option<usize>) {
    WINDOW_PAGE.with(
        |WindowPage {
             watched_row: cell, ..
         }| *cell.borrow_mut() = row,
    );
}
