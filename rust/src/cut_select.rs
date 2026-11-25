//! F2.6 (Select) — `spec/05-cut.md` F2.6.

use crate::cut::Cut;

pub const SURFACE_TIP: &str =
    "drag across the tracks to select \u{2014} the band selects what it was drawn on";

/// F2.6 S2: a bare ✕ says nothing about what pressing it costs.
pub const CLEAR_LABEL: &str = "\u{2715} Clear selection";

pub const CLEAR_TIP: &str =
    "clear the selection \u{2014} nothing is removed, the cut keeps every clip";

/// F2.6 S3: the clock's unclicked face (§D's `--:--.-`), so an empty band never reads as zero-length.
pub const READOUT_NONE: &str = "Selection: --:--.- \u{2013} --:--.-";

pub const READOUT_PREFIX: &str = "Selection:";

/// F2.6 S1: the ground a left-drag started on; only the effects lane refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    PictureRow(usize),
    WaveStrip,
    BelowRows,
    Ruler,
    SelectionBand,
    FxLane,
}

/// F2.6 S1 (§0 rule 5): what the seconds are of: footage for Add/Split/Remove, sound for Copy and Insert.
#[derive(Debug, Clone, PartialEq)]
pub enum Scope {
    Footage { row: usize },
    Sound { recording: String },
}

pub const ANY_ROW: usize = usize::MAX;

/// F2.6 S1: a drawn band, session seconds with `start < end`, plus what it is of.
#[derive(Debug, Clone, PartialEq)]
pub struct Selection {
    pub start: f64,
    pub end: f64,
    pub scope: Scope,
}

impl Selection {
    pub fn length(&self) -> f64 {
        self.end - self.start
    }
}

pub fn draw(surface: Surface, recording: Option<&str>, from: f64, to: f64) -> Option<Selection> {
    let scope = match surface {
        Surface::PictureRow(row) => Scope::Footage { row },
        Surface::Ruler | Surface::SelectionBand => Scope::Footage { row: ANY_ROW },
        Surface::WaveStrip | Surface::BelowRows => Scope::Sound {
            recording: recording?.to_string(),
        },
        Surface::FxLane => return None,
    };
    let (start, end) = if from <= to { (from, to) } else { (to, from) };
    Some(Selection { start, end, scope })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FxLanePress {
    PutsHeldEffectDown,
    Nothing,
}

/// F2.6 S1: the effects lane never selects; a press there puts a held effect down.
pub fn fx_lane_press(held_effect: bool) -> FxLanePress {
    if held_effect {
        FxLanePress::PutsHeldEffectDown
    } else {
        FxLanePress::Nothing
    }
}

pub const DRAG_SLOP_PX: f64 = 4.0;

/// F2.6 S1: below the slop a press is a click, which clears the selection and moves the line (F2.4 S1).
pub fn is_drag(moved_px: f64) -> bool {
    moved_px > DRAG_SLOP_PX
}

pub const MIN_SECONDS: f64 = 0.04;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceBands {
    /// y ranges in px, as are `selection` and `fx`.
    pub ruler: (f64, f64),
    pub selection: (f64, f64),
    pub fx: (f64, f64),
    pub first_picture: f64,
    pub row_height: f64,
    pub wave_height: f64,
}

/// F2.6 S1: placeholder bands filling a 48 px area: ruler 8, one picture row 20 + wave 12, effects lane 8.
pub const PLACEHOLDER_BANDS: SurfaceBands = SurfaceBands {
    ruler: (0.0, 8.0),
    selection: (8.0, 8.0),
    fx: (40.0, 48.0),
    first_picture: 8.0,
    row_height: 20.0,
    wave_height: 12.0,
};

pub fn surface_at(y: f64, bands: &SurfaceBands, row_count: usize) -> Surface {
    if y >= bands.ruler.0 && y < bands.ruler.1 {
        return Surface::Ruler;
    }
    if y >= bands.fx.0 && y < bands.fx.1 {
        return Surface::FxLane;
    }
    if y >= bands.selection.0 && y < bands.selection.1 {
        return Surface::SelectionBand;
    }
    let rows_bottom =
        bands.first_picture + row_count.max(1) as f64 * (bands.row_height + bands.wave_height);
    if y >= rows_bottom.max(bands.fx.1) {
        return Surface::SelectionBand;
    }
    if y >= bands.first_picture {
        // Each row occupies picture then wave; the halves are decided by where y sits inside the pair.
        let pitch = bands.row_height + bands.wave_height;
        if pitch > 0.0 {
            let index = ((y - bands.first_picture) / pitch).floor();
            if index.is_finite() && index >= 0.0 {
                let idx = index as usize;
                if idx < row_count {
                    let within = y - bands.first_picture - index * pitch;
                    return if within < bands.row_height {
                        Surface::PictureRow(idx)
                    } else {
                        Surface::WaveStrip
                    };
                }
                return Surface::BelowRows;
            }
        }
        // Zero-height rows: nothing to land on but the band.
        return Surface::SelectionBand;
    }
    Surface::SelectionBand
}

pub fn keep_started_surface(started: Option<Surface>, now: Surface) -> Surface {
    started.unwrap_or(now)
}

/// F2.6 S2: the marks and the readout go with the band; a click on a track asks the same (F2.4).
pub fn clear(_: Option<Selection>) -> Option<Selection> {
    None
}

/// F2.6 S2: how far from an end a press still grabs it, in px as a reach for the hand (like [`SNAP_PX`]).
pub const GRIP_PX: f64 = 6.0;

/// §6's 10 px reach: the same grab when the press is on a picture row (`spec/inventory/cut.md` §I).
pub const PIC_GRIP_PX: f64 = 10.0;

pub fn grip_px(surface: Surface) -> f64 {
    match surface {
        Surface::PictureRow(_) => PIC_GRIP_PX,
        Surface::WaveStrip
        | Surface::BelowRows
        | Surface::Ruler
        | Surface::SelectionBand
        | Surface::FxLane => GRIP_PX,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Start,
    End,
    Middle,
    Outside,
}

pub fn part_at_reach(px: f64, from_px: f64, to_px: f64, grip_px: f64) -> Part {
    if (px - from_px).abs() <= grip_px && px <= to_px {
        return Part::Start;
    }
    if (px - to_px).abs() <= grip_px && px >= from_px {
        return Part::End;
    }
    if px > from_px && px < to_px {
        Part::Middle
    } else {
        Part::Outside
    }
}

/// F2.6 S2: ends snap within this to landmarks; pixels, so the pull is the same at every zoom.
pub const SNAP_PX: f64 = 8.0;

/// F2.6 S2 / 06 F3.8 S2: every cut border, every effect's ends, and the red line last.
pub fn snap_marks(cut: &Cut, playhead: f64) -> Vec<f64> {
    let mut marks: Vec<f64> = Vec::new();
    for seg in &cut.segs {
        marks.push(seg.s);
        marks.push(seg.e);
    }
    for effect in &cut.fx {
        let (from, to) = effect.spans();
        marks.push(from);
        marks.push(to);
    }
    marks.push(playhead);
    marks.sort_by(f64::total_cmp);
    // `dedup_by` hands its closure a mutable pair, so the distance is taken between copies.
    marks.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    marks
}

/// F2.6 S2: [`snap_marks`] plus where every recording starts and ends on the session clock.
pub fn selection_snap_marks(
    cut: &Cut,
    recordings: &[crate::timeline::Recording],
    playhead: f64,
) -> Vec<f64> {
    let mut marks = snap_marks(cut, playhead);
    for recording in recordings {
        marks.push(recording.start);
        marks.push(recording.end);
    }
    marks.sort_by(f64::total_cmp);
    marks.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    marks
}

/// F2.6 S2: onto the nearest mark within [`SNAP_PX`] at `pps`, else as left; `pps` is floored, as zero has no pixel.
pub fn snap(t: f64, marks: &[f64], pps: f64) -> f64 {
    let reach = SNAP_PX / pps.max(0.001);
    nearest_within(t, marks, reach).unwrap_or(t)
}

fn nearest_within(t: f64, marks: &[f64], reach: f64) -> Option<f64> {
    let mut best: Option<(f64, f64)> = None;
    for mark in marks {
        let distance = (t - mark).abs();
        if distance <= reach && best.is_none_or(|(_, near)| distance < near) {
            best = Some((*mark, distance));
        }
    }
    best.map(|(mark, _)| mark)
}

pub fn snap_span(from: f64, length: f64, marks: &[f64], pps: f64) -> f64 {
    let reach = SNAP_PX / pps.max(0.001);
    match (
        nearest_within(from, marks, reach),
        nearest_within(from + length, marks, reach),
    ) {
        (None, None) => from,
        (Some(start), None) => start,
        (None, Some(end)) => end - length,
        (Some(start), Some(end)) => {
            if (from - start).abs() <= (from + length - end).abs() {
                start
            } else {
                end - length
            }
        }
    }
}

pub fn resize(sel: &Selection, end: bool, to: f64, marks: &[f64], pps: f64) -> Selection {
    let moved = snap(to, marks, pps);
    // Clamped from the stationary end, so an end dragged past the other stops instead of inverting the band.
    let (start, stop) = if end {
        (sel.start, moved.max(sel.start + MIN_SECONDS))
    } else {
        (moved.min(sel.end - MIN_SECONDS), sel.end)
    };
    Selection {
        start,
        end: stop,
        scope: sel.scope.clone(),
    }
}

/// F2.6 S2: slide the band, snapped by [`snap_span`], length untouched, never off the session's front.
pub fn move_band(sel: &Selection, to: f64, marks: &[f64], pps: f64) -> Selection {
    let length = sel.length();
    let start = snap_span(to, length, marks, pps).max(0.0);
    Selection {
        start,
        end: start + length,
        scope: sel.scope.clone(),
    }
}

pub fn marks(sel: Option<&Selection>) -> Option<(f64, f64)> {
    sel.map(|band| (band.start, band.end))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertAim {
    Footage,
    Sound,
}

/// F2.6 S4: which verbs are live and what ⧉ Insert aims at; every grey one has a sentence why.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Verbs {
    pub add: bool,
    pub split: bool,
    pub remove: bool,
    pub copy: bool,
    pub insert: InsertAim,
}

/// F2.6 S4 (`P.policy.minSceneSeconds`): the shortest ＋ Add keeps and ⧉ Copy takes; Remove has no such floor.
pub const MIN_SCENE_SECONDS: f64 = 1.0;

pub fn verbs(sel: Option<&Selection>, has_footage: bool) -> Verbs {
    let Some(band) = sel else {
        return Verbs {
            add: false,
            split: has_footage,
            remove: false,
            copy: false,
            insert: InsertAim::Footage,
        };
    };
    let long = band.length() >= MIN_SCENE_SECONDS;
    match band.scope {
        Scope::Sound { .. } => Verbs {
            add: false,
            split: false,
            remove: false,
            copy: long,
            insert: InsertAim::Sound,
        },
        Scope::Footage { .. } => Verbs {
            add: long,
            split: true,
            remove: true,
            copy: long,
            insert: InsertAim::Footage,
        },
    }
}
