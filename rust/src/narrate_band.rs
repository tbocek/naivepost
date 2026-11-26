//! §07-narrate#1-screen, the take band's arithmetic (§1's number **10**, inventory §A.7).

use crate::narrate_screen::{self as screen, BAND_MAX_PPS, TAKE_LABEL_MIN_PX};

/// One wheel notch scales the zoom by this; zoom 1 is "the whole recording fits".
pub const ZOOM_NOTCH: f64 = 1.25;

pub const PAN_DIVISOR: f64 = 8.0;

pub fn px_per_second(zoom: f64, duration: f64, width: f64) -> f64 {
    (fit_pps(duration, width) * zoom.max(0.0)).min(BAND_MAX_PPS)
}

/// Negative `wheel_dy` (scroll up) zooms in; never below 1 (fit).
pub fn zoom_step(zoom: f64, wheel_dy: f64) -> f64 {
    (zoom / ZOOM_NOTCH.powf(wheel_dy)).max(1.0)
}

pub fn fit_pps(duration: f64, width: f64) -> f64 {
    if duration <= 0.0 || width <= 0.0 {
        return 1.0;
    }
    width / duration
}

pub fn needs_scrollbar(zoom: f64, duration: f64, width: f64) -> bool {
    content_px(zoom, duration, width) > width + f64::EPSILON
}

/// One Shift+wheel notch's pan, in px (§A.7: w/8).
pub fn pan_by(width: f64) -> f64 {
    (width / PAN_DIVISOR).max(1.0)
}

pub fn content_px(zoom: f64, duration: f64, width: f64) -> f64 {
    duration * px_per_second(zoom, duration, width)
}

pub fn x_to_second(x: f64, offset: f64, pps: f64) -> f64 {
    ((x + offset) / pps.max(f64::EPSILON)).max(0.0)
}

pub fn second_to_px(t: f64, offset: f64, pps: f64) -> f64 {
    (t * pps - offset).max(0.0)
}

pub fn take_shows_label(width_px: f64) -> bool {
    width_px > TAKE_LABEL_MIN_PX
}

/// A take's (left, width) px, clipped to the visible lane.
pub fn take_box(take: (f64, f64), offset: f64, pps: f64, width: f64) -> (f64, f64) {
    let left = take.0 * pps - offset;
    let right = take.1 * pps - offset;
    let l = left.max(0.0);
    let r = right.min(width);
    (l, (r - l).max(0.0))
}

/// Its duration alone (§1's `"4.2s"`), spelled as the status line spells it.
pub fn label_in(take: (f64, f64)) -> String {
    screen::take_label(take.1 - take.0)
}

/// `None` when the pointer is off the band.
pub fn pointer_bar(x: f64, width: f64) -> Option<f64> {
    (x >= 0.0 && x <= width).then_some(x)
}

/// `None` while nothing plays: a parked preview draws no playhead.
pub fn playhead_px(session: f64, offset: f64, pps: f64, playing: bool) -> Option<f64> {
    playing
        .then_some(session * pps - offset)
        .filter(|px| *px >= 0.0)
}

pub fn envelope_note(decoded: bool) -> Option<&'static str> {
    (!decoded).then_some("reading the recording\u{2026}")
}

/// One `(x, peak)` per pixel column, the loudest peak the column covers.
pub fn peak_columns(hz: f64, peaks: &[u8], offset: f64, pps: f64, width: f64) -> Vec<(f64, u8)> {
    if peaks.is_empty() || hz <= 0.0 || pps <= 0.0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut x = 0.0;
    while x < width {
        let first = (x_to_second(x, offset, pps) * hz).floor().max(0.0) as usize;
        let last = (x_to_second(x + 1.0, offset, pps) * hz).ceil().max(0.0) as usize;
        if first >= peaks.len() {
            break;
        }
        let covered = &peaks[first..last.max(first + 1).min(peaks.len())];
        out.push((x, covered.iter().copied().max().unwrap_or(0)));
        x += 1.0;
    }
    out
}

/// Everything the draw func needs, decided from numbers alone (no cairo surface).
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub note: Option<String>,
    /// The red ▶-start bar, drawn through the ruler too (§1).
    pub red_bar_px: f64,
    pub pointer_px: Option<f64>,
    /// The blue live selection, as (left, width) px.
    pub selection_px: Option<(f64, f64)>,
    /// Each take: (left, width, label-or-empty).
    pub takes: Vec<(f64, f64, String)>,
    pub playhead_px: Option<f64>,
    pub scrollable: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BandPaint {
    pub duration: f64,
    pub width: f64,
    /// Fit-relative zoom, 1.0 = the whole recording fits.
    pub zoom: f64,
    /// Px scrolled from the recording's start.
    pub offset: f64,
    pub pps: f64,
    /// Where the red ▶-start bar sits, in seconds.
    pub red_bar: f64,
    /// Pointer x in lane px; negative means off the band.
    pub pointer_x: f64,
    pub selection: Option<(f64, f64)>,
    /// The takes, already cleaned (sorted, ≥ P.eng.takeMinSeconds, merged).
    pub takes: Vec<(f64, f64)>,
    pub session: f64,
    pub playing: bool,
    pub envelope_decoded: bool,
}

pub fn paint_plan(state: &BandPaint) -> Plan {
    Plan {
        note: envelope_note(state.envelope_decoded).map(str::to_string),
        red_bar_px: second_to_px(state.red_bar, state.offset, state.pps),
        pointer_px: pointer_bar(state.pointer_x, state.width),
        selection_px: state
            .selection
            .map(|(from, to)| take_box((from, to), state.offset, state.pps, state.width)),
        takes: state
            .takes
            .iter()
            .map(|take| {
                let (left, w) = take_box(*take, state.offset, state.pps, state.width);
                let label = if take_shows_label(w) {
                    label_in(*take)
                } else {
                    String::new()
                };
                (left, w, label)
            })
            .collect(),
        playhead_px: playhead_px(state.session, state.offset, state.pps, state.playing),
        scrollable: needs_scrollbar(state.zoom, state.duration, state.width),
    }
}
