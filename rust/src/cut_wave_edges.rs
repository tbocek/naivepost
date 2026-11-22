//! §02-services.md §4.1 — no aligner: the cut points come off the waveform.

use crate::degraded::{self, CutSource};
use crate::layout::Tree;
use crate::wave;

/// §4.1's threshold in dBFS — a bucket quieter than this is a silence one may cut in.
pub const SILENCE_THRESHOLD_DB: f64 = crate::degraded::SILENCE_THRESHOLD_DB;

/// §4.1 / `P.machine.silenceMinSeconds` — a run of quiet shorter than this is the gap between two
/// words, not a place to cut.
pub const SILENCE_MIN_SECONDS: f64 = crate::degraded::SILENCE_MIN_SECONDS;

/// §4.1's reach: how near a silence a red line has to sit to be moved onto it.
pub const TOLERANCE_SECONDS: f64 = degraded::SNAP_TOLERANCE_SECONDS;

pub struct Envelope {
    pub lane: String,
    pub at: f64,
    pub hz: f64,
    pub peaks: Vec<u8>,
}

/// Read every footage row's cached envelope, in row order, on the recording's own level: the silence threshold
/// is a level under full scale, and a quiet recording's speech sat under it. `placed` is the cut's placement of its
/// clips from elsewhere (`Cut::placed`, 05 F2.10 S5).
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

/// The same envelopes as the cache holds them: how loud each recording really is.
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
    // Placed by the clock's names: a clip from elsewhere has none and sits at the session's start, or where the cut
    // places it, as the page draws it.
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

/// A lane's silences as (start, end) session seconds, from [`crate::degraded::silence_spans`] over
/// its peaks.
pub fn silences_of(env: &Envelope) -> Vec<(f64, f64)> {
    let peaks: Vec<f64> = env.peaks.iter().map(|peak| f64::from(*peak)).collect();
    degraded::silence_spans(&peaks, env.hz, SILENCE_THRESHOLD_DB, SILENCE_MIN_SECONDS)
        .into_iter()
        .map(|(start, end)| (start + env.at, end + env.at))
        .collect()
}

/// Dead air across the session: the seconds some recording covers and none has sound in, as (start, end) session
/// seconds of at least [`SILENCE_MIN_SECONDS`]. A recording's own silence while another one, running at the same time,
/// hears someone is not dead air (first rewrite: every recording's silences were pooled, so a quiet camera beside the
/// one recording the speaker cut that speaker's words out).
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

/// Overlapping or touching spans joined, in time order.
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

/// §4.1 — the two ends of a band, each nudged onto the nearer end of the nearest silence on the
/// row's own lane, or `None` when no silence is near.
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

/// Whether this session's Cut page should snap ＋ Add's ends off the waveform: no aligner named in
/// `aligner`, which is exactly the box §4.1 means (empty = none).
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

/// The lane a footage row's band belongs to: the footage sources in row order, nth one.
/// F2.7: the recording whose sound a band on camera row `row` stands over: the one the page placed on that row
/// (`rows`, in `recordings`' order) that covers most of `start..end`. A row holds every recording coloured onto
/// it, so the row's number is not a source's index (first rewrite: the nth footage source, so on a session of
/// several takes per camera the snap read another take's silences).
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
