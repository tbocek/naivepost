//! §02-services §4.1 — no aligner: the cut points come off the waveform.

use crate::degraded::{self, CutSource};
use crate::layout::Tree;
use crate::wave;

pub const SILENCE_THRESHOLD_DB: f64 = crate::degraded::SILENCE_THRESHOLD_DB;

/// `P.machine.silenceMinSeconds`: shorter quiet is the gap between two words, not a place to cut.
pub const SILENCE_MIN_SECONDS: f64 = crate::degraded::SILENCE_MIN_SECONDS;

/// How near a silence a red line has to sit to be moved onto it.
pub const TOLERANCE_SECONDS: f64 = degraded::SNAP_TOLERANCE_SECONDS;

pub struct Envelope {
    pub lane: String,
    pub at: f64,
    pub hz: f64,
    pub peaks: Vec<u8>,
}

/// Each footage row's cached envelope, in row order, on the recording's own level (a quiet recording's speech sits
/// under a full-scale threshold); `placed` is `Cut::placed` (05 F2.10 S5).
pub fn read_lanes(
    tree: &Tree,
    sources: &[crate::project::Source],
    placed: &std::collections::BTreeMap<String, f64>,
) -> Vec<Envelope> {
    read_lanes_as_stored(tree, sources, placed)
        .into_iter()
        .map(|env| Envelope {
            peaks: crate::wave_build::levelled_peaks(&env.peaks),
            ..env
        })
        .collect()
}

/// As the cache holds them: how loud each recording really is.
pub fn read_lanes_as_stored(
    tree: &Tree,
    sources: &[crate::project::Source],
    placed: &std::collections::BTreeMap<String, f64>,
) -> Vec<Envelope> {
    let named: Vec<(&str, &str)> = sources
        .iter()
        .map(|source| {
            (
                source.path.rsplit('/').next().unwrap_or(&source.path),
                source.path.as_str(),
            )
        })
        .collect();
    // A clip from elsewhere has no clock name: it sits at the session's start, or where the cut places it.
    let offsets: Vec<f64> = crate::fix_transcripts::placement(
        &sources
            .iter()
            .map(|source| source.clock_name())
            .collect::<Vec<_>>(),
    )
    .into_iter()
    .zip(sources)
    .map(|(at, source)| {
        let moved = source
            .clip
            .then(|| placed.get(lane_key(&source.path)).copied())
            .flatten();
        at + moved.unwrap_or(0.0)
    })
    .collect();
    named
        .iter()
        .zip(offsets)
        .filter_map(|((name, stored), at)| {
            let (size, mtime) = crate::wave_build::stamp_of_stored(tree, stored)?;
            let wave = wave::read(tree, lane_key(name), size, mtime).ok()??;
            let peaks = wave.chans.first()?.clone();
            Some(Envelope {
                lane: lane_key(name).to_string(),
                at,
                hz: wave.hz,
                peaks,
            })
        })
        .collect()
}

fn lane_key(stored: &str) -> &str {
    let name = stored.rsplit('/').next().unwrap_or(stored);
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

pub fn silences_of(env: &Envelope) -> Vec<(f64, f64)> {
    let peaks: Vec<f64> = env.peaks.iter().map(|peak| f64::from(*peak)).collect();
    degraded::silence_spans(&peaks, env.hz, SILENCE_THRESHOLD_DB, SILENCE_MIN_SECONDS)
        .into_iter()
        .map(|(start, end)| (start + env.at, end + env.at))
        .collect()
}

/// Seconds some recording covers and none has sound in, at least [`SILENCE_MIN_SECONDS`] long: one recording's
/// silence while another hears someone is not dead air.
pub fn dead_air(lanes: &[Envelope]) -> Vec<(f64, f64)> {
    let mut covered: Vec<(f64, f64)> = Vec::new();
    let mut heard: Vec<(f64, f64)> = Vec::new();
    for env in lanes {
        if env.hz <= 0.0 {
            continue;
        }
        let (from, to) = (env.at, env.at + env.peaks.len() as f64 / env.hz);
        covered.push((from, to));
        let mut at = from;
        for (quiet_from, quiet_to) in silences_of(env) {
            if quiet_from > at {
                heard.push((at, quiet_from));
            }
            at = at.max(quiet_to);
        }
        if to > at {
            heard.push((at, to));
        }
    }
    let covered = merged(covered);
    let heard = merged(heard);
    let mut out = Vec::new();
    for (from, to) in covered {
        let mut at = from;
        for &(sound_from, sound_to) in &heard {
            if sound_to <= at || sound_from >= to {
                continue;
            }
            if sound_from > at {
                out.push((at, sound_from));
            }
            at = at.max(sound_to);
        }
        if to > at {
            out.push((at, to));
        }
    }
    out.retain(|(from, to)| to - from >= SILENCE_MIN_SECONDS);
    out
}

fn merged(mut spans: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (from, to) in spans {
        match out.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => out.push((from, to)),
        }
    }
    out
}

/// §4.1: each end nudged onto the nearer end of the nearest silence on the row's lane; `None` when none is near.
pub fn band_edges(
    envs: &[Envelope],
    lane: &str,
    start: f64,
    end: f64,
) -> (Option<f64>, Option<f64>) {
    let Some(env) = envs.iter().find(|env| env.lane == lane) else {
        return (None, None);
    };
    let silences = silences_of(env);
    let both = degraded::cut_points(&[start, end], &silences, TOLERANCE_SECONDS);
    (both[0], both[1])
}

/// No aligner named in `aligner` (empty = none), the case §4.1 means.
pub fn waveform_mode(aligner: &str) -> bool {
    degraded::cut_source(aligner) == CutSource::Waveform
}

pub fn aligner_from_settings() -> String {
    match crate::settings::from_environment() {
        Some(paths) => crate::settings::read(&paths)
            .map(|conf| conf.align_model)
            .unwrap_or_default(),
        None => String::new(),
    }
}

/// F2.7: the recording on row `row` covering most of `start..end`; a row holds several recordings, so its number
/// is not a source index.
pub fn lane_for_band(
    recordings: &[crate::timeline::Recording],
    rows: &[usize],
    row: usize,
    start: f64,
    end: f64,
) -> Option<String> {
    recordings
        .iter()
        .zip(rows)
        .filter(|(_, placed)| **placed == row)
        .map(|(rec, _)| (rec, rec.end.min(end) - rec.start.max(start)))
        .filter(|(_, covered)| *covered > 0.0)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(rec, _)| lane_key(&rec.base).to_string())
}

pub fn lane_for_row(sources: &[crate::project::Source], row: i32) -> Option<String> {
    sources
        .iter()
        .filter(|source| source.footage)
        .nth(usize::try_from(row).ok()?)
        .map(|source| lane_key(&source.path).to_string())
}
