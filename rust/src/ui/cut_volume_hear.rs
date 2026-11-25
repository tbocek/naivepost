//! F3.6 S5 (`applied in the preview even while paused`): hands a parked second's gain to the sound.

use crate::cut_hear;
use crate::ui;

/// While paused (from `ui::set_line_position`); while playing the tick carries the gain.
pub fn apply_paused_gain(at: f64) -> f64 {
    let total = cut_hear::mix_gain(ui::preview_volume(), ui::paused_preview_gain(at));
    ui::cut_cut_play::hand_gain(total, at);
    total
}
