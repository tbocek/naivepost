//! §06-effects#2 — where the effects lane's rows sit in the band.

use crate::fx_lane;

pub fn lane_top_px(ruler_h: f64, selection_h: f64) -> f64 {
    ruler_h + selection_h
}

/// Row 0 is the top row, so "the topmost row where it fits" is the smallest y (§2).
pub fn lane_row_top_px(lane_top: f64, row: usize) -> f64 {
    lane_top + row as f64 * fx_lane::lane_height_px(1)
}

/// After every row the lane needed; an empty lane is still one row deep (`fx_lane::row_count`).
pub fn pictures_top_px(lane_top: f64, lane_rows: f64) -> f64 {
    lane_top + lane_rows * fx_lane::lane_height_px(1)
}
