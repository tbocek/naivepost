//! F2.9 (Copy, Paste) — `spec/05-cut.md` F2.9.

use crate::cut::{Cut, Seg};
use crate::cut_select::{Scope, Selection, MIN_SCENE_SECONDS};
use crate::timeline::Recording;
use crate::{timeline, tools};

pub const DROPPED: &str = "the copy is dropped";

/// F2.9 S1: the copy in hand; "what was drawn on is what is copied": footage from the pictures, sound from a lane.
#[derive(Debug, Clone, PartialEq)]
pub struct Hand {
    pub from: f64,
    pub length: f64,
    pub scope: Scope,
}

impl Hand {
    fn is_footage(&self) -> bool {
        matches!(self.scope, Scope::Footage { .. })
    }

    /// The file a sound copy came from; a footage copy is windowed from it too (S3).
    pub fn recording(&self) -> Option<&str> {
        match &self.scope {
            Scope::Sound { recording } => Some(recording),
            Scope::Footage { .. } => None,
        }
    }

    fn row(&self) -> i32 {
        match self.scope {
            Scope::Footage { row } if row != crate::cut_select::ANY_ROW => row as i32,
            Scope::Footage { .. } => 0,
            Scope::Sound { .. } => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Take {
    Taken(Hand),
    TooShort(String),
    NothingSelected(&'static str),
}

/// F2.9 S1: at least `MIN_SCENE_SECONDS`; a drag may run either way (F2.6), so the band is normalised first.
pub fn copy(selection: Option<&Selection>) -> Take {
    let Some(band) = selection else {
        return Take::NothingSelected(
            "select a stretch of the pictures or of their sound first \u{2014} \u{29c9} Copy takes the selection in hand",
        );
    };
    let (from, end) = if band.start <= band.end {
        (band.start, band.end)
    } else {
        (band.end, band.start)
    };
    let length = end - from;
    if length < MIN_SCENE_SECONDS {
        // Two decimals: half a second must not read as "under 1 s" with a number that rounds to it.
        return Take::TooShort(format!(
            "the selection is {length:.2} s \u{2014} under 1 s there is nothing worth copying"
        ));
    }
    Take::Taken(Hand {
        from,
        length,
        scope: band.scope.clone(),
    })
}

pub fn copied_status(hand: &Hand) -> String {
    let span = (hand.from, hand.from + hand.length);
    match &hand.scope {
        Scope::Sound { recording } => format!(
            "copied {} of {recording} ({} \u{2013} {}) \u{2014} click where it goes, then \u{29c9} Paste",
            tools::tenths(hand.length),
            tools::mm_ss(span.0),
            tools::mm_ss(span.1)
        ),
        Scope::Footage { .. } => format!(
            "copied {} \u{2013} {} ({}) \u{2014} click where it goes, then \u{29c9} Paste",
            tools::mm_ss(span.0),
            tools::mm_ss(span.1),
            tools::tenths(hand.length)
        ),
    }
}

pub const NO_LINE_YET: &str = "click the timeline where the copy goes first";

/// F2.9 S2: a footage paste's spliced `copy:<seconds>` card, to three decimals so a hand-placed second survives.
pub fn spliced(hand: &Hand, at: f64) -> Seg {
    Seg {
        s: at,
        e: at,
        ins: format!("copy:{:.3}", hand.from),
        dur: hand.length,
        cam: hand.row(),
        ..Default::default()
    }
}

/// The kept footage spans overlapping `[from, to)`, in time order.
pub fn footage_stretches(cut: &Cut, from: f64, to: f64) -> Vec<(f64, f64)> {
    let mut spans: Vec<(f64, f64)> = cut
        .segs
        .iter()
        .filter(|seg| seg.ins.is_empty() && seg.s < to && seg.e > from)
        .map(|seg| (seg.s.max(from), seg.e.min(to)))
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    spans
}

/// Below this a laid sound piece would be a blink, and the footage either side split for nothing.
pub const MIN_SOUND_PIECE_SECONDS: f64 = 0.05;

/// The part of `[from, to)` a segment offers a laid sound; `None` under the floor.
pub fn sound_piece_overlap(seg: &Seg, from: f64, to: f64) -> Option<(f64, f64)> {
    if !seg.ins.is_empty() {
        return None;
    }
    let start = seg.s.max(from);
    let stop = seg.e.min(to);
    let overlap = stop - start;
    if overlap > MIN_SOUND_PIECE_SECONDS || (overlap - MIN_SOUND_PIECE_SECONDS).abs() < 1e-9 {
        Some((start, stop))
    } else {
        None
    }
}

/// F2.9 S2: the copied sound in one piece per kept stretch, each with its own part of the file.
pub fn lay_pieces(cut: &Cut, path: &str, hand: &Hand, at: f64, file_seconds: f64) -> Vec<Seg> {
    let to = at + hand.length;
    // Through the floor, as in [`lay_over`]: a stretch too short for a piece is not split either.
    cut.segs
        .iter()
        .filter_map(|seg| sound_piece_overlap(seg, at, to))
        .map(|(start, stop)| Seg {
            s: start,
            e: stop,
            ins: path.to_string(),
            // A piece after a hole resumes mid-file.
            ss: file_seconds + (start - at),
            lane: hand.recording().unwrap_or_default().to_string(),
            ..Default::default()
        })
        .collect()
}

/// F2.9 S2: lay the copied sound over the kept footage at `at`; returns the pieces laid (0: no picture under it).
pub fn lay_over(cut: &mut Cut, path: &str, hand: &Hand, at: f64, file_seconds: f64) -> usize {
    let to = at + hand.length;
    let pieces = lay_pieces(cut, path, hand, at, file_seconds);
    if pieces.is_empty() {
        return 0;
    }
    let mut out: Vec<Seg> = Vec::with_capacity(cut.segs.len() + pieces.len() * 2);
    for seg in &cut.segs {
        if !seg.ins.is_empty() || seg.e <= at || seg.s >= to {
            out.push(seg.clone());
            continue;
        }
        // An overlap under the floor lays no piece, so it must not split anything either.
        if sound_piece_overlap(seg, at, to).is_none() {
            out.push(seg.clone());
            continue;
        }
        let head = (seg.s, seg.s.max(at));
        let tail = (seg.e.min(to), seg.e);
        if head.1 > head.0 {
            out.push(Seg {
                s: head.0,
                e: head.1,
                ..seg.clone()
            });
        }
        for piece in &pieces {
            if piece.s < seg.e && piece.e > seg.s {
                let (from, to) = (piece.s.max(seg.s), piece.e.min(seg.e));
                out.push(Seg {
                    s: from,
                    e: to,
                    cam: seg.cam,
                    ..piece.clone()
                });
            }
        }
        if tail.1 > tail.0 {
            out.push(Seg {
                s: tail.0,
                e: tail.1,
                ..seg.clone()
            });
        }
    }
    cut.segs = out;
    pieces.len()
}

/// F2.9 S2/S3: which second INSIDE the source the hand's opening second is.
pub fn file_seconds(cut: &Cut, filmed: &[Recording], hand: &Hand) -> f64 {
    let recording = match hand.recording() {
        Some(base) => filmed.iter().find(|rec| rec.base == base).cloned(),
        None => None,
    }
    .or_else(|| {
        let by_time = hand.recording().is_none_or(|base| {
            base.strip_prefix("cam")
                .is_some_and(|row| row.parse::<u32>().is_ok())
        });
        by_time
            .then(|| {
                filmed
                    .iter()
                    .find(|rec| rec.start <= hand.from && hand.from < rec.end)
                    .cloned()
            })
            .flatten()
    });
    let Some(recording) = recording else {
        return 0.0;
    };
    timeline::local_at(
        hand.from,
        recording.start,
        0.0,
        timeline::shift_of(cut, &recording.base),
    )
    .max(0.0)
}

/// F2.9 S2: the whole paste in one call, so the copy is consumed only when a paste happened.
pub fn paste(
    cut: &mut Cut,
    hand: &mut Option<Hand>,
    at: Option<f64>,
    path: &str,
    file_seconds: f64,
    session: &[String],
) -> Result<String, String> {
    let Some(at) = at else {
        return Err(NO_LINE_YET.to_string());
    };
    let Some(held) = hand.as_ref() else {
        return Err(
            "nothing is in hand \u{2014} \u{29c9} Copy takes a selection there first".to_string(),
        );
    };
    if held.is_footage() {
        let was = crate::cut_screen::cut_seconds(cut);
        cut.segs.push(spliced(held, at));
        // As Insert splices a card (F2.12 S5): the scene at the line splits and the list is in time order again.
        cut.segs = crate::cut::spliced(std::mem::take(&mut cut.segs));
        let from = held.from;
        let length = held.length;
        *hand = None;
        return Ok(pasted_status(
            length,
            from,
            at,
            crate::cut_screen::cut_seconds(cut),
            was,
        ));
    }
    let recording = held.recording().unwrap_or_default().to_string();
    if !session.iter().any(|base| base == &recording) {
        return Err(no_source(&recording));
    }
    let length = held.length;
    let pieces = lay_over(cut, path, held, at, file_seconds);
    if pieces == 0 {
        return Err(no_footage_status(at));
    }
    *hand = None;
    Ok(laid_status(length, &recording, pieces, at))
}

/// F2.9 S2: both totals, since "the video got longer" is only checkable against what it was.
pub fn pasted_status(length: f64, from: f64, at: f64, now: f64, was: f64) -> String {
    format!(
        "pasted {} from {} at {} \u{2014} the cut is {}, was {}",
        tools::tenths(length),
        tools::mm_ss(from),
        tools::mm_ss(at),
        tools::mm_ss(now),
        tools::mm_ss(was)
    )
}

pub fn laid_status(length: f64, recording: &str, stretches: usize, at: f64) -> String {
    let over = if stretches > 1 {
        format!("{stretches} stretches of footage")
    } else {
        "the footage".to_string()
    };
    format!(
        "laid {} of {recording} over {over} at {}",
        tools::tenths(length),
        tools::mm_ss(at)
    )
}

pub fn no_footage_status(at: f64) -> String {
    format!(
        "the cut keeps no footage at {} \u{2014} a sound needs a picture under it",
        tools::mm_ss(at)
    )
}

pub fn no_source(base: &str) -> String {
    format!(
        "{base} is not in the session any more \u{2014} the copied sound has nowhere to come from"
    )
}
