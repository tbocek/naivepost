//! F3.8 Hold, move, resize, edit, remove (`spec/06-effects.md`, `spec/inventory/effects.md` §A.9): an effect already
//! on the lane; most numbers are reached through their owners (`cut_select`, `fx_lane`, `effect_rules`).

use crate::cut::Fx;
use crate::cut_select;
use crate::effect_rules;
use crate::fx_lane;

/// `effects.gripMinPx`: a narrower bar only moves; the 6 px reach inside is [`cut_select::GRIP_PX`].
pub const GRIP_MIN_PX: f64 = 30.0;

/// `effects.killMinPx`: two px wider than the grips, so a ✕ never sits where the hand reaches for an edge.
pub const KILL_MIN_PX: f64 = 32.0;

/// `machine.holdReleaseSeconds`: one frame at 24 fps of slack, as the clock runs while something is in hand.
pub const HOLD_RELEASE_SECONDS: f64 = 1.0 / 24.0;

/// `effects.formDebounceMs`: a burst is one write yet stays live.
pub const DEBOUNCE_MS: f64 = 300.0;

pub const KEPT_AS_YOU_TYPE: &str =
    "Kept as you type \u{2014} \u{21b6} Undo takes the whole edit back.";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Press {
    ClickForm,
    /// `from_end`: `None` for the middle (slides), `Some(start)`/`Some(end)` for a grip (that end resizes).
    Hold {
        t: f64,
        from_end: Option<bool>,
    },
    Kill,
    Dropped,
}

/// F3.8 S1–S3: the ✕ first (a kill is deliberate), then whether there is a band, then click vs drag (4 px).
pub fn press_band(
    t: f64,
    width_px: f64,
    travel_px: f64,
    over_kill: bool,
    lane_hit: bool,
    grab: Option<bool>,
) -> Press {
    if over_kill && kill_open(width_px) {
        return Press::Kill;
    }
    if !lane_hit {
        return Press::Dropped;
    }
    if !cut_select::is_drag(travel_px) {
        return Press::ClickForm;
    }
    Press::Hold { t, from_end: grab }
}

/// `x` px from the bar's left: `Some(true)` left end, `Some(false)` right end, `None` the middle.
pub fn grab_at(x_px: f64, width_px: f64) -> Option<bool> {
    if !grips_open(width_px) {
        return None;
    }
    if x_px <= cut_select::GRIP_PX {
        Some(true)
    } else if x_px >= width_px - cut_select::GRIP_PX {
        Some(false)
    } else {
        None
    }
}

pub fn grips_open(width_px: f64) -> bool {
    width_px >= GRIP_MIN_PX
}

pub fn kill_open(width_px: f64) -> bool {
    width_px >= KILL_MIN_PX
}

/// Snapped against `marks` (the caller removes the band's own ends, or it snaps to itself), clamped to the session.
pub fn move_whole(fx: &Fx, to: f64, marks: &[f64], pps: f64, session_end: f64) -> (f64, f64) {
    let snapped = cut_select::snap_span(to, fx.dur, marks, pps);
    let latest = (session_end - fx.dur).max(0.0);
    let start = snapped.clamp(0.0, latest);
    (start, fx.dur)
}

pub fn resize_end(fx: &Fx, end: bool, to: f64) -> (f64, f64) {
    fx_lane::drag_end(fx.t, fx.dur, end, to)
}

pub fn nudged(fx: &Fx, delta: f64) -> (f64, f64) {
    (effect_rules::nudge(fx.t, delta), fx.dur)
}

pub fn hold_survives(line_t: f64, band_t: f64, band_dur: f64) -> bool {
    !hold_drops(band_t, band_dur, line_t)
}

pub fn hold_drops(t: f64, dur: f64, line: f64) -> bool {
    line < t - HOLD_RELEASE_SECONDS || line > t + dur + HOLD_RELEASE_SECONDS
}

/// F3.8 S4: always from the live effect, never the form's snapshot (`form_snapshot` only makes the rule visible).
pub fn live_box(
    live: &Fx,
    _form_snapshot: Option<(f64, f64, f64, f64)>,
) -> (Option<f64>, Option<f64>, Option<f64>, Option<f64>) {
    (live.cx, live.cy, live.wf, live.hf)
}

pub const GONE: &str = effect_rules::GONE;

/// F3.8 S5: one Undo entry per form visit, until a refusal resets it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LiveForm {
    pub undo_pushed: bool,
}

impl LiveForm {
    pub fn first_answer(&mut self) -> bool {
        if self.undo_pushed {
            return false;
        }
        self.undo_pushed = true;
        true
    }
}

pub fn keystroke_lands(pending_ms: f64, debounce_ms: f64) -> bool {
    pending_ms >= debounce_ms
}

pub fn picked_up(label: &str) -> String {
    format!("{label} picked up")
}

pub fn removed(label: &str) -> String {
    format!("removed {label} \u{2014} \u{21b6} Undo takes it back")
}

pub fn moved(label: &str) -> String {
    format!("{label} moved \u{2014} \u{21b6} Undo takes it back")
}

pub fn resized(label: &str) -> String {
    format!("{label} resized \u{2014} \u{21b6} Undo takes it back")
}

pub const CANCELLED: &str = "cancelled";
