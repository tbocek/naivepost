//! §05-cut.md §6's colours — every tint the Cut page paints, one named constant each (tunable, inventory §D/§10).

/// Cairo's components, 0.0..1.0.
pub type Rgb = (f64, f64, f64);

pub const GROUND: Rgb = (0.13, 0.13, 0.13);
pub const BAND_GROUND: Rgb = (0.16, 0.16, 0.17);
pub const RULER_INK: Rgb = (0.62, 0.62, 0.62);
pub const KEPT_TINT: Rgb = (0.2, 0.8, 0.3);
pub const KEPT_TINT_ALPHA: f64 = 0.3;
/// A kept bar's end grips: the pixels a press takes.
pub const KEPT_BORDER: Rgb = (0.5, 0.92, 0.58);
pub const KEPT_EDGE: Rgb = (0.15, 0.85, 0.25);
pub const SELECTION_BLUE: Rgb = (0.25, 0.5, 0.9);
pub const INSERT_VIOLET: Rgb = (0.55, 0.35, 0.75);
pub const FILM_GROUND: Rgb = (0.18, 0.18, 0.2);
/// A picture cell whose frame has not been decoded yet.
pub const SLATE: Rgb = (0.25, 0.26, 0.29);
pub const LANE_BORDER: Rgb = (0.35, 0.35, 0.4);

pub const EDGE_AMBER: Rgb = (0.9, 0.7, 0.2);
/// A take the join pass removed whole: "flagged for a look, not an error" (F1.10), so yellow, not red.
pub const JOIN_WASH: Rgb = (0.98, 0.85, 0.1);
pub const JOIN_FRAME: Rgb = (0.96, 0.8, 0.05);
pub const MARK_IN_GREEN: Rgb = (0.15, 0.7, 0.25);
pub const MARK_OUT_RED: Rgb = (0.85, 0.2, 0.2);
pub const WATCH_OUTLINE: Rgb = (1.0, 1.0, 1.0);
pub const PLAYHEAD_RGB: Rgb = (0.9, 0.15, 0.15);
/// §B's gutter, black as `spec/img/05-cut.png` draws it.
pub const GUTTER_GROUND: Rgb = (0.0, 0.0, 0.0);
pub const GUTTER_EDGE: Rgb = (0.29, 0.29, 0.33);
