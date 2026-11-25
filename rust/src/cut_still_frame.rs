//! F2.12 S5 — a still that fills the frame: the ▨ Image effect with the whole picture as its box, black behind it,
//! its camera's sound playing on and no scene cut; [`stills_to_frames`] converts the older over-scene shape on load.

use crate::cut::{Cut, Fx, Seg};
use crate::cut_insert::{base_name, kind, Kind};
use crate::tools;

/// The ▨ Image record of a still filling the frame from `t` for `length`: hard cuts at both ends, as a camera cut.
pub fn full_frame_effect(path: &str, t: f64, length: f64) -> Result<Fx, String> {
    crate::fx_svg::apply(&crate::fx_svg::Form {
        t,
        dur: length,
        trans: 0.0,
        tout: 0.0,
        curve: crate::fx_zoom::CURVE_CHOICES[0].to_string(),
        file: path.to_string(),
        on: crate::fx_svg::FULL_FRAME,
        fill: true,
    })
}

pub fn full_frame_status(path: &str, from: f64, to: f64) -> String {
    format!(
        "{} \u{2014} fills the frame {}\u{2013}{}, black around it, the camera's sound plays on \u{2014} \
         \u{21b6} Undo takes it back",
        base_name(path),
        tools::mm_ss(from),
        tools::mm_ss(to)
    )
}

/// A still laid OVER the footage as a scene, the shape an opaque still had before.
pub fn is_still_over(seg: &Seg) -> bool {
    !seg.ins.is_empty()
        && seg.s < seg.e
        && seg.copy_seconds().is_none()
        && kind(&seg.ins) == Kind::Still
}

/// How near (s) two scene ends must be to count as touching.
const TOUCH_SECONDS: f64 = 1e-6;

/// Read an older cut: each still laid OVER the footage becomes a full-frame ▨ Image effect (pieces of one still as
/// one), and its camera's footage comes back in its place, joined to touching footage. `path_of` names the file.
pub fn stills_to_frames(cut: &mut Cut, path_of: &dyn Fn(&Seg) -> String) -> Vec<Seg> {
    if !cut.segs.iter().any(is_still_over) {
        return Vec::new();
    }
    let mut order: Vec<usize> = (0..cut.segs.len()).collect();
    order.sort_by(|a, b| cut.segs[*a].s.total_cmp(&cut.segs[*b].s).then(a.cmp(b)));
    // Runs of pieces of one file, nothing else between them.
    let mut runs: Vec<(String, f64, f64)> = Vec::new();
    let mut open = false;
    for &index in &order {
        let seg = &cut.segs[index];
        if !is_still_over(seg) {
            open = false;
            continue;
        }
        match runs.last_mut() {
            Some(run) if open && run.0 == path_of(seg) => run.2 = run.2.max(seg.e),
            _ => runs.push((path_of(seg), seg.s, seg.e)),
        }
        open = true;
    }
    for (path, from, to) in &runs {
        let length = (to - from).max(crate::fx_text::MIN_SECONDS);
        if let Ok(fx) = full_frame_effect(path, *from, length) {
            cut.fx.push(fx);
        }
    }
    // Each piece is its camera's footage again, joined to touching footage of that camera.
    let mut converted = Vec::new();
    let mut out: Vec<Seg> = Vec::with_capacity(cut.segs.len());
    let mut last_restored = false;
    for seg in std::mem::take(&mut cut.segs) {
        let restored = is_still_over(&seg);
        let scene = if restored {
            converted.push(seg.clone());
            Seg {
                s: seg.s,
                e: seg.e,
                cam: seg.cam,
                mute: seg.mute,
                ..Default::default()
            }
        } else {
            seg
        };
        if let Some(last) = out.last_mut() {
            if (restored || last_restored) && joins(last, &scene) {
                last.e = last.e.max(scene.e);
                last_restored = true;
                continue;
            }
        }
        out.push(scene);
        last_restored = restored;
    }
    cut.segs = out;
    converted
}

/// Footage of one camera heard the same way, end to start; the later Split flag is a boundary nobody drew, so unasked.
fn joins(earlier: &Seg, later: &Seg) -> bool {
    earlier.ins.is_empty()
        && later.ins.is_empty()
        && (earlier.e - later.s).abs() <= TOUCH_SECONDS
        && earlier.cam == later.cam
        && earlier.mute == later.mute
        && earlier.lane == later.lane
        && earlier.rate == later.rate
}

pub fn converted_note(converted: &[Seg]) -> Option<String> {
    let first = converted.first()?;
    let mut names: Vec<String> = Vec::new();
    for seg in converted {
        let name = base_name(&seg.ins);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    Some(format!(
        "{} laid over the footage as a scene {} now a full-frame \u{25a8} Image effect ({}, from {}) \u{2014} the \
         footage under it is the camera's again, and the image spans scenes on the effects lane",
        if converted.len() == 1 {
            "a still".to_string()
        } else {
            format!("{} still pieces", converted.len())
        },
        if converted.len() == 1 { "is" } else { "are" },
        names.join(", "),
        tools::mm_ss(first.s)
    ))
}
