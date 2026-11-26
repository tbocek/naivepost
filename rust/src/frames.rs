//! F1.6 Frames per video (`spec/04-prepare.md`): a footage source into `prepare/inputs/frames/<source>/`.

use std::path::Path;

use crate::clock::frame_name;
use crate::describe::trim_seconds as trim_number;
use crate::layout::Tree;
use crate::prepare::EXTRACTION_GRID;
use crate::requests::{self, SceneChange};

pub const GRID: f64 = EXTRACTION_GRID;
/// An scdet score over this, on the 4-per-second stream, is a scene change.
pub const SCENE_THRESHOLD: f64 = 1.0;
/// Changes nearer than this merge into the first.
pub const SCENE_MIN_GAP: f64 = 0.5;
pub const SCENE_FPS: u32 = 4;
/// For the analysis only.
pub const SCENE_WIDTH: u32 = 640;
/// Under two workers buys nothing; over eight is disk contention, not ffmpeg processes.
pub const WORKERS_MIN: usize = 2;
pub const WORKERS_MAX: usize = 8;
/// One worker's job: each worker is a fresh ffmpeg and seek, so splitting a tiny job costs more than it saves.
pub const TINY_JOB_FRAMES: usize = 20;
/// The `.llmframes/` width; 896 px sits inside what Prepare's models take.
pub const LLM_FRAME_WIDTH: u32 = 896;
pub const STORED_FRAME_JPEG_QUALITY: u32 = 2;

pub fn marker_matches(found: Option<(f64, f64)>, grid: f64, threshold: f64) -> bool {
    match found {
        Some((found_grid, found_threshold)) => {
            (found_grid - grid).abs() < 1e-9 && (found_threshold - threshold).abs() < 1e-9
        }
        None => false,
    }
}

pub fn scene_pass_plan() -> Vec<String> {
    // No threshold for ffmpeg: `scdet=threshold=0` scores every frame and [`scene_changes`] applies the threshold.
    vec![
        "-vf".to_string(),
        format!("fps={SCENE_FPS},scale={SCENE_WIDTH}:-2,scdet=threshold=0,metadata=print:file=-"),
        "-an".to_string(),
        "-f".to_string(),
        "null".to_string(),
        "-".to_string(),
    ]
}

pub fn picture_end(container: f64, scores: &[(f64, f64)]) -> f64 {
    match scores.iter().map(|(at, _)| *at).reduce(f64::max) {
        Some(last) => (last + 1e-6).min(container),
        None => container,
    }
}

pub fn parse_scores(log: &str) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut at: Option<f64> = None;
    for line in log.lines() {
        if let Some(second) = line.split_whitespace().find_map(|field| {
            field
                .strip_prefix("pts_time:")
                .or(field.strip_prefix("pts_time="))
        }) {
            at = second.parse().ok();
        }
        let score = line
            .split_whitespace()
            .find_map(|field| field.rsplit_once("lavfi.scd.score="))
            .map(|(_, value)| value);
        if let (Some(at), Some(score)) = (at, score) {
            if let Ok(score) = score.parse::<f64>() {
                out.push((at, score));
            }
        }
    }
    out
}

pub fn scene_changes(scored: &[(f64, f64)], threshold: f64, min_gap: f64) -> Vec<SceneChange> {
    let mut over: Vec<(f64, f64)> = scored
        .iter()
        .filter(|(_, score)| *score > threshold)
        .copied()
        .collect();
    over.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut kept: Vec<SceneChange> = Vec::new();
    for (time, score) in over {
        match kept.last() {
            Some(last) if time - last.time < min_gap => continue,
            _ => kept.push(SceneChange { time, score }),
        }
    }
    kept
}

pub fn frame_seconds(changes: &[f64], duration: f64, grid: f64) -> Vec<f64> {
    if duration <= grid {
        return match duration > 0.0 {
            true => vec![0.0],
            false => Vec::new(),
        };
    }
    let mut starts: Vec<f64> = vec![0.0];
    starts.extend(changes.iter().filter(|at| **at > 0.0 && **at < duration));
    starts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let mut out: Vec<f64> = Vec::new();
    for (index, start) in starts.iter().enumerate() {
        let end = starts.get(index + 1).copied().unwrap_or(duration);
        if *start >= duration || end <= *start {
            continue;
        }
        let steps = ((end - start) / grid).floor();
        for step in 0..=steps.max(0.0) as u64 {
            let at = start + grid * step as f64;
            if at >= duration {
                break;
            }
            if out.last().is_some_and(|last| (*last - at).abs() < 1e-9) {
                continue;
            }
            out.push(at);
        }
    }
    out
}

pub fn workers(cpus: usize, jobs: usize) -> usize {
    if jobs <= TINY_JOB_FRAMES {
        return 1;
    }
    (cpus / 4).clamp(WORKERS_MIN, WORKERS_MAX)
}

/// Contiguous, none empty, in order: each frame extracted by one worker and named back in the plan's order.
pub fn chunks(indexes: &[usize], workers: usize) -> Vec<Vec<usize>> {
    if indexes.is_empty() {
        return Vec::new();
    }
    let workers = workers.max(1).min(indexes.len());
    let each = indexes.len().div_ceil(workers);
    indexes.chunks(each).map(|chunk| chunk.to_vec()).collect()
}

/// S4: its exact second on the file's own clock, `YYYY-MM-DD_HH-MM-SS.mmm.jpg`.
pub fn frame_file(start: f64, at: f64) -> String {
    format!("{}.jpg", frame_name(start + at))
}

pub fn extract_plan(input: &str, seconds: &[f64], dir: &Path, start: f64) -> Vec<Vec<String>> {
    seconds
        .iter()
        .map(|at| {
            let out = dir.join(frame_file(start, *at));
            vec![
                "-ss".to_string(),
                trim_number(*at),
                "-i".to_string(),
                input.to_string(),
                "-frames:v".to_string(),
                "1".to_string(),
                "-q:v".to_string(),
                STORED_FRAME_JPEG_QUALITY.to_string(),
                out.to_string_lossy().into_owned(),
            ]
        })
        .collect()
}

#[derive(Debug, Clone, Default)]
pub struct Outcome {
    pub logs: Vec<String>,
    pub steps: Vec<String>,
    pub frames: Vec<String>,
    /// The start of the file does not count as a change.
    pub changes: usize,
    pub skipped: bool,
    pub workers: usize,
}

pub fn done_log(base: &str, frames: usize, changes: usize) -> String {
    format!(">>> [{base}] {frames} frames, {changes} scene changes")
}

pub fn run<Ex>(
    tree: &Tree,
    source: &str,
    base: &str,
    duration: f64,
    start: f64,
    threshold: f64,
    grid: f64,
    cpus: usize,
    scene_log: &str,
    mut extract: Ex,
) -> Result<Outcome, String>
where
    Ex: FnMut(&[f64]) -> Result<usize, String>,
{
    let mut out = Outcome::default();

    let found = requests::read_frames_marker(tree, source)?;
    if marker_matches(found, grid, threshold) {
        // Already extracted: nothing to say.
        out.skipped = true;
        return Ok(out);
    }

    let changes = scene_changes(&parse_scores(scene_log), threshold, SCENE_MIN_GAP);
    requests::write_scenes(tree, source, &changes)?;
    out.changes = changes.len();

    let seconds = frame_seconds(
        &changes.iter().map(|change| change.time).collect::<Vec<_>>(),
        duration,
        grid,
    );
    let workers = workers(cpus, seconds.len());
    out.workers = workers;
    let mut written = 0usize;
    for chunk in chunks(&(0..seconds.len()).collect::<Vec<_>>(), workers) {
        out.steps.push(progress_log(out.steps.len() + 1, workers));
        let taken: Vec<f64> = chunk.iter().map(|at| seconds[*at]).collect();
        written += extract(&taken)?;
    }

    requests::write_frames_marker(tree, source, grid, threshold)?;
    out.frames = seconds.iter().map(|at| frame_file(start, *at)).collect();
    out.logs.push(done_log(base, written, changes.len()));
    Ok(out)
}

pub fn progress_log(chunk: usize, workers: usize) -> String {
    format!("extracting frames {chunk}/{workers}")
}
