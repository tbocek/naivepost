//! §07-narrate#1-screen (Preview): paused, the wheel steps a frame.

/// Same as [`crate::cut_line::FALLBACK_FPS`], so both pages share a grid.
pub const DEFAULT_FPS: f64 = 25.0;

pub fn frame_seconds(fps: f64) -> f64 {
    if fps <= 0.0 {
        return 1.0 / DEFAULT_FPS;
    }
    1.0 / fps
}

/// Clamped inside the cut; `None` when there is no cut.
pub fn step(at: f64, length: f64, frame: f64, forward: bool) -> Option<f64> {
    if length <= 0.0 {
        return None;
    }
    let moved = if forward {
        at + frame
    } else {
        (at - frame).max(0.0)
    };
    Some(moved.min(length))
}
