//! §06-effects#8 bullet 4: may a planned 1× read head's sound be read back at all?

use crate::fx_lane;
use crate::produce_details as details;

/// §8: only where the sound drifts by at least `machine.driftSeconds` AND the run is not closed by what the clip is.
pub fn opens(planned: f64, actual: f64, source_is_footage: bool, on_recording: bool) -> bool {
    source_is_footage
        && on_recording
        && details::drifts(planned, actual)
        && fx_lane::debt(planned, actual).abs() >= fx_lane::DEBT_TAIL_MIN_SECONDS
}

/// An insert (a card, a copy) films nothing; plain footage does.
pub fn source_is_footage(seg: &crate::cut::Seg) -> bool {
    seg.ins.is_empty()
}

/// `runs` are [`crate::timeline::filmed_runs`], as the Cut page reads them, so preview and render agree.
pub fn on_recording(seg: &crate::cut::Seg, runs: &[(f64, f64)]) -> bool {
    runs.iter()
        .any(|(start, end)| start < &seg.e && seg.s < *end)
}
