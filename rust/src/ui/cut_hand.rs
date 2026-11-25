//! §05-cut#7-rules bullet 1 — the page's ONE hand ([`crate::cut_rules::pick_up`]: one thing held at a time).
//! Holding edits nothing, so no door here touches the history or cut.json.

use crate::cut::{Fx, Seg};
use crate::cut_line::Held;
use crate::cut_rules;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};

/// The thing itself rides beside the kind, so ⌦ and the frame-step doors need no second lookup.
#[derive(Debug, Clone, PartialEq)]
pub enum Hand {
    /// F2.4 S1b: a clip's EDGE (within 12 px of the border), apart from a whole clip: a frame step moves it alone.
    Edge(Seg),
    Clip(Seg),
    Effect(Fx),
}

impl Hand {
    fn kind(&self) -> Held {
        match self {
            Hand::Edge(_) => Held::Edge,
            Hand::Clip(_) => Held::Clip,
            Hand::Effect(_) => Held::Effect,
        }
    }
}

/// [`cut_rules::pick_up`] decides the replacement, so a second pickup cannot join the first. Always `Some(next)`.
pub fn pick_up(next: Hand) -> Option<Hand> {
    CUT_PAGE.with(|CutPage { held: cell, .. }| {
        // The rule answers WHICH kind the hand ends on; the payload follows.
        let kind = cut_rules::pick_up(next.kind()).unwrap_or_else(|| next.kind());
        *cell.borrow_mut() = Some(match kind {
            Held::Edge => Hand::Edge(seg_of(&next)),
            Held::Clip => Hand::Clip(seg_of(&next)),
            Held::Effect => Hand::Effect(fx_of(&next)),
        });
        cell.borrow().clone()
    })
}

pub fn clear_all() {
    CUT_PAGE.with(|CutPage { held: cell, .. }| *cell.borrow_mut() = None);
}

/// In the order §1 S1 steps the picks.
pub fn held_kind() -> Option<Held> {
    CUT_PAGE.with(|CutPage { held: cell, .. }| cell.borrow().as_ref().map(Hand::kind))
}

/// Only a WHOLE-clip hold: an EDGE hold means "this border only" (see [`held_clip_or_edge`]).
pub fn held_clip() -> Option<Seg> {
    CUT_PAGE.with(|CutPage { held: cell, .. }| {
        cell.borrow().as_ref().and_then(|held| match held {
            Hand::Clip(seg) => Some(seg.clone()),
            _ => None,
        })
    })
}

pub fn held_clip_or_edge() -> Option<Seg> {
    CUT_PAGE.with(|CutPage { held: cell, .. }| {
        cell.borrow().as_ref().and_then(|held| match held {
            Hand::Edge(seg) | Hand::Clip(seg) => Some(seg.clone()),
            Hand::Effect(_) => None,
        })
    })
}

pub fn held_edge() -> Option<Seg> {
    CUT_PAGE.with(|CutPage { held: cell, .. }| {
        cell.borrow().as_ref().and_then(|held| match held {
            Hand::Edge(seg) => Some(seg.clone()),
            _ => None,
        })
    })
}

pub fn held_effect() -> Option<Fx> {
    CUT_PAGE.with(|CutPage { held: cell, .. }| {
        cell.borrow().as_ref().and_then(|held| match held {
            Hand::Effect(fx) => Some(fx.clone()),
            _ => None,
        })
    })
}

fn seg_of(hand: &Hand) -> Seg {
    match hand {
        Hand::Edge(seg) | Hand::Clip(seg) => seg.clone(),
        Hand::Effect(_) => Seg::default(),
    }
}

fn fx_of(hand: &Hand) -> Fx {
    match hand {
        Hand::Effect(fx) => fx.clone(),
        _ => Fx::default(),
    }
}
