//! F2.12 S5 + F2.8: an insert laid OVER the footage, written one piece per kept stretch, read back as one span:
//! one outline and plate, its outer edges resized by taking it out and laying it over the new seconds.

use crate::cut::{Cut, Seg};
use crate::cut_copy::footage_stretches;
use crate::cut_insert::{
    base_name, kind, lay_over_footage, nothing_under, take_placement, Kind, Placement, GONE,
};
use crate::cut_select::MIN_SCENE_SECONDS;
use crate::tools;

/// One over-insert as the band shows it: its pieces' indices in time order and their overall seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub pieces: Vec<usize>,
    pub from: f64,
    pub to: f64,
}

impl Span {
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

/// Every over-insert as one span: pieces of one file heard the same way with no scene between them.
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

pub fn span_of(segs: &[Seg], index: usize) -> Option<Span> {
    spans(segs)
        .into_iter()
        .find(|span| span.pieces.contains(&index))
}

/// Only a picture laid over is dragged: a sound's pieces each read their own part of the file (retimed by form).
pub fn resizable(segs: &[Seg], span: &Span) -> bool {
    kind(&segs[span.first()].ins) != Kind::Audio
}

pub const MIN_SECONDS: f64 = MIN_SCENE_SECONDS;

/// Take the insert out (its footage given back) and lay it over `from..to`; refused, `cut` untouched, under
/// [`MIN_SECONDS`] or where nothing is kept.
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

pub fn too_short(path: &str) -> String {
    format!(
        "{} cannot be shorter than {MIN_SECONDS:.1} s \u{2014} it stays as it was",
        base_name(path)
    )
}

pub fn resized_status(path: &str, from: f64, to: f64) -> String {
    format!(
        "Insert {} resized to {}\u{2013}{} \u{2014} the footage it uncovered is back \u{2014} \u{21b6} Undo takes it \
         back",
        base_name(path),
        tools::mm_ss(from),
        tools::mm_ss(to)
    )
}

pub fn moved_status(path: &str, from: f64, to: f64) -> String {
    format!(
        "Insert {} moved to {}\u{2013}{} \u{2014} \u{21b6} Undo takes it back",
        base_name(path),
        tools::mm_ss(from),
        tools::mm_ss(to)
    )
}
