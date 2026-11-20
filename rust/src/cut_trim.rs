//! F2.8 (Trim and move), `spec/05-cut.md` F2.8.
//! The left button on a clip border drags it (an end stops at a scene's worth of length, the next clip and the recording's end; on release a landed-against neighbour merges). The right-drag slide is gone (2026-11-19): a recording is placed by its name and lined up by ▶ Prepare's sound sync.
//! Shared §10 numbers are read from [`crate::cut_select`]: [`crate::cut_select::SNAP_PX`] (flush within 8 px), [`crate::cut_select::MIN_SECONDS`] (0.04 s counts as touching), [`crate::cut_select::MIN_SCENE_SECONDS`] (shortest scene a border may leave).
//! No UI is wired here; the widget layer reports pixels and draws what these return.

use crate::cut::Seg;
use crate::cut_select::{MIN_SCENE_SECONDS, MIN_SECONDS, SNAP_PX};
use crate::tools;

/// F2.8 S1: how near a clip border the pointer must be for the left button to take it (`spec/inventory/cut.md` "Trim: edges within 6 px (own side first)"), the shortest of §10's grab reaches.
pub const EDGE_GRAB_PX: f64 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Border {
    Start,
    End,
}

/// F2.8 S1: the nearest clips before and after `segs[index]` BY POSITION on the timeline, not index. A segment overlapping this one (a card over it, or an edit mid-trim) bounds nothing, else a clip is fenced in by its own overlay.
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

/// F2.8 S1: where the dragged border may go: an end not below `start + 1 s` and not past the next clip's start or the recording's end; a start not above `end - 1 s` and not below the previous clip's end or the recording's start (the 1 s is `// P.policy.minSceneSeconds`, read from [`crate::cut_select`]).
/// Clamped, never snapped: the border follows the pointer and stops at a wall (`39` stays `39` short of a clip at 40).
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

/// F2.8 S1: is this a new edge at all? A drag landing back where it started is not an edit and must not push history.
pub fn trims(
    segs: &[Seg],
    index: usize,
    border: Border,
    t: f64,
    rec_start: f64,
    rec_end: f64,
) -> bool {
    let Some(held) = segs.get(index) else {
        return false;
    };
    let now = match border {
        Border::End => held.e,
        Border::Start => held.s,
    };
    clamp_edge(segs, index, border, t, rec_start, rec_end) != now
}

/// F2.8 S1 ("picture scrubs live (throttled)"): least time between two scrub seeks, `spec/inventory/cut.md`'s "live scrub throttled 90 ms". No `P.*` id (precedent: `machine.jpegQuality`).
pub const SCRUB_MS: u64 = 90;

/// F2.8 S1: may this tick scrub the picture? Accurate seeks flush the pipeline, so at most every [`SCRUB_MS`]; `None` (not scrubbed yet) always does.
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

/// F2.8 S1: is this segment a card (spliced or overwriting, anything with `ins`)? [`Seg::is_insert`] alone would miss an overwriting card, and merging one would eat the clip it covers.
fn is_card(seg: &Seg) -> bool {
    !seg.ins.is_empty()
}

/// §7 (`Inserts are files: never trimmed`): a card has no edge to grab; trimming would edit a file, not the cut. The merge half is [`merge_pair`], which refuses a card partner.
pub fn trimmable(seg: &Seg) -> bool {
    !is_card(seg)
}

/// F2.8 S1 ("on release a neighbour within 0.04 s merges (same camera only, never an insert)"): the clip this one has come to touch, or nothing. [`crate::cut_select::MIN_SECONDS`] (`// P.eng.minPieceSeconds`) is a frame or two, not a visible gap, else a hole removed mid-scene would be closed again. A card ([`is_card`], wider than [`crate::cut::Seg::is_insert`]) is refused on both sides: an overwriting card's borders are other clips' own.
pub fn merge_pair(segs: &[Seg], held: usize) -> Option<usize> {
    let held_seg = segs.get(held)?;
    let near = |a: f64, b: f64| (a - b).abs() <= MIN_SECONDS;
    let pair = segs.iter().enumerate().find(|(other, seg)| {
        *other != held
            && !is_card(seg)
            && seg.cam == held_seg.cam
            && (near(seg.s, held_seg.e) || near(seg.e, held_seg.s))
    });
    if is_card(held_seg) {
        return None;
    }
    pair.map(|(other, _)| other)
}

/// F2.8 S1: join the pair in place: widen the earlier piece over the neighbour, drop it, and clear the survivor's `split` (a deliberate
/// Split survives until something joins it). Returns the held index and clips removed; the earlier piece keeps its identity.
pub fn merge(segs: &mut Vec<Seg>, held: usize) -> Option<(usize, usize)> {
    let other = merge_pair(segs, held)?;
    Some(join(segs, held, other))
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

/// F2.8 S1: what the merge says, with its own Undo sentence.
pub fn joined_status(start: f64, end: f64) -> String {
    format!(
        "joined into one scene, {} \u{2013} {} ({}) \u{2014} \u{21b6} Undo puts the border back",
        tools::mm_ss(start),
        tools::mm_ss(end),
        tools::tenths(end - start)
    )
}

/// F2.4 (a held clip nudged by the keys, `window_line_step`): where the scene's start lands when slid to `to`, length kept. Bounded by its recording and the nearest clips, then snapped flush to a bound within [`crate::cut_select::SNAP_PX`] pixels (the near one first). Pixels because the reach is the hand's. Footage and cards share one geometry.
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

/// §7 ("one Undo per drag"): push only on the first real move of a hold.
pub fn pushes_undo(moved: bool, already_pushed: bool) -> bool {
    moved && !already_pushed
}

/// F2.8 S1: the tooltip saying a border is grabbable; the reach is [`EDGE_GRAB_PX`] (`// layout.edgeGrabPx`).
pub const TRIM_TIP: &str = "press within 6 px of a clip border to drag that border";

/// F2.8 S1: strip row heights in px: ruler on top, kept bar the rest, shared by painter and size request.
pub const RULER_H: f64 = 16.0;
pub const BAR_H: f64 = 32.0;

/// F2.8 S1: where each clip border is drawn, px from the strip's origin. Shared with the press side so a grabbed border is the seen pixel. An insert has no borders (`spec/05-cut.md` rule 8).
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

/// F2.8 S1: which border of which box a press x takes, over the whole layout: [`grab_border`] on every box, nearest wins, inserts skipped.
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

/// F2.8: one box on the placeholder strip: position and width in px, with the flags the painter needs (inserts are files, never trimmed, `spec/05-cut.md` rule 8) and `index` for `press_trim_border`-style seams.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Box_ {
    pub x: f64,
    /// Width in px, never negative.
    pub w: f64,
    pub index: usize,
    /// True for an insert, spliced or laid over ([`is_card`]): violet, outside every trim reach (rule 8). An
    /// over-insert's own edges resize it instead (`ui::cut_insert_edge`, 2026-11-19); taken as a clip's, a drag
    /// inward dropped the footage it uncovered from the cut.
    pub insert: bool,
}

/// F2.8 S1: the boxes the kept-bar band draws, one per segment at `pps`, held here so a test and the press side share the mapping. Inserts come back flagged, not skipped.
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

/// F2.8 S1: the ruler row: a tick every `every_seconds` up to `rec_end`, labelled as `spec/img/05-trim.png` prints them (`0:00`, `0:30`, `1:00`), without the tenth [`preview::clock`] carries. A non-positive span, zoom or spacing answers with no ticks.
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
