//! F2.3 — ▶✂✂: review every cut, the joins rather than the kept material.

use crate::{
    cut::{Cut, Seg},
    cut_screen,
    preview::Player,
    tools,
};

/// `P.policy.reviewPadSeconds`: the finished video heard before a join.
pub const REVIEW_PAD_SECONDS: f64 = 10.0;

/// `P.policy.reviewAfterSeconds`: the finished video heard after a join, half the run-up (2026-11-26).
pub const REVIEW_AFTER_SECONDS: f64 = 5.0;

/// S1's refusal; [`cut_screen::can_review`] owns the greyed rule.
pub fn refused(cut: &Cut) -> Option<&'static str> {
    (!cut_screen::can_review(cut))
        .then_some("nothing to review \u{2014} a cut needs two clips to have a join between them")
}

pub fn joins(cut: &Cut) -> usize {
    cut.segs.len().saturating_sub(1)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub from: f64,
    pub to: f64,
}

pub fn window(segs: &[Seg], join: usize) -> Window {
    let (before, after) = (&segs[join], &segs[join + 1]);
    Window {
        from: before.s.max(before.e - REVIEW_PAD_SECONDS),
        to: after.e.min(after.s + REVIEW_AFTER_SECONDS),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Start {
    PlayOn,
    SeekTo(f64),
}

/// S2: a paused review resumes at its join, a line between joins goes to the next; past the last it wraps to the first.
pub fn start_from_line(cut: &Cut, line: f64) -> (usize, Start) {
    for join in 0..joins(cut) {
        let Window { from, to } = window(&cut.segs, join);
        if line < from {
            return (join, Start::SeekTo(from));
        }
        if line < to {
            return (join, Start::PlayOn);
        }
    }
    let first = if cut.segs.len() >= 2 {
        window(&cut.segs, 0).from
    } else {
        0.0
    };
    (0, Start::SeekTo(first))
}

pub fn reviewing_status(cut: &Cut, join: usize) -> String {
    format!(
        "reviewing cut {} of {} \u{2014} {:.0} s before and {:.0} s after the join at {}",
        join + 1,
        joins(cut),
        REVIEW_PAD_SECONDS,
        REVIEW_AFTER_SECONDS,
        tools::mm_ss(cut.segs[join].e)
    )
}

/// Which join is being heard, and whether the line has been seen inside its window yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Review {
    pub join: usize,
    pub armed: bool,
}

/// S2's start; `armed` once the line is in the window (at once for a play-on).
pub fn start(cut: &Cut, line: f64) -> Review {
    let (join, begun) = start_from_line(cut, line);
    Review {
        join,
        armed: matches!(begun, Start::PlayOn),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Stay,
    Seek,
    Done,
    /// Somebody moved the line (S5).
    Lost,
}

/// One tick: once the seconds after a join have played, seek to the next run-up, or play on into it (S3).
pub fn tick(cut: &Cut, review: &mut Review, line: f64) -> Move {
    let last = joins(cut).saturating_sub(1);
    if review.join > last {
        return Move::Done;
    }

    let here = window(&cut.segs, review.join);
    if line < here.from {
        return if review.armed { Move::Lost } else { Move::Stay };
    }
    if line < here.to {
        review.armed = true;
        return Move::Stay;
    }

    // A run-up already under the line is played into, not sought, so short clips are heard once, in order.
    while review.join < last {
        review.join += 1;
        review.armed = false;
        let next = window(&cut.segs, review.join);
        if line < next.from {
            return Move::Seek;
        }
        if line < next.to {
            review.armed = true;
            return Move::Stay;
        }
    }
    Move::Done
}

/// F2.2 S5 for the review's seek: the next run-up, once within the preload lead of the window's end, where the page
/// prerolls the spare. `None` when farther off, already played into, or after the last join.
pub fn seek_ahead(cut: &Cut, review: &Review, line: f64) -> Option<f64> {
    let last = joins(cut).checked_sub(1)?;
    if review.join >= last {
        return None;
    }
    let here = window(&cut.segs, review.join);
    if line < here.from || line >= here.to {
        return None;
    }
    if here.to - line > crate::preview::PRELOAD_LEAD_SECONDS {
        return None;
    }
    (review.join + 1..=last)
        .map(|join| window(&cut.segs, join))
        .find(|next| here.to < next.from)
        .map(|next| next.from)
}

pub const LINE_MOVED: &str =
    "the line was moved \u{2014} the cut review is over; ▶✂✂ starts it again";

/// §A gives this press a ⏸ face and no status, so it reports the button's own live tooltip.
pub const PAUSE_STATUS: &str = "pause the cut review";

pub fn reviewed_all(cut: &Cut) -> String {
    format!("reviewed all {} cuts", joins(cut))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pressed {
    PausedAndEnded {
        status: &'static str,
    },
    Refused(&'static str),
    Started {
        join: usize,
        seek_to: Option<f64>,
        status: String,
    },
}

pub fn pressed(player: &mut Player, cut: &Cut) -> Pressed {
    // S5: running, it pauses, which ends the review: resuming from here is ▶✂'s job.
    if player.reviewing && player.transport.playing {
        player.transport.playing = false;
        player.reviewing = false;
        return Pressed::PausedAndEnded {
            status: PAUSE_STATUS,
        };
    }

    if let Some(reason) = refused(cut) {
        return Pressed::Refused(reason);
    }

    // The review is the ▶✂ preview with one more hand on the line, not a fourth kind of preview.
    player.reviewing = true;
    player.cut_only = true;
    player.transport.started = true;
    player.transport.playing = true;

    let line = player.playhead.unwrap_or(0.0);
    let (join, begun) = start_from_line(cut, line);
    let seek_to = match begun {
        Start::PlayOn => None,
        Start::SeekTo(from) => Some(from),
    };
    // A seek moves the line to the run-up now, so status and player agree before the first tick.
    player.playhead = seek_to.or(player.playhead);
    Pressed::Started {
        join,
        seek_to,
        status: reviewing_status(cut, join),
    }
}

/// ▶ or ▶✂ during a review (S5): the review ends, and whatever plays plays on as the plain cut.
pub fn switch_over(player: &mut Player) -> bool {
    let was = player.reviewing;
    player.reviewing = false;
    was
}
