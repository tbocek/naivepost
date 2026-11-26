//! §06-effects §9 (where recordings overlap): which scene an effect acts on, the lens-switch sentence, whether a
//! second can be held, what the preview owes the render about sound, and whose frame "source" means.

use crate::cut::{Cut, EffectKind, Fx, Seg};
use crate::cut_cam;
use crate::cut_effects_pass;
use crate::cut_hear;
use crate::fx_zoom;

/// §9: only a zoom has a camera; everything else is composed after it or heard, so acts on every scene, cards too.
pub fn acts_on_scene(fx: &Fx, scene: &Seg) -> bool {
    if fx.effect_kind() != Some(EffectKind::Zoom) {
        return true;
    }
    // A zoom acts on no insert, spliced or laid over: its picture is its file, not the camera's.
    let laid_over = !scene.ins.is_empty() && !scene.ins.starts_with("copy:");
    !scene.is_insert() && !laid_over && cut_cam::shown_from(fx.cam, cut_cam::scene_row(scene))
}

pub fn drawn_on_scene(fx: &[Fx], scene: &Seg) -> Vec<Fx> {
    fx.iter()
        .filter(|effect| acts_on_scene(effect, scene))
        .cloned()
        .collect()
}

/// The preview's half of [`acts_on_scene`]; a second no scene holds keeps every effect.
pub fn acts_at(cut: &Cut, fx: &Fx, t: f64) -> bool {
    cut_hear::scene_at(&cut.segs, t).is_none_or(|index| acts_on_scene(fx, &cut.segs[index]))
}

pub fn drawn_at(cut: &Cut, t: f64) -> Vec<Fx> {
    cut.fx
        .iter()
        .filter(|effect| acts_at(cut, effect, t))
        .cloned()
        .collect()
}

/// §9: [`fx_zoom::camera_at`] over [`drawn_at`], the walk the render samples for the clip holding `t`.
pub fn camera_shown(cut: &Cut, t: f64) -> fx_zoom::Camera {
    fx_zoom::camera_at(&drawn_at(cut, t), t)
}

/// §9: `Some((length, row))` ends the band at the row change; `None` when it never crosses one or too little survives.
pub fn trim_at_lens_switch(fx: &Fx, segs: &[Seg]) -> Option<(f64, i32)> {
    let start_row = segs
        .iter()
        .find(|scene| !scene.is_insert() && scene.s <= fx.t && fx.t < scene.e)
        .map(cut_cam::scene_row)?;
    let crossing = segs
        .iter()
        .filter(|scene| !scene.is_insert())
        .find_map(|scene| {
            let row = cut_cam::scene_row(scene);
            (scene.s >= fx.t && zoom_stops_at_the_cut(fx, start_row, row)).then_some((scene.s, row))
        })?;
    let trimmed = crossing.0 - fx.t;
    (trimmed >= crate::cut_clamp::MIN_SURVIVING_SECONDS).then_some((trimmed, crossing.1))
}

/// The row by number as §9 spells it, not [`cut_cam::row_name`].
pub fn lens_switch(t: f64, cam: i32) -> String {
    format!(
        "the zoom at {} was framed on camera {cam} \u{2014} it no longer applies here",
        cut_hear::scene_clock(t)
    )
}

pub fn zoom_stops_at_the_cut(fx: &Fx, from_row: i32, to_row: i32) -> bool {
    fx.effect_kind() == Some(EffectKind::Zoom) && from_row != to_row
}

/// §9: only whether the cut keeps `t` as footage matters; half-open (§7), so a scene's last second cannot be held.
pub fn place_stop(t: f64, segs: &[Seg]) -> Result<(), String> {
    let kept = segs
        .iter()
        .any(|seg| !seg.is_overwrite_insert() && seg.s <= t && t < seg.e);
    if kept {
        return Ok(());
    }
    Err(no_frame(t))
}

pub fn no_frame(t: f64) -> String {
    format!(
        "there is no frame at {} \u{2014} that second is not in the cut, so nothing can be held on it",
        cut_hear::scene_clock(t)
    )
}

pub fn says_render_only(snd: &str) -> Option<&'static str> {
    matches!(snd, "own" | "scene").then(|| "sound at 1\u{d7} in the render only")
}

pub fn preview_plays_pitch_as_render(snd: &str) -> bool {
    matches!(snd, "" | "pitch")
}

/// §9: with a form open the preview shows the lens camera, not the watched row.
pub fn preview_camera(form_open: bool, watched: Option<i32>, lens: i32) -> i32 {
    if form_open {
        return lens;
    }
    watched.unwrap_or(lens)
}

pub fn source_frame(first_footage: Option<(i32, i32)>, playing: Option<(i32, i32)>) -> (i32, i32) {
    first_footage.or(playing).unwrap_or(FALLBACK_SHAPE)
}

pub const FALLBACK_SHAPE: (i32, i32) = (
    crate::ui::window::PREVIEW_PANEL_W as i32,
    crate::ui::window::PREVIEW_PANEL_H as i32,
);

pub fn names_rows(rows: usize) -> bool {
    rows > 1
}

/// `None` with one camera ([`names_rows`]); models know nothing of rows unless told.
pub fn brief_lines(rows: &[String]) -> Option<String> {
    if !names_rows(rows.len()) {
        return None;
    }
    let mut line = String::from("SHOWN FROM: ");
    if rows.len() > 1 {
        line.push_str(&format!("camera {}", rows.join(", camera ")));
    } else {
        line.push_str("one camera");
    }
    Some(line)
}

pub const SUGGESTED_ROW: i32 = 0;

/// A row the reply named is kept; one the session does not have falls back to [`SUGGESTED_ROW`].
pub fn suggested_scene_cam(named: Option<i32>, rows: &[i32]) -> i32 {
    match named {
        Some(row) if rows.contains(&row) => row,
        _ => SUGGESTED_ROW,
    }
}

pub fn suggested_scene_cam_of(scene: &Seg, rows: &[i32]) -> i32 {
    suggested_scene_cam(
        if scene.is_insert() {
            None
        } else {
            Some(scene.cam)
        },
        rows,
    )
}

/// §9: centred at [`cut_effects_pass::ZOOM_HEIGHT`], aimed at no picture.
pub fn suggested_zoom_is_centred() -> (f64, f64, f64) {
    (0.5, 0.5, cut_effects_pass::ZOOM_HEIGHT)
}
