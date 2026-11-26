//! F2.10 (Cameras and hearing) — `spec/05-cut.md` F2.10.

use crate::cut::{Cut, Seg};
use crate::cut_hear;
use crate::timeline::Recording;

/// The row the preview's picture comes from when none is watched: the scene under the line decides, the held one
/// only while an effect form is open or when the line is in no kept scene.
pub fn picture_row(cut_: &Cut, line: f64, held: Option<&Seg>, form_open: bool) -> i32 {
    let under_line = held_or_line_scene(cut_, Some(line), None);
    let badge = held_or_line_scene(cut_, Some(line), held);
    let scene = if form_open {
        badge.or(under_line)
    } else {
        under_line.or(badge)
    };
    scene.map_or(0, |index| scene_row(&cut_.segs[index]))
}

/// F2.10 (`the scene under the line, or the held one`): which kept scene a lens or speaker badge means.
pub fn held_or_line_scene(cut_: &Cut, line: Option<f64>, held: Option<&Seg>) -> Option<usize> {
    if let Some(held) = held {
        // By identity, not index: an Add or Remove between the pick and the press would edit the wrong scene.
        return cut_
            .segs
            .iter()
            .position(|seg| seg.ins.is_empty() && seg.s == held.s && seg.e == held.e);
    }
    let at = line?;
    cut_.segs
        .iter()
        .position(|seg| seg.ins.is_empty() && seg.s <= at && at < seg.e)
}

pub fn filming_rows(seg: &Seg, recordings: &[Recording], rows: &[usize]) -> Vec<i32> {
    let mut filming: Vec<i32> = recordings
        .iter()
        .zip(rows)
        .filter(|(rec, _)| rec.start < seg.e && seg.s < rec.end)
        .map(|(_, placed)| *placed as i32)
        .collect();
    filming.sort_unstable();
    filming.dedup();
    filming
}

/// The row a 🔍 press lands on: the first other filming row, wrapping; `None` when one camera filmed it all.
pub fn next_filming_row(current: i32, filming: &[i32]) -> Option<i32> {
    let rotating: Vec<i32> = filming
        .iter()
        .filter(|row| **row != current)
        .copied()
        .collect();
    rotating
        .iter()
        .find(|row| **row > current)
        .or_else(|| rotating.first())
        .copied()
}

/// F2.10 S1: whether this scene's lens badge is lit on that row, so a scene drawn on three rows lights one.
pub fn shown_from(cam: i32, row: i32) -> bool {
    cam == row
}

pub fn scene_row(scene: &Seg) -> i32 {
    scene.cam
}

pub fn show_scene_from(
    cut: &mut Cut,
    scene: usize,
    row: i32,
    recordings: &[Recording],
    rows: &[usize],
) -> Option<String> {
    let seg = cut.segs.get_mut(scene)?;
    if !seg.ins.is_empty() {
        return None;
    }
    seg.cam = row;
    Some(format!(
        "the scene at {} is shown from {} now",
        cut_hear::scene_clock(seg.s),
        row_name(row, recordings, rows)
    ))
}

/// The recording lying on the row, or `row N` from one: a row can be empty (an emptied bottom row, a lane's).
pub fn row_name(row: i32, recordings: &[Recording], rows: &[usize]) -> String {
    recordings
        .iter()
        .zip(rows)
        .find(|(_, placed)| **placed as i32 == row)
        .map(|(rec, _)| rec.base.clone())
        .unwrap_or_else(|| format!("row {}", row + 1))
}

/// The name plate over a row: its recording, the part shown and the shift correction (**2** in `spec/img/05-rows.png`).
pub fn name_plate(base: &str, shift: f64, off: f64) -> String {
    let mut plate = base.to_string();
    if off > 0.0 {
        plate.push_str(&format!(" from {}", cut_hear::scene_clock(off)));
    }
    if shift != 0.0 {
        plate.push_str(&format!(" {shift:+.2} s"));
    }
    plate
}

/// F2.10 S3: the watched row, and whether this click has been explained yet.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Watch {
    pub row: Option<i32>,
    pub said: bool,
}

impl Watch {
    /// F2.10 S3: ▶ clears the watch; `true` when something was handed back.
    pub fn play_hands_back(&mut self) -> bool {
        let was = self.row.take();
        self.said = false;
        was.is_some()
    }
}

/// F2.10 S3: watch the row, and the status sentence when the cut shows another camera at the line.
pub fn click_row(watch: &mut Watch, row: i32, segs: &[Seg], line: Option<f64>) -> Option<String> {
    watch.row = Some(row);
    watch.said = false;
    watch_status(watch, segs, line)
}

/// F2.10 S3: the sentence, once per click however often the line moves; a fresh [`click_row`] arms it again.
pub fn watch_status(watch: &mut Watch, segs: &[Seg], line: Option<f64>) -> Option<String> {
    let watched = watch.row?;
    if watch.said {
        return None;
    }
    // Half-open as in `cut_hear::scene_at`; an insert brings its own picture and answers to no row.
    let at = line?;
    let scene = segs
        .iter()
        .find(|seg| seg.ins.is_empty() && seg.s <= at && at < seg.e)?;
    if scene.cam == watched {
        return None;
    }
    watch.said = true;
    Some(format!(
        "watching camera {} \u{2014} the cut shows camera {} here; \u{25b6} plays the cut",
        watched + 1,
        scene.cam + 1
    ))
}
