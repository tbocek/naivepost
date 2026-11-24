//! The placeholder strip's scale: seconds to pixels and back.

/// The strip's own pixels-per-second: the placeholder `select-surface` draws at the fixed open-at zoom
/// (`crate::ui::window::SELECT_SURFACE_PPS`, 4 px/s) with no gutter and no scroll of its own, and every surface
/// on it (ruler / picture row / wave strip / lane / effects lane) plus each widget's box width is sized against
/// that constant.
pub fn pps() -> f64 {
    crate::ui::window::SELECT_SURFACE_PPS
}

/// The second the tape at widget-x `x_px` stands for.
pub fn seconds_at(x_px: f64) -> f64 {
    (x_px / pps()).max(0.0)
}
