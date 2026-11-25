//! F2.7 Add, Split, Remove, ⌦ (`spec/05-cut.md`).

use crate::cut::{Fx, Seg};
use crate::cut_select::{Scope, Selection, ANY_ROW, MIN_SECONDS};

/// The three F2.7 verbs as (widget name, label, tooltip), in the spec's order.
pub const BUTTONS: [(&str, &str, &str); 3] = [
    (
        "add-button",
        "\u{ff0b} Add",
        "keep the selection as scenes \u{2014} one per filmed run",
    ),
    (
        "split-button",
        "| Split",
        "a border at each end of the selection \u{2014} nothing is removed",
    ),
    (
        "remove-button",
        "\u{ff0d} Remove",
        "drop exactly the selection \u{2014} the cut keeps everything else until you undo",
    ),
];

/// What ＋ Add warns with while a sound selection makes it the wrong button; `None` when its plain tooltip is right.
pub fn add_tip_now(sel: Option<&Selection>) -> Option<String> {
    match sel.map(|band| &band.scope) {
        Some(Scope::Sound { recording }) => Some(format!(
            "\u{ff0b} Add keeps footage \u{2014} this selection is {recording}'s sound"
        )),
        _ => None,
    }
}

pub use crate::tools::cutpass::SNAP_TOLERANCE_SECONDS;

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Applied {
        status: String,
        segs: Vec<Seg>,
        keeps_selection: bool,
        into_hand: bool,
    },
    Refused(String),
}

impl Outcome {
    pub fn status(&self) -> &str {
        match self {
            Outcome::Applied { status, .. } => status,
            Outcome::Refused(reason) => reason,
        }
    }
}

const UNDO_TAIL: &str = "\u{21b6} Undo (Ctrl+Z) takes it back";

/// F2.7 writes － Remove's tail without the shortcut.
const REMOVE_UNDO_TAIL: &str = "\u{21b6} Undo takes it back";

fn kept_scene(row: usize, start: f64, end: f64) -> Seg {
    Seg {
        s: start,
        e: end,
        cam: row as i32,
        ..Default::default()
    }
}

/// F2.7 ＋ Add: one kept scene per filmed run inside the band, both ends snapped, the span taken off every other row.
pub fn add(sel: Option<&Selection>, segs: &[Seg], snap_points: &[f64]) -> Outcome {
    let Some(band) = sel else {
        return Outcome::Refused("drag a region on a track first".to_string());
    };
    if let Scope::Sound { recording } = &band.scope {
        return Outcome::Refused(format!(
            "\u{ff0b} Add keeps footage \u{2014} the selection is {recording}'s sound"
        ));
    }
    if band.length() < crate::cut_select::MIN_SCENE_SECONDS {
        // P.policy.minSceneSeconds as the keep verb's floor.
        return Outcome::Refused(format!(
            "nothing to add: {} selected, a scene is 1 s or more",
            crate::tools::tenths(band.length())
        ));
    }

    // Each end snaps on its own and two may land on one point: keep the snapped band where it is a scene, else
    // the band with one end snapped, else the band as drawn.
    let snapped = (
        snap_end(band.start, snap_points),
        snap_end(band.end, snap_points),
    );
    let floor = crate::cut_select::MIN_SCENE_SECONDS;
    let Some((start, end)) = [
        snapped,
        (snapped.0, band.end),
        (band.start, snapped.1),
        (band.start, band.end),
    ]
    .into_iter()
    .find(|(from, to)| to - from >= floor) else {
        return Outcome::Refused(format!(
            "nothing to add: {} after snapping to the nearest edges, a scene is 1 s or more",
            crate::tools::tenths(snapped.1 - snapped.0)
        ));
    };

    let row = match band.scope {
        Scope::Footage { row } => row,
        Scope::Sound { .. } => unreachable!("a sound selection refused above"),
    };
    let targets: Vec<usize> = match distinct_rows(segs) {
        rows if row == ANY_ROW && !rows.is_empty() => rows,
        _ if row == ANY_ROW => vec![0],
        _ => vec![row],
    };

    // Asked on the list before the add, else the kept scene looks like a row that stole from itself.
    let stolen_from: Option<i32> = segs
        .iter()
        .filter(|seg| is_footage(seg) && !targets.contains(&(seg.cam as usize)))
        .find(|seg| (seg.e.min(end) - seg.s.max(start)).max(0.0) >= MIN_SECONDS)
        .map(|seg| seg.cam);

    let mut out: Vec<Seg> = Vec::with_capacity(segs.len() + targets.len());
    for seg in segs {
        // A spliced card holds no session seconds and stands; an over-insert gives way like another camera's scene.
        if !is_footage(seg) {
            if seg.e > seg.s {
                out.extend(subtract_span(seg, start, end));
            } else {
                out.push(seg.clone());
            }
            continue;
        }
        if targets.contains(&(seg.cam as usize)) {
            if seg.s < start {
                out.push(clip(seg, seg.s, seg.e.min(start)));
            }
            if seg.e > end {
                out.push(clip(seg, seg.s.max(end), seg.e));
            }
            continue;
        }
        out.extend(subtract_span(seg, start, end));
    }
    for target in &targets {
        out.push(kept_scene(*target, start, end));
    }
    out.sort_by(|a, b| a.s.partial_cmp(&b.s).unwrap_or(std::cmp::Ordering::Equal));

    let status = match (targets.len(), stolen_from) {
        (_, Some(_)) => format!(
            "added on {}, and taken off the other camera \u{2014} {UNDO_TAIL}",
            cam_name(targets[0] as i32)
        ),
        (n, _) if n > 1 => format!("added on {} \u{2014} {UNDO_TAIL}", cam_name(0)),
        _ => format!("added \u{2014} {UNDO_TAIL}"),
    };
    Outcome::Applied {
        status,
        segs: out,
        keeps_selection: false,
        into_hand: false,
    }
}

pub fn snap_end(at: f64, points: &[f64]) -> f64 {
    let mut best: Option<(f64, f64)> = None;
    for &point in points {
        let distance = (point - at).abs();
        if distance > SNAP_TOLERANCE_SECONDS {
            continue;
        }
        if best.is_none_or(|(closest, _)| distance < closest) {
            best = Some((distance, point));
        }
    }
    best.map(|(_, point)| point).unwrap_or(at)
}

pub fn split(sel: Option<&Selection>, line: f64, segs: &[Seg]) -> Outcome {
    if let Some(Selection {
        scope: Scope::Sound { recording },
        ..
    }) = sel
    {
        return Outcome::Refused(format!(
            "| Split cuts footage \u{2014} the selection is {recording}'s sound"
        ));
    }

    let (from, to) = match sel {
        Some(band) => (band.start, band.end),
        None => (line, line),
    };

    // No band: a zero-width span keeps nothing, so ask whether the red line stands on kept footage.
    if sel.is_none() {
        if !footage_under_line(segs, line) {
            return Outcome::Refused(
                "| Split cuts at the red line \u{2014} click a track to put it somewhere"
                    .to_string(),
            );
        }
        let drawn = draw_borders(segs, &[line]);
        if drawn.len() == segs.len() {
            return Outcome::Refused(format!("nothing to split at {}", crate::tools::mm_ss(line)));
        }
        return Outcome::Applied {
            status: format!(
                "split at {} \u{2014} {} scenes, was {}",
                crate::tools::mm_ss(line),
                drawn.len(),
                segs.len()
            ),
            segs: drawn,
            keeps_selection: false,
            into_hand: true,
        };
    }

    if !footage_kept_between(segs, from, to) {
        return Outcome::Refused(format!(
            "nothing to split: the cut keeps nothing between {} and {}",
            crate::tools::mm_ss(from),
            crate::tools::mm_ss(to)
        ));
    }

    if sel.is_none() {
        let drawn = draw_borders(segs, &[line]);
        if drawn.is_empty() {
            return Outcome::Refused(format!("nothing to split at {}", crate::tools::mm_ss(line)));
        }
        return Outcome::Applied {
            status: format!(
                "split at {} \u{2014} {} scenes, was {}",
                crate::tools::mm_ss(line),
                segs.len(),
                segs.len()
            ),
            segs: drawn,
            keeps_selection: false,
            into_hand: true,
        };
    }

    let both = dedup_ends(from, to);
    if both.len() < 2 || (to - from) < 2.0 * MIN_SECONDS {
        return Outcome::Refused(format!(
            "nothing to split at {} \u{2013} {}",
            crate::tools::mm_ss(from),
            crate::tools::mm_ss(to)
        ));
    }

    let drawn = draw_borders(segs, &both);
    let named: Vec<String> = both
        .iter()
        .filter(|edge| a_border_was_drawn_at(segs, **edge))
        .map(|edge| crate::tools::mm_ss(*edge))
        .collect();
    if named.is_empty() {
        return Outcome::Refused(format!(
            "nothing to split at {} \u{2013} {}",
            crate::tools::mm_ss(from),
            crate::tools::mm_ss(to)
        ));
    }

    let status = if named.len() == 2 {
        format!(
            "split at {} and {} \u{2014} {} scenes, was {}",
            named[0],
            named[1],
            drawn.len(),
            segs.len()
        )
    } else {
        format!(
            "split at {} \u{2014} {} scenes, was {}",
            named[0],
            drawn.len(),
            segs.len()
        )
    };
    Outcome::Applied {
        status,
        segs: drawn,
        keeps_selection: true,
        into_hand: false,
    }
}

fn draw_borders(segs: &[Seg], edges: &[f64]) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::with_capacity(segs.len() + edges.len());
    for seg in segs {
        let mut pieces = vec![(seg.clone(), false)];
        for &edge in edges {
            let mut next: Vec<(Seg, bool)> = Vec::with_capacity(pieces.len() + 1);
            for (piece, marked) in pieces {
                if edge <= piece.s + MIN_SECONDS || edge >= piece.e - MIN_SECONDS {
                    next.push((piece, marked));
                    continue;
                }
                next.push((clip(&piece, piece.s, edge), marked));
                let mut right = clip(&piece, edge, piece.e);
                // Only a real split marks: a piece carried over from an earlier border keeps its own flag.
                right.split = true;
                next.push((right, true));
            }
            pieces = next;
        }
        out.extend(pieces.into_iter().map(|(piece, _)| piece));
    }
    out.sort_by(|a, b| a.s.partial_cmp(&b.s).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// A scene straddles `edge`; one merely starting or ending there means the border already existed.
fn a_border_was_drawn_at(segs: &[Seg], edge: f64) -> bool {
    segs.iter()
        .any(|seg| edge > seg.s + MIN_SECONDS && edge < seg.e - MIN_SECONDS)
}

/// F2.7 － Remove: remainders under [`MIN_SECONDS`] (`P.eng.minPieceSeconds`) drop with the selection.
pub fn remove(sel: Option<&Selection>, segs: &[Seg]) -> Outcome {
    let Some(band) = sel else {
        return Outcome::Refused("drag a region on a track first".to_string());
    };
    if let Scope::Sound { recording } = &band.scope {
        return Outcome::Refused(format!(
            "\u{ff0d} Remove drops footage \u{2014} the selection is {recording}'s sound"
        ));
    }
    if !footage_kept_between(segs, band.start, band.end) {
        return Outcome::Refused(format!(
            "nothing to remove: the cut keeps nothing between {} and {}",
            crate::tools::mm_ss(band.start),
            crate::tools::mm_ss(band.end)
        ));
    }

    let mut out: Vec<Seg> = Vec::with_capacity(segs.len());
    let mut dropped = 0.0_f64;
    for seg in segs {
        if !is_footage(seg) {
            out.push(seg.clone());
            continue;
        }
        let overlap = (seg.e.min(band.end) - seg.s.max(band.start)).max(0.0);
        if overlap <= 0.0 {
            out.push(seg.clone());
            continue;
        }
        dropped += overlap;
        for piece in subtract_span(seg, band.start, band.end) {
            out.push(piece);
        }
    }
    out.sort_by(|a, b| a.s.partial_cmp(&b.s).unwrap_or(std::cmp::Ordering::Equal));

    let status = if scene_split_in_two(segs, band.start, band.end) {
        format!(
            "removed {} \u{2014} the scene it went through is two now ({REMOVE_UNDO_TAIL})",
            crate::tools::tenths(dropped)
        )
    } else {
        format!(
            "removed {} \u{2014} {} scene(s), was {} ({REMOVE_UNDO_TAIL})",
            crate::tools::tenths(dropped),
            out.iter().filter(|s| is_footage(s)).count(),
            segs.iter().filter(|s| is_footage(s)).count()
        )
    };
    Outcome::Applied {
        status,
        segs: out,
        keeps_selection: false,
        into_hand: false,
    }
}

/// The band sat inside one kept scene and left a piece each side; a band at an existing edge only trims.
fn scene_split_in_two(segs: &[Seg], start: f64, end: f64) -> bool {
    let straddlers: Vec<&Seg> = segs
        .iter()
        .filter(|seg| {
            is_footage(seg)
                && seg.s < start - MIN_SECONDS
                && seg.e > end + MIN_SECONDS
                && start - seg.s >= MIN_SECONDS
                && seg.e - end >= MIN_SECONDS
        })
        .collect();
    straddlers.len() == 1
}

/// Matched by span and content: a held clip is a copy, and an edit since may have moved its index.
fn same_seg(a: &Seg, b: &Seg) -> bool {
    (a.s - b.s).abs() < 1e-9 && (a.e - b.e).abs() < 1e-9 && a.ins == b.ins && a.cam == b.cam
}

/// F2.7 ⌦, in order: a held effect; a held clip; a selection; the scene under the line.
pub fn delete_verb(
    held_effect: Option<&Fx>,
    held_clip: Option<&Seg>,
    sel: Option<&Selection>,
    scene_under_line: Option<&Seg>,
    segs: &[Seg],
) -> Outcome {
    let without = |gone: &Seg| -> Vec<Seg> {
        let mut left = segs.to_vec();
        if let Some(at) = left.iter().position(|seg| same_seg(seg, gone)) {
            left.remove(at);
        }
        left
    };
    if held_effect.is_some() {
        // The effect is the lane's to drop (`ui::remove_held_effect`); the scenes stay.
        return Outcome::Applied {
            status: format!("removed the effect \u{2014} {UNDO_TAIL}"),
            segs: segs.to_vec(),
            keeps_selection: false,
            into_hand: false,
        };
    }
    if let Some(clip) = held_clip {
        // The only door a spliced card has (§J rule 8), so it outranks even a live selection.
        let status = if clip.ins.is_empty() {
            format!(
                "removed the clip {} \u{2013} {} \u{2014} {UNDO_TAIL}",
                crate::tools::mm_ss(clip.s),
                crate::tools::mm_ss(clip.e)
            )
        } else {
            format!(
                "removed the card \u{2014} {} ({REMOVE_UNDO_TAIL})",
                clip.ins.as_str()
            )
        };
        return Outcome::Applied {
            status,
            segs: without(clip),
            keeps_selection: false,
            into_hand: false,
        };
    }
    if let Some(band) = sel {
        if let Scope::Sound { recording } = &band.scope {
            return Outcome::Refused(crate::cut_delete::drops_footage(recording));
        }
        let taken = segs
            .iter()
            .filter(|seg| is_footage(seg) && (seg.e.min(band.end) - seg.s.max(band.start)) > 0.0)
            .count();
        let left = segs.iter().filter(|seg| is_footage(seg)).count();
        let cut_down = match remove(Some(band), segs) {
            Outcome::Applied { segs, .. } => segs,
            Outcome::Refused(_) => segs.to_vec(),
        };
        return Outcome::Applied {
            status: format!("removed \u{2014} {taken} segment(s), was {left}"),
            segs: cut_down,
            keeps_selection: false,
            into_hand: false,
        };
    }
    if let Some(scene) = scene_under_line {
        return Outcome::Applied {
            status: format!("removed the scene under the line \u{2014} {UNDO_TAIL}"),
            segs: without(scene),
            keeps_selection: false,
            into_hand: false,
        };
    }
    Outcome::Refused(
        "nothing selected \u{2014} click a kept scene, or drag a region on a track".to_string(),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Badge {
    GreenBar,
    /// Clears it; nothing is removed (F2.6 S2).
    Selection,
    EmptyRow,
}

pub fn badge_action(badge: Badge) -> &'static str {
    match badge {
        Badge::GreenBar => "drop that scene",
        Badge::Selection => "clear the selection \u{2014} nothing is removed",
        Badge::EmptyRow => "drop this row",
    }
}

/// No path in `ins`. Wider than [`Seg::is_insert`]: a spliced copy is not footage to add, split or remove either.
fn is_footage(seg: &Seg) -> bool {
    seg.ins.is_empty()
}

fn clip(seg: &Seg, start: f64, end: f64) -> Seg {
    let mut out = seg.clone();
    out.s = start;
    out.e = end;
    out
}

fn duration_of(seg: &Seg) -> f64 {
    (seg.e - seg.s).max(0.0)
}

/// A remainder under [`MIN_SECONDS`] is dropped: a sliver under a frame plays as a flicker.
fn subtract_span(seg: &Seg, span_start: f64, span_end: f64) -> Vec<Seg> {
    let mut out = Vec::with_capacity(2);
    if seg.s < span_start {
        let piece = clip(seg, seg.s, span_start.min(seg.e));
        if duration_of(&piece) >= MIN_SECONDS {
            out.push(piece);
        }
    }
    if seg.e > span_end {
        let piece = clip(seg, span_end.max(seg.s), seg.e);
        if duration_of(&piece) >= MIN_SECONDS {
            out.push(piece);
        }
    }
    out
}

fn distinct_rows(segs: &[Seg]) -> Vec<usize> {
    let mut rows: Vec<usize> = Vec::new();
    for seg in segs {
        if !is_footage(seg) || seg.cam < 0 {
            continue;
        }
        let row = seg.cam as usize;
        if !rows.contains(&row) {
            rows.push(row);
        }
    }
    rows
}

fn footage_kept_between(segs: &[Seg], from: f64, to: f64) -> bool {
    segs.iter()
        .any(|seg| is_footage(seg) && (seg.e.min(to) - seg.s.max(from)).max(0.0) >= MIN_SECONDS)
}

fn footage_under_line(segs: &[Seg], line: f64) -> bool {
    segs.iter()
        .any(|seg| is_footage(seg) && line >= seg.s && line < seg.e)
}

fn cam_name(cam: i32) -> String {
    format!("cam {cam}")
}

fn dedup_ends(from: f64, to: f64) -> Vec<f64> {
    if (to - from).abs() < f64::EPSILON {
        vec![from]
    } else {
        vec![from, to]
    }
}
