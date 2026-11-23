//! Cut and effects, `spec/12-decisions.md` §"Cut and effects" (rows 11–21): the walk-back's edge contest and the
//! numbers the rows name. Where each row lives is checked in `tests/suite/cut_effect_decisions.rs`.

pub use crate::tools::cutpass::SNAP_TOLERANCE_SECONDS;

pub use crate::cut_effects_pass::ZOOM_HEIGHT;
pub use crate::cut_speed::{DEFAULT_RATE, STOP_SECONDS};

/// The "no target" value of P.policy.targetLengthSeconds, re-exported from
/// [`crate::tools::cutpass::NO_TARGET`] so row 21's routing resolves without a second zero.
pub use crate::tools::cutpass::NO_TARGET;

// --- row 11: the weighted edge contest -----------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Candidate {
    SilenceMidpoint,
    WordEdge,
    LineEdge,
    VisualCut,
}

impl Candidate {
    /// The weight §05 F2.14 S3 gives this kind of point, before distance and direction are applied.
    pub fn weight(self) -> f64 {
        match self {
            Self::SilenceMidpoint => WEIGHT_SILENCE,
            Self::WordEdge => WEIGHT_WORD_EDGE,
            Self::LineEdge => WEIGHT_LINE_EDGE,
            Self::VisualCut => WEIGHT_VISUAL_CUT,
        }
    }
}

/// Silence midpoints score lowest: quiet is everywhere, so it is the weakest reason to cut there.
pub const WEIGHT_SILENCE: f64 = 0.8;
/// A word edge is nearly as good as a line edge — the splice lands where a syllable ends either way.
pub const WEIGHT_WORD_EDGE: f64 = 0.9;
/// A line edge keeps the sentence whole, which is why it beats a bare word edge.
pub const WEIGHT_LINE_EDGE: f64 = 0.95;
/// A visual cut with nobody talking is the best of the four: picture and sound both agree.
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

// --- row 13: dead air ----------------------------------------------------------------------------------------------------

/// Whether a silence inside a kept clip is long enough to be cut out.
pub fn dead_air_is_cut(silence_seconds: f64, max: f64) -> bool {
    silence_seconds > max
}

/// What survives of a silenced stretch once the dead air is taken out: [`dead_air_is_cut`] decides
/// whether anything goes, and `keep` is the beat left behind so the cut is not a hard stop.
pub fn dead_air_kept(silence_seconds: f64, max: f64, keep: f64) -> f64 {
    if dead_air_is_cut(silence_seconds, max) {
        keep.max(0.0)
    } else {
        silence_seconds
    }
}

// --- row 20: telling the model what was taken away ------------------------------------------------------------------------

// --- the audit table -----------------------------------------------------------------------------------------------------
