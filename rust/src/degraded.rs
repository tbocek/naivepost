//! §02-services.md §4 Degraded modes: what each missing piece does to a job.

pub use crate::tools::cutpass::SNAP_TOLERANCE_SECONDS;

/// A run of samples at or under this is silence. P.machine.silenceThresholdDB
pub const SILENCE_THRESHOLD_DB: f64 = -35.0;

/// Shorter than this and it is a gap between words, not somewhere to cut. P.machine.silenceMinSeconds
pub const SILENCE_MIN_SECONDS: f64 = 0.4;

/// `finish_reason` for a reply that ran into the token ceiling and was cut off mid-answer.
pub const FINISH_LENGTH: &str = "length";

/// says what to do about it.
pub const CUTOFF_RETRY: &str = "your answer stopped in the middle -- it was too long to finish. \
                                Answer again with far fewer items";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutSource {
    /// Word timings: an edge can land between two words of one breath.
    Words,
    /// Waveform only: clean wherever a silence offers itself, and nowhere else.
    Waveform,
}

pub fn cut_source(aligner: &str) -> CutSource {
    if aligner.trim().is_empty() {
        CutSource::Waveform
    } else {
        CutSource::Words
    }
}

fn dbfs(peak: f64) -> f64 {
    if peak <= 0.0 {
        return f64::NEG_INFINITY;
    }
    20.0 * peak.log10()
}

pub fn silence_spans(
    peaks: &[f64],
    hz: f64,
    threshold_db: f64,
    min_seconds: f64,
) -> Vec<(f64, f64)> {
    let mut spans = Vec::new();
    let mut run: Option<usize> = None;
    for (index, peak) in peaks.iter().enumerate() {
        let quiet = dbfs(*peak) <= threshold_db;
        match (quiet, run) {
            (true, None) => run = Some(index),
            (false, Some(from)) => {
                push_run(&mut spans, from, index, hz, min_seconds);
                run = None;
            }
            _ => {}
        }
    }
    if let Some(from) = run {
        push_run(&mut spans, from, peaks.len(), hz, min_seconds);
    }
    spans
}

/// Close one run of quiet samples into a span, dropping it when it is too short to cut in.
fn push_run(spans: &mut Vec<(f64, f64)>, from: usize, to: usize, hz: f64, min_seconds: f64) {
    let (start, end) = (from as f64 / hz, to as f64 / hz);
    if end - start >= min_seconds {
        spans.push((start, end));
    }
}

pub fn cut_points(wanted: &[f64], silences: &[(f64, f64)], tolerance: f64) -> Vec<Option<f64>> {
    wanted
        .iter()
        .map(|edge| {
            silences
                .iter()
                // The distance to a silence an edge is already inside is zero, so it wins over any
                // nearby one and the edge keeps the second it asked for.
                .map(|(from, to)| {
                    let distance = if edge >= from && edge <= to {
                        0.0
                    } else {
                        (edge - from).abs().min((edge - *to).abs())
                    };
                    (distance, edge.clamp(*from, *to))
                })
                .filter(|(distance, _)| *distance <= tolerance)
                .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(_, placed)| placed)
        })
        .collect()
}

pub fn web_available(firefox: &str, flatpak: bool) -> bool {
    if flatpak {
        return false;
    }
    let firefox = firefox.trim();
    !firefox.is_empty() && !firefox.eq_ignore_ascii_case("off")
}

pub fn tools_refused(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    if lower.contains("stop") || lower.contains("end of turn") {
        return false;
    }
    if crate::llm_retry::transport_death(&lower) {
        return false;
    }
    // A server that broke (a 5xx) is no refusal, whatever its message says about tools; a 501 is one, the server
    // saying it does not do that (first rewrite: any error mentioning a tool, a 500 too, was remembered as a refusal
    // for the session and the tools were never offered again).
    if answered_status(&lower).is_some_and(|status| (500..600).contains(&status) && status != 501) {
        return false;
    }
    lower.contains("tool")
}

/// The HTTP status an error sentence quotes ("… answered 500: …"), if it quotes one.
fn answered_status(lower: &str) -> Option<u16> {
    let at = lower.find("answered ")? + "answered ".len();
    lower.get(at..at + 3)?.parse().ok()
}

pub fn refused_field(status: u16) -> bool {
    matches!(status, 400 | 422)
}

pub fn refused_answer(status: u16, body: &str) -> bool {
    refused_field(status) && tools_refused(body)
}

pub fn refused_reason(status: u16, body: &str) -> String {
    format!(
        "the request with tools was answered {status}: {}",
        body.trim()
    )
}

/// What a `tools` problem means for the call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolsFallback {
    RunAsOneJsonAnswer,
    FailCall,
    /// Not a tools problem; keep going with tools.
    KeepTools,
}

pub fn tools_fallback(error: &str, round: u32) -> ToolsFallback {
    if !tools_refused(error) {
        return ToolsFallback::KeepTools;
    }
    if round <= 1 {
        ToolsFallback::RunAsOneJsonAnswer
    } else {
        ToolsFallback::FailCall
    }
}

pub fn cut_off(finish_reason: &str) -> bool {
    finish_reason == FINISH_LENGTH
}
