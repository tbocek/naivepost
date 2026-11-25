//! §06-effects §8 (details confirmed against the code): the rules nothing else holds; the rest live with their
//! owners (`fx_svg`, `cut_suggest`, `cut_cards`, `cut_insert`, `fx_lane`).

use crate::fx_lane;

/// §8: written into the line, so a caller hands over the body once and cannot forget or double it.
pub const PREFIX: &str = ">>> ";

pub fn log(body: &str) -> String {
    format!("{PREFIX}{body}")
}

/// §8: names the moment, not the file (a stop has none); it undoes nothing, the render may manage it.
pub fn still_failure(t: f64, reason: &str) -> String {
    log(&format!(
        "the stop frame at {} cannot be shown in the preview: {reason}",
        crate::tools::mm_ss(t)
    ))
}

/// §8: a drawing or still the preview cannot raster is said once and stays placed.
pub fn preview_failure_stops_the_effect() -> bool {
    false
}

/// §8: [`crate::fx_lane::draws_debt_tail`]'s conditions, plus no card, held frame or clip on no recording (no debt).
pub fn read_head_open(
    snd: &str,
    debt: f64,
    scene_runs_on: bool,
    filmed: bool,
    insert: bool,
) -> bool {
    fx_lane::draws_debt_tail(snd, debt, scene_runs_on) && filmed && !insert
}

/// §8: [`crate::fx_lane::rejoin_dip`] is the whole crossfade, half each side; a caller must not fade both by it.
pub fn dip_each_side() -> f64 {
    fx_lane::SOUND_DIP_SECONDS / 2.0
}
