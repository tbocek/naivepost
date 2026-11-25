//! §06-effects#2-the-lane-and-the-preview — the dashed debt tail on an effect's bar on the band.

use crate::cut::{Cut, Fx, Seg};
use crate::cut_hear;
use crate::effect_details;
use crate::fx_lane;
use crate::narrate_pass;
use crate::timeline;

pub fn tail_open(cut: &Cut, index: usize, t: f64, recordings: &[timeline::Recording]) -> bool {
    let Some(effect) = cut.fx.get(index) else {
        return false;
    };
    let Some(clip) = clip_under(&cut.segs, effect.t) else {
        return false;
    };
    // Clamped inside the record as `fx_lane::plate_debt_at` clamps, so a stale line cannot outgrow the effect.
    let on_screen = (t - effect.t).clamp(0.0, effect.dur);
    effect_details::read_head_open(
        &effect.snd,
        fx_lane::debt(effect.dur, on_screen),
        scene_runs_on(cut, effect, clip, t),
        filmed(clip, recordings),
        is_insert(clip, effect),
    )
}

fn clip_under(segs: &[Seg], at: f64) -> Option<&Seg> {
    segs.iter().find(|seg| seg.s <= at && at < seg.e)
}

fn scene_runs_on(cut: &Cut, effect: &Fx, clip: &Seg, t: f64) -> bool {
    let rate = cut_hear::rate_under(&cut.fx, t);
    let survived = narrate_pass::on_screen(clip) / rate.max(f64::EPSILON);
    // A record whose own seconds outlast the clip leaves the scene no room for a tail.
    t + fx_lane::debt(effect.dur, (t - effect.t).clamp(0.0, effect.dur)) < clip.s + survived
}

fn filmed(clip: &Seg, recordings: &[timeline::Recording]) -> bool {
    let runs = timeline::filmed_runs(recordings);
    if runs.is_empty() {
        // No session named (no tape yet): no tail about nothing.
        return false;
    }
    runs.iter()
        .any(|(start, end)| start < &clip.e && clip.s < *end)
}

fn is_insert(clip: &Seg, _effect: &Fx) -> bool {
    !clip.ins.is_empty()
}

/// The bars wearing the tail at the line (as `cut_paste_line::paste_line` reads it).
pub fn owed(scene: &crate::ui::cut_tracks::Scene) -> Vec<usize> {
    let cut = Cut {
        segs: scene.segs.clone(),
        fx: scene.fx.clone(),
        ..Default::default()
    };
    (0..cut.fx.len())
        .filter(|index| {
            tail_open(
                &cut,
                *index,
                crate::ui::cut_paste_line::paste_line(),
                &scene.recordings,
            )
        })
        .collect()
}

pub fn on_band() -> Vec<usize> {
    owed(&crate::ui::cut_view::band_scene_for())
}

/// The bar's right edge dashed in the held effect's violet, 2 px.
pub fn paint(cr: &cairo::Context, (x, y, w, h): (f64, f64, f64, f64)) {
    let violet = fx_lane::HELD_OUTLINE;
    let _ = cr.save();
    cr.set_source_rgba(violet[0], violet[1], violet[2], 1.0);
    cr.set_line_width(2.0);
    cr.set_dash(&[3.0, 2.0], 0.0);
    cr.move_to(x + w - 1.0, y);
    cr.line_to(x + w - 1.0, y + h);
    let _ = cr.stroke();
    let _ = cr.restore();
}
