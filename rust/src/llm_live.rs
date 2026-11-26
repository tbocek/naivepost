//! 05 F2.14: while a model call a run waits on is out, the run's status line shows how much it has thought, written
//! and how long it has been, every [`EVERY`], and the bar pulses.

use std::time::Duration;

use crate::llm_liveness::{duration_spelling, size_spelling};

/// How often the reading is refreshed.
pub const EVERY: Duration = Duration::from_secs(2);

/// What a call in flight has carried so far: bytes of thinking and of answer, seconds since the request went out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub thought: usize,
    pub answered: usize,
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

/// Hand the reading to the run waiting on `step`'s call (Cut's suggestion, Narrate's ▶ while thinking); others show
/// none. The cut's line leads with the segments `probe` has closed so far (05 S2b).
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
