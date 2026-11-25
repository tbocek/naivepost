//! F1.7 S1's media leg: the 896-wide copies the vision request sends, one ffmpeg per frame on every core, into
//! `.llmframes/`; stored frames stay at the video's size.

use std::path::Path;

use crate::layout::Tree;
use crate::settings;
use crate::{clock, describe, frames, separate_media, subprocess};

/// Resume is the copy's own existence ("scaled once", §F1.7 S1).
pub fn missing(dir: &Path, base: f64, frames: &[f64]) -> Vec<f64> {
    frames
        .iter()
        .copied()
        .filter(|at| !dir.join(describe::scaled_name(base, *at)).exists())
        .collect()
}

/// The instant the stored folder's first picture names (picked seconds count from it); 0 for nothing readable.
pub fn name_base(tree: &Tree, lane: &str) -> f64 {
    earliest_name(&tree.frames_dir(lane))
        .and_then(|name| {
            clock::read_frame(name.to_string_lossy().strip_suffix(".jpg").unwrap_or(""))
        })
        .unwrap_or(0.0)
}

/// `start` is the source's first session second: stored files are named on the file's clock, but the copy is
/// named at the rebased second `read_images` looks up. A command that exits 0 having written nothing is an error.
pub fn ensure(
    tree: &Tree,
    conf: &settings::Conf,
    lane: &str,
    start: f64,
    frames: &[f64],
    log: &mut impl FnMut(&str),
) -> Result<usize, String> {
    let out_dir = tree.llm_frames_dir(lane);
    let base = name_base(tree, lane);
    let todo = missing(&out_dir, base, frames);
    if todo.is_empty() {
        return Ok(0);
    }
    std::fs::create_dir_all(&out_dir).map_err(|why| format!("{}: {why}", out_dir.display()))?;
    let ffmpeg = separate_media::program(&conf.ffmpeg);
    let stored = tree.frames_dir(lane);
    // Undo `describe::frames_on_disk`'s rebasing: files carry their own clock names, read off the folder.
    let zero = earliest_name(&stored)
        .and_then(|name| stored_seconds(&name.to_string_lossy(), start))
        .unwrap_or(0.0);
    // Thousands of short processes, so every core, each worker a contiguous run; lines are said in frame order after
    // the join, and the failure reported is the earliest frame's.
    let cpus = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let each = todo.len().div_ceil(cpus.min(todo.len()).max(1));
    let done: Vec<(Vec<String>, Result<usize, String>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = todo
            .chunks(each)
            .map(|run| {
                let (ffmpeg, stored, out_dir) = (&ffmpeg, &stored, &out_dir);
                scope.spawn(move || {
                    let mut lines = Vec::new();
                    let mut made = 0usize;
                    for at in run {
                        let input = stored.join(frames::frame_file(start + zero, *at));
                        let out = out_dir.join(describe::scaled_name(base, *at));
                        if let Err(why) =
                            scale_one(ffmpeg, &conf.ffmpeg, &input, &out, out_dir, &mut lines)
                        {
                            return (lines, Err(why));
                        }
                        made += 1;
                    }
                    (lines, Ok(made))
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| {
                handle.join().unwrap_or_else(|_| {
                    (
                        Vec::new(),
                        Err("a frame scaling thread panicked".to_string()),
                    )
                })
            })
            .collect()
    });
    let mut scaled = 0usize;
    let mut failure = None;
    for (lines, outcome) in done {
        for line in &lines {
            log(line);
        }
        match outcome {
            Ok(made) => scaled += made,
            Err(why) => failure = failure.or(Some(why)),
        }
    }
    match failure {
        Some(why) => Err(why),
        None => Ok(scaled),
    }
}

fn scale_one(
    ffmpeg: &str,
    configured: &str,
    input: &Path,
    out: &Path,
    out_dir: &Path,
    lines: &mut Vec<String>,
) -> Result<(), String> {
    if !input.exists() {
        return Err(format!(
            "{}: no stored frame to scale -- {} is not there",
            out_dir.display(),
            input.display()
        ));
    }
    // `-vf` is an output option: before `-i` it scales nothing and ffmpeg copies the JPEG (exit 0), so the width is
    // read back below. `-update 1` writes one still under the frame's own clock name.
    let mut plan: Vec<String> = vec![
        "-y".to_string(),
        "-an".to_string(),
        "-i".to_string(),
        input.display().to_string(),
        "-frames:v".to_string(),
        "1".to_string(),
    ];
    plan.extend(describe::scale_plan(describe::FRAME_WIDTH));
    plan.push("-update".to_string());
    plan.push("1".to_string());
    plan.push(out.display().to_string());
    let owned: Vec<&str> = plan.iter().map(String::as_str).collect();
    subprocess::run(ffmpeg, &owned, |line| lines.push(line.to_string()))?;
    // A probe that cannot answer (no ffprobe, a stub) is not a failed scale; only a width that disagrees is.
    if let Some(made) = image_width(out, configured) {
        if made != describe::FRAME_WIDTH {
            return Err(format!(
                "{}: ffmpeg wrote a {made}-wide copy, not the {}-wide one the frame was asked to be \
                 scaled to -- the filter did not reach the picture",
                out.display(),
                describe::FRAME_WIDTH
            ));
        }
    } else {
        lines.push(format!(
            "    {} scaled without a measurable width: no ffprobe at {}",
            out.display(),
            ffprobe_for(configured)
        ));
    }
    Ok(())
}

/// Beside the configured ffmpeg ([`crate::services::ffprobe_for`]); an empty box means the plain name off PATH.
fn ffprobe_for(configured: &str) -> String {
    crate::services::ffprobe_for(&crate::separate_media::program(configured), "ffprobe")
}

/// `None` when nothing readable is there or the probe cannot be asked.
pub fn image_width(path: &Path, configured_ffmpeg: &str) -> Option<u32> {
    let probe = std::process::Command::new(ffprobe_for(configured_ffmpeg))
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            // One field: `width,height` would make a stub ffprobe invent a height.
            "stream=width",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .ok()?;
    if !probe.status.success() {
        return None;
    }
    String::from_utf8_lossy(&probe.stdout).trim().parse().ok()
}

/// Over the whole session, since leaving one file out slides every other (`fix_transcripts::placement`); an
/// unreadable project sits at the session's start.
pub fn clock_start(project: Option<&crate::project::Project>, index: usize) -> f64 {
    let Some(project) = project else {
        return 0.0;
    };
    let names: Vec<&str> = project
        .sources
        .iter()
        .map(|source| source.clock_name())
        .collect();
    crate::fix_transcripts::placement(&names)
        .into_iter()
        .nth(index)
        .unwrap_or(0.0)
}

pub fn lane_clock(project: Option<&crate::project::Project>, lane: &str) -> f64 {
    let index = project.and_then(|project| {
        project
            .sources
            .iter()
            .position(|source| crate::audio_task::source_lane(&source.path) == lane)
    });
    index.map_or(0.0, |index| clock_start(project, index))
}

/// Every non-footage row of the session (§4), each with the offset its words are placed at.
pub fn alongside(project: Option<&crate::project::Project>, index: usize) -> Vec<(String, f64)> {
    let Some(project) = project else {
        return Vec::new();
    };
    let names: Vec<&str> = project
        .sources
        .iter()
        .map(|source| source.clock_name())
        .collect();
    let offsets = crate::fix_transcripts::placement(&names);
    let video = offsets.get(index).copied().unwrap_or(0.0);
    project
        .sources
        .iter()
        .enumerate()
        .filter(|(_, source)| !source.footage)
        .map(|(position, source)| {
            let name = source
                .path
                .rsplit('/')
                .next()
                .unwrap_or(&source.path)
                .to_string();
            (name, offsets.get(position).copied().unwrap_or(0.0) - video)
        })
        .collect()
}

/// The instant `describe::frames_on_disk` calls second nought.
pub fn earliest_name(dir: &Path) -> Option<std::ffi::OsString> {
    let mut names: Vec<std::ffi::OsString> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name())
        .filter(|name| name.to_string_lossy().ends_with(".jpg"))
        .collect();
    names.sort();
    names.into_iter().next()
}

/// `frame_name`'s inverse minus this source's clock offset: seconds from the take's start.
pub fn stored_seconds(name: &str, start: f64) -> Option<f64> {
    clock::read_frame(name.strip_suffix(".jpg").unwrap_or(name)).map(|at| at - start)
}
