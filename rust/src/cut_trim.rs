//! F2.8 Trim and move (`spec/05-cut.md`): clip-border drags, their walls and merges; no UI here.

use crate::cut::Seg;
use crate::cut_select::{MIN_SCENE_SECONDS, MIN_SECONDS, SNAP_PX};
use crate::tools;

pub const EDGE_GRAB_PX: f64 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Border {
    Start,
    End,
}

/// The nearest clips before and after `segs[index]` by timeline position; an overlapping segment bounds nothing.
fn neighbours(segs: &[Seg], index: usize) -> (f64, f64) {
    let Some(held) = segs.get(index) else {
        return (f64::MIN, f64::MAX);
    };
    let mut before = f64::MIN;
    let mut after = f64::MAX;
    for (other, seg) in segs.iter().enumerate() {
        if other == index {
            continue;
        }
        if seg.e <= held.s && seg.e > before {
            before = seg.e;
        }
        if seg.s >= held.e && seg.s < after {
            after = seg.s;
        }
    }
    (before, after)
}

/// Where the dragged border may go: within the 1 s scene minimum, the neighbours and the recording; never snapped.
pub fn clamp_edge(
    segs: &[Seg],
    index: usize,
    border: Border,
    t: f64,
    rec_start: f64,
    rec_end: f64,
) -> f64 {
    let Some(held) = segs.get(index) else {
        return t;
    };
    let (before, after) = neighbours(segs, index);
    match border {
        Border::End => t.clamp(
            held.s + MIN_SCENE_SECONDS,
            (rec_end.min(after)).max(held.s + MIN_SCENE_SECONDS),
        ),
        Border::Start => t.clamp(
            (rec_start.max(before)).min(held.e - MIN_SCENE_SECONDS),
            held.e - MIN_SCENE_SECONDS,
        ),
    }
}

pub const SCRUB_MS: u64 = 90;

/// At most every [`SCRUB_MS`] (accurate seeks flush the pipeline); `None` (not scrubbed yet) always scrubs.
pub fn scrubs(last_ms: Option<u64>, now_ms: u64) -> bool {
    last_ms.is_none_or(|then| now_ms.saturating_sub(then) >= SCRUB_MS)
}

pub fn trim_status(clip_no: usize, start: f64, end: f64) -> String {
    format!(
        "clip {clip_no}: {} \u{2013} {} ({})",
        tools::mm_ss(start),
        tools::mm_ss(end),
        tools::tenths(end - start)
    )
}

/// Anything with `ins`: [`Seg::is_insert`] alone misses an overwriting card, and merging one eats the clip it covers.
fn is_card(seg: &Seg) -> bool {
    !seg.ins.is_empty()
}

/// §7: a card has no edge to grab (inserts are files, never trimmed).
pub fn trimmable(seg: &Seg) -> bool {
    !is_card(seg)
}

pub fn merge_at_border(segs: &mut Vec<Seg>, held: usize, border: Border) -> Option<usize> {
    let seg = segs.get(held).filter(|seg| !is_card(seg))?;
    let at = match border {
        Border::Start => seg.s,
        Border::End => seg.e,
    };
    let cam = seg.cam;
    let other = segs.iter().enumerate().position(|(other, seg)| {
        let touching = match border {
            Border::Start => seg.e,
            Border::End => seg.s,
        };
        other != held && !is_card(seg) && seg.cam == cam && (touching - at).abs() <= MIN_SECONDS
    })?;
    join(segs, held, other);
    Some(held.min(other))
}

fn join(segs: &mut Vec<Seg>, held: usize, other: usize) -> (usize, usize) {
    let (first, second) = if held < other {
        (held, other)
    } else {
        (other, held)
    };
    segs[first].s = segs[first].s.min(segs[second].s);
    segs[first].e = segs[first].e.max(segs[second].e);
    // The closed border may be the survivor's own split flag: the earlier piece stays and runs on through it.
    segs[first].split = false;
    segs.remove(second);
    (held, 1)
}

pub fn joined_status(start: f64, end: f64) -> String {
    format!(
        "joined into one scene, {} \u{2013} {} ({}) \u{2014} \u{21b6} Undo puts the border back",
        tools::mm_ss(start),
        tools::mm_ss(end),
        tools::tenths(end - start)
    )
}

/// F2.4: the start slid to `to`, length kept, bounded, then snapped flush within [`crate::cut_select::SNAP_PX`].
pub fn slide_scene(
    segs: &[Seg],
    index: usize,
    to: f64,
    rec_start: f64,
    rec_end: f64,
    pps: f64,
) -> f64 {
    let Some(held) = segs.get(index) else {
        return to;
    };
    let length = held.e - held.s;
    let (before, after) = neighbours(segs, index);
    let lo = rec_start.max(before);
    let hi = (rec_end.min(after) - length).max(lo);
    let reach = SNAP_PX / pps.max(0.001);
    if (to - lo).abs() <= reach {
        return lo;
    }
    if (to - hi).abs() <= reach {
        return hi;
    }
    to.clamp(lo, hi)
}

pub const TRIM_TIP: &str = "press within 6 px of a clip border to drag that border";

pub const RULER_H: f64 = 16.0;
pub const BAR_H: f64 = 32.0;

pub fn border_positions(boxes: &[Box_]) -> Vec<(f64, usize, Border)> {
    boxes
        .iter()
        .filter(|b| !b.insert)
        .flat_map(|b| {
            [
                (b.x, b.index, Border::Start),
                (b.x + b.w, b.index, Border::End),
            ]
        })
        .collect()
}

pub fn border_at(boxes: &[Box_], px: f64) -> Option<(usize, Border)> {
    let mut best: Option<(f64, usize, Border)> = None;
    for (edge, index, border) in border_positions(boxes) {
        let d = (px - edge).abs();
        if d <= EDGE_GRAB_PX && best.is_none_or(|(bd, _, _)| d < bd) {
            best = Some((d, index, border));
        }
    }
    best.map(|(_, index, border)| (index, border))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Box_ {
    pub x: f64,
    pub w: f64,
    pub index: usize,
    /// An insert ([`is_card`]): outside every trim reach; an over-insert's edges resize it (`ui::cut_insert_edge`).
    pub insert: bool,
}

pub fn clip_boxes(segs: &[Seg], pps: f64) -> Vec<Box_> {
    segs.iter()
        .enumerate()
        .map(|(index, seg)| Box_ {
            x: seg.s.max(0.0) * pps,
            w: ((seg.e - seg.s).max(0.0)) * pps,
            index,
            insert: is_card(seg),
        })
        .collect()
}

/// Labels read `0:30`, without the tenth; a non-positive span, zoom or spacing gives no ticks.
pub fn ruler_ticks(rec_end: f64, pps: f64, every_seconds: f64) -> Vec<(f64, String)> {
    if rec_end <= 0.0 || pps <= 0.0 || every_seconds <= 0.0 {
        return Vec::new();
    }
    let sub_second = every_seconds < 1.0;
    let mut ticks = Vec::new();
    let mut n = 0u64;
    loop {
        let t = n as f64 * every_seconds;
        if t > rec_end + 1e-9 {
            break;
        }
        let label = if sub_second {
            let tenths = (t * 10.0).round() as u64;
            format!("{}.{}", tools::mm_ss((tenths / 10) as f64), tenths % 10)
        } else {
            tools::mm_ss(t)
        };
        ticks.push((t * pps, label));
        n += 1;
    }
    ticks
}
