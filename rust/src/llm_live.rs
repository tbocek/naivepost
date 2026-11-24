//! 05 F2.14 (2026-11-22, the person chose it): while a model call that keeps a run waiting is out, the run's status
//! line says how far it has got — how much it has thought, how much it has written, how long it has been — every
//! [`EVERY`], and the bar pulses. First rewrite: the bar moved only when a round of the answer was complete, so a model
//! thinking for minutes looked the same as a stuck one; the minute's heartbeat went to the log alone.

use std::time::Duration;

use crate::llm_liveness::{duration_spelling, size_spelling};

/// How often the reading is refreshed.
pub const EVERY: Duration = Duration::from_secs(2);

/// What a call in flight has carried so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    /// Bytes of thinking the stream carried.
    pub thought: usize,
    /// Bytes of answer.
    pub answered: usize,
    /// Since the request went out.
    pub seconds: u64,
}

/// The status line for a call still out: what the run is doing (`head`), then the reading.
pub fn line(head: &str, reading: &Reading) -> String {
    let since = duration_spelling(reading.seconds);
    if reading.thought == 0 && reading.answered == 0 {
        return format!("{head} \u{2014} {since} in");
    }
    format!(
        "{head} \u{2014} {} thought, {} written, {since} in",
        size_spelling(reading.thought),
        size_spelling(reading.answered)
    )
}

/// Hand the reading to the run that waits on `step`'s call: the Cut page's suggestion, and Narrate's ▶ Write-and-speak
/// while it is still thinking. Other steps show none. The cut's line leads with the segments its answer has closed so
/// far, read from what `probe` carried (05 S2b; first rewrite: they were counted only once the reply was complete, so a
/// model writing out a long list for minutes still read "thinking over the whole session").
pub fn publish(step: &str, reading: &Reading, probe: &crate::llm_watch_leg::Probe) {
    if step == crate::narrate_live::STEP {
        crate::ui::window_narrate::live_reading(*reading);
        return;
    }
    if step == crate::ui::cut_suggest_model_run::STEP {
        let progress = crate::ui::cut_suggest_model_run::live_progress(&probe.answer());
        crate::ui::cut_suggest_progress::watch(&crate::ui::cut_suggest_watch::Progress {
            line: line(&progress.line, reading),
            ..progress
        });
    }
}
