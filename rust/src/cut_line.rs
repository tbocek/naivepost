//! F2.4 Place and step the line — `spec/05-cut.md` §1 S1, S1b, S2, S3, S4. ▶/⏸ belongs to [`crate::preview`] (F2.1).
//! The hand closes only on a scene's own picture (inventory §A, §11.7/§11.16 over §1 S1): see [`click_takes_scene`].

use std::path::{Path, PathBuf};

/// F2.4 S1b: the edge-grab reach (`spec/inventory/cut.md` §A); a clip edge beats a card only on the boundary.
pub const EDGE_REACH_PX: f64 = 12.0;

pub const PICTURE_ROW: usize = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    Edge,
    Clip,
    Effect,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClickOutcome {
    pub line_at: f64,
    /// A gutter press leaves the line alone.
    pub line_moved: bool,
    pub takes_scene: bool,
    /// Every track press clears the selection; a gutter press does not.
    pub clears_selection: bool,
    pub watches: Option<usize>,
}

/// F2.4 S1: `on_picture` is the picture band only, `playing` any ▶, `sources` false before the first source loads.
pub fn watches_row(on_picture: bool, playing: bool, sources: bool, gutter: bool) -> bool {
    on_picture && !playing && sources && !gutter
}

pub fn watches_index(
    on_picture: bool,
    playing: bool,
    sources: bool,
    gutter: bool,
    row: usize,
) -> Option<usize> {
    watches_row(on_picture, playing, sources, gutter).then_some(row)
}

/// F2.4 S1: inside a kept scene the press watches what the cut shows there, whichever row it hit; outside, the row hit.
pub fn watch_after_press(watches: Option<usize>, line_in_kept_scene: bool) -> Option<usize> {
    if line_in_kept_scene {
        None
    } else {
        watches
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub at: f64,
    pub row: usize,
    /// A wave strip, a lane, the ruler or the effects lane answers no.
    pub on_picture: bool,
    /// A kept scene's own picture covers `at`: what decides whether the hand closes.
    pub on_scene_picture: bool,
    /// The transport's own flag or a live media leg.
    pub playing: bool,
    pub sources: bool,
    pub gutter: bool,
}

pub fn click_outcome_in_row(
    at: f64,
    on_picture: bool,
    on_scene_picture: bool,
    playing: bool,
    sources: bool,
    gutter: bool,
    row: usize,
) -> ClickOutcome {
    if gutter {
        return ClickOutcome {
            line_at: at,
            line_moved: false,
            takes_scene: false,
            clears_selection: false,
            watches: None,
        };
    }
    ClickOutcome {
        line_at: at,
        line_moved: true,
        takes_scene: click_takes_scene(on_picture, on_scene_picture),
        clears_selection: true,
        watches: watches_index(on_picture, playing, sources, false, row),
    }
}

pub fn click_takes_scene(on_picture: bool, on_scene_picture: bool) -> bool {
    on_picture && on_scene_picture
}

/// F2.4 S1b: the reach takes a clip whose green sits on another row, so a press on the green or gutter is not tried.
pub fn press_tries_reach(on_picture: bool, gutter: bool, on_scene_picture: bool) -> bool {
    on_picture && !gutter && !on_scene_picture
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PressPick {
    Edge,
    Border,
    Clip,
}

/// F2.4 S1b: within [`EDGE_REACH_PX`] of the nearer clip edge the edge, else inside the box the clip, else the line.
pub fn first_press_pick(edge_px: f64, inside: bool) -> PressPick {
    if edge_px <= EDGE_REACH_PX {
        PressPick::Edge
    } else if inside {
        PressPick::Border
    } else {
        PressPick::Clip
    }
}

pub fn step_frames(shift: bool) -> i64 {
    if shift {
        5
    } else {
        1
    }
}

/// F2.4 S2: the step rate when the file cannot be asked; [`crate::cut_fps::session_fps`] asks it.
pub const FALLBACK_FPS: f64 = 25.0;

/// F2.4 S2: no clamping here: running into an end is F2.1 S5's rule.
pub fn step_line(line: f64, frames: i64, fps: f64) -> f64 {
    line + frames as f64 / fps
}

/// F2.4 S3: ← and → step the line only while it holds something; otherwise they belong to the focused box.
pub fn arrow_moves_line(held: Option<Held>) -> bool {
    held.is_some()
}

pub fn space_toggles_preview(text_focus: bool) -> bool {
    !text_focus
}

/// F2.4 S4: the contents of `cut/line.json`, kept apart from the cut and the project file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinePos {
    pub t: f64,
}

pub fn line_json(pos: LinePos) -> String {
    format!("{{\"t\":{}}}\n", pos.t)
}

/// F2.4 S4: unreadable or without a usable `t` is no line; an integer `t` counts.
pub fn parse_line_json(text: &str) -> Option<LinePos> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let raw = value.get("t")?;
    let t = raw.as_f64().or_else(|| raw.as_i64().map(|n| n as f64))?;
    if !t.is_finite() || t < 0.0 {
        return None;
    }
    Some(LinePos { t })
}

pub fn restores_line(t: f64, recording_start: f64, recording_end: f64) -> bool {
    t >= recording_start && t < recording_end
}

pub const LINE_WRITE_MS: u64 = 1000;

/// F2.4 S4: at most one write a second while the line moves; a closing window always writes.
pub fn may_write_line(last_write_ms: Option<u64>, now_ms: u64, closing: bool) -> bool {
    closing || last_write_ms.is_none_or(|then| now_ms.saturating_sub(then) >= LINE_WRITE_MS)
}

pub fn line_file(root: &Path) -> PathBuf {
    root.join("cut/line.json")
}

pub fn write_line(root: &Path, pos: LinePos) -> std::io::Result<()> {
    let file = line_file(root);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&file, line_json(pos))
}

pub fn read_line(root: &Path) -> Option<LinePos> {
    let text = std::fs::read_to_string(line_file(root)).ok()?;
    parse_line_json(&text)
}

#[derive(Debug, Default, Clone)]
pub struct LineWriter {
    last_write_ms: Option<u64>,
}

impl LineWriter {
    pub fn note_move(&mut self, pos: LinePos, root: &Path, now_ms: u64) -> bool {
        if !may_write_line(self.last_write_ms, now_ms, false) {
            return false;
        }
        // A failed write still counts as tried: retrying every tick after ENOSPC is the loop the limit prevents.
        self.last_write_ms = Some(now_ms);
        write_line(root, pos).is_ok()
    }

    pub fn flush(&mut self, pos: LinePos, root: &Path, now_ms: u64) -> bool {
        if !may_write_line(self.last_write_ms, now_ms, true) {
            return false;
        }
        self.last_write_ms = Some(now_ms);
        write_line(root, pos).is_ok()
    }

    pub fn last_write_ms(&self) -> Option<u64> {
        self.last_write_ms
    }

    /// A throttled write that happened elsewhere, recorded as `note_move` records it.
    pub fn note_throttled(&mut self, now_ms: u64) {
        self.last_write_ms = Some(now_ms);
    }
}

/// S4: the line to restore, kept only if a recording covers it; `recordings` as [`crate::timeline::filmed_runs`].
pub fn restore(root: &Path, recordings: &[(f64, f64)]) -> Option<LinePos> {
    let pos = read_line(root)?;
    recordings
        .iter()
        .any(|(start, end)| restores_line(pos.t, *start, *end))
        .then_some(pos)
}
