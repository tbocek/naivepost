//! The placeholder strip's scale: seconds to pixels and back.

/// Pixels per second at the fixed open-at zoom (`SELECT_SURFACE_PPS`); every strip surface is sized against it.
pub fn pps() -> f64 {
    crate::ui::window::SELECT_SURFACE_PPS
}

pub fn seconds_at(x_px: f64) -> f64 {
    (x_px / pps()).max(0.0)
}
