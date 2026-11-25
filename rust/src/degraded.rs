//! §02-services.md §4 Degraded modes: what each missing piece does to a job.

pub use crate::tools::cutpass::SNAP_TOLERANCE_SECONDS;

/// `P.machine.silenceThresholdDB`: a run at or under it is silence.
pub const SILENCE_THRESHOLD_DB: f64 = -35.0;

/// `P.machine.silenceMinSeconds`: shorter is a gap between words.
pub const SILENCE_MIN_SECONDS: f64 = 0.4;

pub const FINISH_LENGTH: &str = "length";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutSource {
    Words,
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
                // An edge already inside a silence is at distance zero, so it keeps the second it asked for.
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

pub fn tools_refused(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    if lower.contains("stop") || lower.contains("end of turn") {
        return false;
    }
    if crate::llm_retry::transport_death(&lower) {
        return false;
    }
    // A 5xx is a broken server, not a refusal, whatever it says about tools; a 501 is the server saying it does not.
    if answered_status(&lower).is_some_and(|status| (500..600).contains(&status) && status != 501) {
        return false;
    }
    lower.contains("tool")
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolsFallback {
    RunAsOneJsonAnswer,
    FailCall,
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
