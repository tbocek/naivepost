//! `spec/12-decisions.md` §"Cut and effects" (rows 11–21): the walk-back's edge contest and the rows' numbers.

pub use crate::tools::cutpass::SNAP_TOLERANCE_SECONDS;

pub use crate::cut_effects_pass::ZOOM_HEIGHT;
pub use crate::cut_speed::{DEFAULT_RATE, STOP_SECONDS};

/// The "no target" value of P.policy.targetLengthSeconds (row 21).
pub use crate::tools::cutpass::NO_TARGET;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Candidate {
    SilenceMidpoint,
    WordEdge,
    VisualCut,
}

impl Candidate {
    /// §05 F2.14 S3's weight for this kind of point, before distance and direction.
    pub fn weight(self) -> f64 {
        match self {
            Self::SilenceMidpoint => WEIGHT_SILENCE,
            Self::WordEdge => WEIGHT_WORD_EDGE,
            Self::VisualCut => WEIGHT_VISUAL_CUT,
        }
    }
}

/// Quiet is everywhere, so it is the weakest reason to cut there.
pub const WEIGHT_SILENCE: f64 = 0.8;
pub const WEIGHT_WORD_EDGE: f64 = 0.9;
/// A picture change inside a silence: picture and sound agree.
pub const WEIGHT_VISUAL_CUT: f64 = 1.0;

pub const OUTWARD_BONUS: f64 = 0.05;

pub const DISTANCE_PENALTY_PER_SECOND: f64 = 0.18;

pub fn edge_score(
    kind: Candidate,
    point: f64,
    stamp: f64,
    tolerance: f64,
    moves_outward: bool,
) -> Option<f64> {
    let distance = (point - stamp).abs();
    if distance >= tolerance {
        return None;
    }
    let bonus = if moves_outward { OUTWARD_BONUS } else { 0.0 };
    Some(kind.weight() - distance * DISTANCE_PENALTY_PER_SECOND + bonus)
}

pub fn dead_air_is_cut(silence_seconds: f64, max: f64) -> bool {
    silence_seconds > max
}

/// What a silence keeps once its dead air is cut: a `keep` beat, so the cut is not a hard stop.
pub fn dead_air_kept(silence_seconds: f64, max: f64, keep: f64) -> f64 {
    if dead_air_is_cut(silence_seconds, max) {
        keep.max(0.0)
    } else {
        silence_seconds
    }
}
