//! F2.12 S5 + F2.8 (2026-11-19) — an insert laid OVER the footage is ONE thing on the band, however many scenes it
//! covers. It is written one piece per kept stretch ([`crate::cut_insert::place`]); this reads the pieces back as one
//! span: drawn as one violet outline with one name plate, its two outer edges dragged to resize it, its plate's form
//! and right-click working on all of it. A resize takes the insert out — the footage under it given back to its
//! camera — and lays it over the new seconds, so the footage it uncovers comes back and the footage it newly covers
//! gives way; it may run across scene boundaries and gaps.
//!
//! The data loss this replaces (the user's cut, 2026-11-19): an over-insert's edges were a CLIP's edges
//! ([`crate::cut::Seg::is_insert`] is false for one with `s < e`, so the band's trim took them), and a drag of
//! one inward moved the segment's own start or end, leaving the seconds it uncovered as a hole in the cut — the
//! footage under the insert was never given back. Outward the trim stopped at the neighbouring footage, so the insert
//! could only shrink, and every shrink dropped footage.

use crate::cut::{Cut, Seg};
use crate::cut_copy::footage_stretches;
use crate::cut_insert::{
    base_name, kind, lay_over_footage, nothing_under, take_placement, Kind, Placement, GONE,
};
use crate::cut_select::MIN_SCENE_SECONDS;
use crate::tools;

/// One insert laid over the footage, as the band shows it: its pieces' indices in `segs`, in time order, and the
/// seconds from the first piece's start to the last one's end.
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub pieces: Vec<usize>,
    pub from: f64,
    pub to: f64,
}

impl Span {
    /// The piece the span is named by: its first.
    pub fn first(&self) -> usize {
        self.pieces[0]
    }

    /// Where it stands, as the live form and [`take_placement`] find it.
    pub fn placement(&self, segs: &[Seg]) -> Placement {
        Placement::Segs {
            ins: segs[self.first()].ins.clone(),
            from: self.from,
            to: self.to,
        }
    }
}

/// Whether `seg` is a piece of an insert laid over the footage (a pasted copy is footage, a splice has no seconds).
pub fn is_piece(seg: &Seg) -> bool {
    seg.is_overwrite_insert() && seg.copy_seconds().is_none()
}

/// Every over-insert of `segs` as one span each: pieces of one file heard the same way, next to each other in time
/// with nothing else between them (a gap the cut drops is not something; a scene is).
pub fn spans(segs: &[Seg]) -> Vec<Span> {
    let mut order: Vec<usize> = (0..segs.len()).collect();
    order.sort_by(|a, b| segs[*a].s.total_cmp(&segs[*b].s).then(a.cmp(b)));
    let mut out: Vec<Span> = Vec::new();
    let mut open = false;
    for index in order {
        let seg = &segs[index];
        if !is_piece(seg) {
            open = false;
            continue;
        }
        if let Some(span) = out.last_mut().filter(|_| open) {
            let head = &segs[span.first()];
            if head.ins == seg.ins && head.mute == seg.mute {
                span.pieces.push(index);
                span.to = span.to.max(seg.e);
                continue;
            }
        }
        out.push(Span {
            pieces: vec![index],
            from: seg.s,
            to: seg.e,
        });
        open = true;
    }
    out
}

/// The span the piece at `index` belongs to.
pub fn span_of(segs: &[Seg], index: usize) -> Option<Span> {
    spans(segs)
        .into_iter()
        .find(|span| span.pieces.contains(&index))
}

/// Whether the span's edges may be dragged: a picture laid over (a video, a card). A sound's pieces each read their
/// own part of the file, which a resize would have to keep in step; it is retimed through its form.
pub fn resizable(segs: &[Seg], span: &Span) -> bool {
    kind(&segs[span.first()].ins) != Kind::Audio
}

/// The span's shortest length: a scene's ([`MIN_SCENE_SECONDS`]), the floor the insert form keeps too.
pub const MIN_SECONDS: f64 = MIN_SCENE_SECONDS;

/// Lay the insert of `span` over `from..to` instead: taken out (its footage given back to the camera it stood in
/// for, joined up again) and laid over the new seconds, one piece per kept stretch as Insert lays it. Refused,
/// with `cut` untouched, under [`MIN_SECONDS`] or where the new seconds keep no footage. Answers where it now stands.
pub fn relay(cut: &mut Cut, span: &Span, from: f64, to: f64) -> Result<Span, String> {
    let head = cut
        .segs
        .get(span.first())
        .filter(|seg| is_piece(seg))
        .cloned()
        .ok_or_else(|| GONE.to_string())?;
    let (from, to) = (from.min(to), from.max(to));
    if to - from < MIN_SECONDS - 1e-9 {
        return Err(too_short(&head.ins));
    }
    let mut next = cut.clone();
    take_placement(&mut next, &span.placement(&cut.segs)).ok_or_else(|| GONE.to_string())?;
    if footage_stretches(&next, from, to).is_empty() {
        return Err(nothing_under(&head.ins, from));
    }
    let card = Seg {
        s: from,
        e: to,
        ins: head.ins.clone(),
        mute: head.mute,
        ..Default::default()
    };
    lay_over_footage(&mut next, &card);
    *cut = next;
    spans(&cut.segs)
        .into_iter()
        .find(|landed| {
            let seg = &cut.segs[landed.first()];
            seg.ins == card.ins && landed.from >= from - 1e-9 && landed.to <= to + 1e-9
        })
        .ok_or_else(|| GONE.to_string())
}

/// The refusal of a resize under the floor.
pub fn too_short(path: &str) -> String {
    format!(
        "{} cannot be shorter than {MIN_SECONDS:.1} s \u{2014} it stays as it was",
        base_name(path)
    )
}

/// What the page says when an over-insert's edge was dragged.
pub fn resized_status(path: &str, from: f64, to: f64) -> String {
    format!(
        "Insert {} resized to {}\u{2013}{} \u{2014} the footage it uncovered is back \u{2014} \u{21b6} Undo takes it \
         back",
        base_name(path),
        tools::mm_ss(from),
        tools::mm_ss(to)
    )
}

/// What the page says when an over-insert in hand was nudged along the cut.
pub fn moved_status(path: &str, from: f64, to: f64) -> String {
    format!(
        "Insert {} moved to {}\u{2013}{} \u{2014} \u{21b6} Undo takes it back",
        base_name(path),
        tools::mm_ss(from),
        tools::mm_ss(to)
    )
}
