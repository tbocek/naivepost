//! 05 F2.16 Sync check (new, 2026-11-20) — after ▶ cuts, each camera whose own sound is off (its sound is another
//! recording's, 04 F1.15) is asked whether its PICTURE is in step with that sound, and an audio shift (06 F3.13) is
//! placed only where it is not.
//!
//! No model can time lips here: the audio.cpp models installed answer speech (who speaks when, `session.tsv`), and
//! the vision model sees single frames. So the check is measured: a person moves while they speak, so the camera
//! showing them moves most a moment after their words start. Each camera's movement (the mean change between
//! successive 64×36 grey frames, 30 a second, read once with ffmpeg and cached) is correlated with the speech of the
//! person on it, over every lag within ±3 s; where the correlation peaks is how late the picture runs. On the
//! 10-interview that was +1.1 s for the guest's camera and about 0 for the host's (measured by hand first).
//!
//! The answer is trusted only when it peaks clearly and the recording's three thirds agree on it; a camera with
//! shifts placed by hand that differ along the video is reported and left alone.

use crate::cut::{Cut, Fx};
use crate::textfmt::SessionLine;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Movement samples a second, on the camera file's own clock.
pub const RATE: f64 = 30.0;
/// The grey frame the movement is read from.
pub const FRAME_W: usize = 64;
pub const FRAME_H: usize = 36;
/// How far either way a lag is looked for.
pub const MAX_LAG_SECONDS: f64 = 3.0;
/// A picture this far or further from its sound (beyond the shift in force) is off, and corrected.
pub const OFF_SECONDS: f64 = 0.4;
/// How close a third's answer must come to the whole recording's to count as agreeing.
pub const AGREE_SECONDS: f64 = 0.5;
/// The weakest correlation peak trusted at all.
pub const MIN_PEAK: f64 = 0.03;
/// The top of a curve: what stands within this share of its peak, whose middle is the answer.
pub const PLATEAU: f64 = 0.8;

/// One camera the check asks about.
#[derive(Debug, Clone, PartialEq)]
pub struct Camera {
    /// The recording's name (its row name on the page).
    pub stem: String,
    pub file: PathBuf,
    /// Where the recording's first second stands on the session clock.
    pub start: f64,
    /// The camera row its scenes are shown from (`Seg::cam`).
    pub row: i32,
}

/// What one camera measured.
#[derive(Debug, Clone, PartialEq)]
pub struct Measure {
    /// How late the picture runs behind the sound, seconds (+ late).
    pub lag: f64,
    /// The correlation where it peaks.
    pub peak: f64,
    /// The same answer over each third of the recording, `None` where a third has no peak.
    pub thirds: Vec<Option<f64>>,
    /// The speaker whose words the movement followed.
    pub speaker: String,
}

/// What the check does about one camera.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// In step: the shift in force (0 for none) is within [`OFF_SECONDS`] of what was measured.
    InStep { lag: f64, kept: f64 },
    /// Off: a shift of `lag` replaces what was in force.
    Shift { lag: f64, was: f64 },
    /// Nothing clear enough to act on.
    Unsure { lag: Option<f64> },
    /// Shifts placed by hand differ along the video: left as they are.
    Mixed { lag: f64 },
}

// --- the measurement --------------------------------------------------------------------------------------

/// Mean absolute change between successive frames of `raw` (FRAME_W × FRAME_H grey, one after another).
pub fn motion(raw: &[u8]) -> Vec<f32> {
    let size = FRAME_W * FRAME_H;
    let frames: Vec<&[u8]> = raw.chunks_exact(size).collect();
    let mut out = vec![0f32; frames.len()];
    for k in 1..frames.len() {
        out[k] = change(frames[k - 1], frames[k]);
    }
    out
}

fn change(before: &[u8], after: &[u8]) -> f32 {
    before
        .iter()
        .zip(after)
        .map(|(a, b)| (f32::from(*a) - f32::from(*b)).abs())
        .sum::<f32>()
        / before.len() as f32
}

fn smooth(x: &[f32], half: usize) -> Vec<f32> {
    let n = x.len();
    let mut sums = vec![0f64; n + 1];
    for (i, value) in x.iter().enumerate() {
        sums[i + 1] = sums[i] + f64::from(*value);
    }
    (0..n)
        .map(|i| {
            let (a, b) = (i.saturating_sub(half), (i + half + 1).min(n));
            ((sums[b] - sums[a]) / (b - a) as f64) as f32
        })
        .collect()
}

/// Slow changes (light, a person settling) taken out: a 10 s running mean subtracted.
fn high_pass(x: &[f32]) -> Vec<f32> {
    let slow = smooth(x, (5.0 * RATE) as usize);
    x.iter().zip(slow).map(|(v, s)| v - s).collect()
}

/// When `speaker` speaks, on the camera file's clock (`start` is the file's first second on the session clock):
/// 1 inside each of their lines, 0 elsewhere, `n` samples long.
pub fn activity(said: &[SessionLine], speaker: &str, start: f64, n: usize) -> Vec<f32> {
    let mut out = vec![0f32; n];
    for line in said.iter().filter(|line| line.who == speaker) {
        let from = ((line.start - start) * RATE).max(0.0) as usize;
        let to = (((line.end - start) * RATE).max(0.0) as usize).min(n);
        for sample in out.iter_mut().take(to).skip(from) {
            *sample = 1.0;
        }
    }
    out
}

/// The correlation of speech at `t` with movement at `t + lag`, for every lag within ±[`MAX_LAG_SECONDS`], over the
/// samples `from..to`. Both signals are already high-passed.
pub fn curve(speech: &[f32], moved: &[f32], from: usize, to: usize) -> Vec<(f64, f64)> {
    let steps = (MAX_LAG_SECONDS * RATE).round() as i64;
    let n = moved.len().min(speech.len()) as i64;
    (-steps..=steps)
        .map(|step| {
            let (mut both, mut ss, mut mm) = (0f64, 0f64, 0f64);
            for k in from as i64..(to as i64).min(n) {
                let j = k + step;
                if j < 0 || j >= n {
                    continue;
                }
                let (s, m) = (f64::from(speech[k as usize]), f64::from(moved[j as usize]));
                both += s * m;
                ss += s * s;
                mm += m * m;
            }
            (step as f64 / RATE, both / (ss * mm).sqrt().max(1e-12))
        })
        .collect()
}

/// Where a curve peaks: the middle of the stretch around its highest point that stands within [`PLATEAU`] of it,
/// weighted by height. A person's movement leads or trails their words by a varying beat, so the top is a plateau,
/// and its middle is steadier than its single highest sample. `None` for a curve that never rises above 0.
pub fn peak_of(curve: &[(f64, f64)]) -> Option<(f64, f64)> {
    let (top, &(_, peak)) = curve
        .iter()
        .enumerate()
        .max_by(|a, b| a.1 .1.total_cmp(&b.1 .1))?;
    if peak <= 0.0 {
        return None;
    }
    let floor = peak * PLATEAU;
    let mut first = top;
    while first > 0 && curve[first - 1].1 >= floor {
        first -= 1;
    }
    let mut last = top;
    while last + 1 < curve.len() && curve[last + 1].1 >= floor {
        last += 1;
    }
    let (mut weighted, mut weight) = (0.0, 0.0);
    for &(lag, value) in &curve[first..=last] {
        weighted += lag * value;
        weight += value;
    }
    Some((weighted / weight, peak))
}

/// Measure one camera's `moved` series against the speech of each of `speakers`: the one whose words its movement
/// follows best is the person on it. `None` with no speaker or no peak.
pub fn measure(
    moved: &[f32],
    said: &[SessionLine],
    start: f64,
    speakers: &[String],
) -> Option<Measure> {
    let n = moved.len();
    if n < (RATE * 60.0) as usize {
        return None;
    }
    let moved = high_pass(&smooth(moved, (RATE / 6.0) as usize));
    let mut best: Option<(Measure, Vec<f32>)> = None;
    for speaker in speakers {
        let speech = high_pass(&activity(said, speaker, start, n));
        let Some((lag, peak)) = peak_of(&curve(&speech, &moved, 0, n)) else {
            continue;
        };
        if best.as_ref().is_none_or(|(held, _)| peak > held.peak) {
            best = Some((
                Measure {
                    lag,
                    peak,
                    thirds: Vec::new(),
                    speaker: speaker.clone(),
                },
                speech,
            ));
        }
    }
    let (mut found, speech) = best?;
    found.thirds = (0..3)
        .map(|third| {
            peak_of(&curve(&speech, &moved, third * n / 3, (third + 1) * n / 3)).map(|(lag, _)| lag)
        })
        .collect();
    Some(found)
}

/// Is a measure clear enough to act on: a real peak, and at least two of the three thirds within
/// [`AGREE_SECONDS`] of the whole recording's answer.
pub fn sure(found: &Measure) -> bool {
    let agreeing = found
        .thirds
        .iter()
        .flatten()
        .filter(|lag| (*lag - found.lag).abs() <= AGREE_SECONDS)
        .count();
    found.peak >= MIN_PEAK && agreeing >= 2
}

// --- what is in force, and what to do -----------------------------------------------------------------------

/// The shift in force over camera `row`'s kept scenes (the delay at each one's middle): one value when they all
/// agree, `None` when shifts placed by hand differ along the video. A camera with no scene answers 0.
pub fn in_force(cut: &Cut, row: i32) -> Option<f64> {
    let delays: Vec<f64> = cut
        .segs
        .iter()
        .filter(|seg| !seg.is_insert() && crate::cut_cam::scene_row(seg) == row && seg.e > seg.s)
        .map(|seg| crate::fx_audio_shift::delay_at(&cut.segs, &cut.fx, row, (seg.s + seg.e) / 2.0))
        .collect();
    let Some(first) = delays.first().copied() else {
        return Some(0.0);
    };
    delays
        .iter()
        .all(|delay| (delay - first).abs() < 0.05)
        .then_some(first)
}

/// What to do about one camera: shift it only when the measure is sure and differs from what is in force by
/// [`OFF_SECONDS`] or more.
pub fn decide(found: Option<&Measure>, in_force: Option<f64>) -> Verdict {
    let Some(found) = found.filter(|found| sure(found)) else {
        return Verdict::Unsure {
            lag: found.map(|found| found.lag),
        };
    };
    let lag = (found.lag * 10.0).round() / 10.0;
    match in_force {
        None => Verdict::Mixed { lag },
        Some(kept) if (lag - kept).abs() < OFF_SECONDS => Verdict::InStep { lag, kept },
        Some(was) => Verdict::Shift { lag, was },
    }
}

/// `cut` with camera `row`'s shifts replaced by one moving its picture `lag` seconds from the video's first second on.
pub fn corrected(cut: &Cut, row: i32, lag: f64) -> Cut {
    let mut out = cut.clone();
    out.fx
        .retain(|fx| !(crate::fx_audio_shift::is_shift(fx) && fx.cam == row));
    if lag.abs() >= 0.0005 {
        out.fx.push(Fx {
            kind: crate::fx_audio_shift::KIND.to_string(),
            t: 0.0,
            dur: crate::fx_audio_shift::MARK_SECONDS,
            delay: lag,
            reach: crate::fx_audio_shift::REACH_ON.to_string(),
            cam: row,
            ..Default::default()
        });
    }
    out
}

/// The seconds `camera`'s take answers for on its row: from its start (0 for the row's first take, so a shift
/// still reaches back to the video's first second) to the next take's start on the same row.
pub fn take_span(cameras: &[Camera], camera: &Camera) -> (f64, f64) {
    let mut starts: Vec<f64> = cameras
        .iter()
        .filter(|other| other.row == camera.row)
        .map(|other| other.start)
        .collect();
    starts.sort_by(f64::total_cmp);
    let first = starts.first().copied().unwrap_or(camera.start);
    let from = if (camera.start - first).abs() < 1e-9 {
        0.0
    } else {
        camera.start
    };
    let to = starts
        .iter()
        .copied()
        .find(|start| *start > camera.start + 1e-9)
        .unwrap_or(f64::INFINITY);
    (from, to)
}

/// [`in_force`] over the scenes of row `row` whose middle falls in `from..to`.
pub fn in_force_over(cut: &Cut, row: i32, from: f64, to: f64) -> Option<f64> {
    let delays: Vec<f64> = cut
        .segs
        .iter()
        .filter(|seg| !seg.is_insert() && crate::cut_cam::scene_row(seg) == row && seg.e > seg.s)
        .filter(|seg| {
            let mid = (seg.s + seg.e) / 2.0;
            from <= mid && mid < to
        })
        .map(|seg| crate::fx_audio_shift::delay_at(&cut.segs, &cut.fx, row, (seg.s + seg.e) / 2.0))
        .collect();
    let Some(first) = delays.first().copied() else {
        return Some(0.0);
    };
    delays
        .iter()
        .all(|delay| (delay - first).abs() < 0.05)
        .then_some(first)
}

/// [`corrected`] over `from..to` only: the row's shifts placed in those seconds give way to one at `from`, and a
/// later take's own shifts stand. A take that does not run to the end hands its seconds back at `to`: the shift in
/// force there before is placed again, so the take after keeps what it had.
pub fn corrected_over(cut: &Cut, row: i32, lag: f64, from: f64, to: f64) -> Cut {
    let after = to
        .is_finite()
        .then(|| crate::fx_audio_shift::delay_at(&cut.segs, &cut.fx, row, to));
    let mut out = cut.clone();
    out.fx.retain(|fx| {
        !(crate::fx_audio_shift::is_shift(fx) && fx.cam == row && fx.t >= from && fx.t < to)
    });
    let shift = |t: f64, delay: f64| Fx {
        kind: crate::fx_audio_shift::KIND.to_string(),
        t,
        dur: crate::fx_audio_shift::MARK_SECONDS,
        delay,
        reach: crate::fx_audio_shift::REACH_ON.to_string(),
        cam: row,
        ..Default::default()
    };
    // A shift of nought from the video's start is no shift: nothing is written, as [`corrected`] writes nothing.
    if lag.abs() >= 0.0005 || from > 0.0 {
        out.fx.push(shift(from, lag));
    }
    if let Some(after) = after {
        if !out.fx.iter().any(|fx| {
            crate::fx_audio_shift::is_shift(fx) && fx.cam == row && (fx.t - to).abs() < 1e-9
        }) {
            out.fx.push(shift(to, after));
        }
    }
    out
}

fn seconds(value: f64) -> String {
    format!("{value:+.1}s")
}

/// The log line for one camera.
pub fn line_for(name: &str, verdict: &Verdict) -> String {
    match verdict {
        Verdict::InStep { lag, kept } if kept.abs() < 0.0005 => format!(
            ">>> sync: {name} — its picture is in step with its sound (measured {}) — nothing to shift",
            seconds(*lag)
        ),
        Verdict::InStep { lag, kept } => format!(
            ">>> sync: {name} — the {} shift in place matches what was measured ({}) — kept",
            seconds(*kept),
            seconds(*lag)
        ),
        Verdict::Shift { lag, was } => format!(
            ">>> sync: {name} — its picture runs {:.1}s {} its sound (shift in place {}) — shifted {} from 0:00 \
             (⇆ Audio shift; ↶ Undo takes it back)",
            lag.abs(),
            if *lag > 0.0 { "behind" } else { "ahead of" },
            seconds(*was),
            seconds(*lag)
        ),
        Verdict::Unsure { lag: Some(lag) } => format!(
            ">>> sync: {name} — not clear enough to act on (about {}) — left as it is",
            seconds(*lag)
        ),
        Verdict::Unsure { lag: None } => format!(
            ">>> sync: {name} — too little speech or movement to measure — left as it is"
        ),
        Verdict::Mixed { lag } => format!(
            ">>> sync: {name} — shifts placed by hand differ along the video — left as they are (measured {})",
            seconds(*lag)
        ),
    }
}

/// The status line after the check: how many cameras were asked and how many were shifted.
pub fn summary(cameras: usize, shifted: usize) -> String {
    match shifted {
        0 => format!(
            "sync: {cameras} camera(s) checked \u{2014} every picture in step with its sound"
        ),
        _ => format!(
            "sync: {cameras} camera(s) checked \u{2014} {shifted} shifted into step (see the log)"
        ),
    }
}

// --- the camera's movement, read once ------------------------------------------------------------------------

/// Where a camera's movement series is kept.
pub fn motion_file(tree: &crate::layout::Tree, stem: &str) -> PathBuf {
    tree.dir().join("cache/motion").join(format!("{stem}.f32"))
}

fn stamp_of(file: &Path) -> Option<String> {
    let meta = std::fs::metadata(file).ok()?;
    let secs = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(format!("{} {secs}\n", meta.len()))
}

/// A camera's movement series: from the cache when the file is the one it was read from (size and time), else read
/// with ffmpeg (every frame at [`RATE`], [`FRAME_W`]×[`FRAME_H`] grey) and kept.
pub fn motion_of_file(
    tree: &crate::layout::Tree,
    ffmpeg: &str,
    file: &Path,
    stem: &str,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<f32>, String> {
    let stamp = stamp_of(file).ok_or_else(|| format!("{}: not readable", file.display()))?;
    let kept = motion_file(tree, stem);
    if let Ok(bytes) = std::fs::read(&kept) {
        if let Some(rest) = bytes.strip_prefix(stamp.as_bytes()) {
            return Ok(rest
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect());
        }
    }
    let filter = format!("fps={RATE},scale={FRAME_W}:{FRAME_H}:flags=area,format=gray");
    let mut child = std::process::Command::new(ffmpeg)
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(file)
        .args(["-map", "0:v:0", "-vf", &filter, "-f", "rawvideo", "-"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|why| format!("{ffmpeg}: {why}"))?;
    let mut out = child.stdout.take().ok_or("ffmpeg gave no output")?;
    let size = FRAME_W * FRAME_H;
    let (mut before, mut frame) = (vec![0u8; size], vec![0u8; size]);
    let mut series: Vec<f32> = Vec::new();
    while out.read_exact(&mut frame).is_ok() {
        series.push(if series.is_empty() {
            0.0
        } else {
            change(&before, &frame)
        });
        std::mem::swap(&mut before, &mut frame);
        if series.len().is_multiple_of(3000) && cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("stopped".to_string());
        }
    }
    let _ = child.wait();
    if series.is_empty() {
        return Err(format!("{}: no picture read", file.display()));
    }
    let mut bytes = stamp.into_bytes();
    for value in &series {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    if let Some(dir) = kept.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&kept, bytes);
    Ok(series)
}

/// Whose words a camera's movement is measured against: the person `prepare/who.json` puts on it (its camera named
/// as the recording, or the recording a copy of it, `cam1` for `cam1.deblurred`), else every speaker.
pub fn speakers_for(
    stem: &str,
    people: &[crate::who::Person],
    said: &[SessionLine],
) -> Vec<String> {
    if let Some(person) = people.iter().find(|person| {
        !person.camera.is_empty()
            && (stem == person.camera || stem.starts_with(&format!("{}.", person.camera)))
            && !person.speaker.is_empty()
    }) {
        return vec![person.speaker.clone()];
    }
    let mut out: Vec<String> = Vec::new();
    for line in said.iter().filter(|line| crate::who::is_speaker(&line.who)) {
        if !out.contains(&line.who) {
            out.push(line.who.clone());
        }
    }
    out
}

/// The whole check over `cut`: each camera measured, decided and, where off, corrected. Answers the cut as it ends
/// up and one log line per camera.
#[allow(clippy::too_many_arguments)] // the session's pieces, each read once by the caller
pub fn check(
    tree: &crate::layout::Tree,
    cut: &Cut,
    cameras: &[Camera],
    people: &[crate::who::Person],
    said: &[SessionLine],
    ffmpeg: &str,
    cancelled: &dyn Fn() -> bool,
) -> (Cut, Vec<String>) {
    let mut out = cut.clone();
    let mut lines = Vec::new();
    for camera in cameras {
        if cancelled() {
            break;
        }
        let moved = match motion_of_file(tree, ffmpeg, &camera.file, &camera.stem, cancelled) {
            Ok(moved) => moved,
            Err(why) => {
                lines.push(format!(
                    "!!! sync: {} — the picture could not be read ({why}) — left as it is",
                    camera.stem
                ));
                continue;
            }
        };
        let speakers = speakers_for(&camera.stem, people, said);
        let found = measure(&moved, said, camera.start, &speakers);
        // A row may hold several takes one after another: each answers for its own seconds, from its start to the
        // next take's on that row (first rewrite: each file's verdict replaced the whole row's shifts, so the last
        // take measured won for all of them).
        let (from, to) = take_span(cameras, camera);
        let verdict = decide(found.as_ref(), in_force_over(&out, camera.row, from, to));
        if let Verdict::Shift { lag, .. } = verdict {
            out = corrected_over(&out, camera.row, lag, from, to);
        }
        lines.push(line_for(&camera.stem, &verdict));
    }
    (out, lines)
}
