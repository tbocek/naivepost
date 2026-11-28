//! §F1.6's media legs: probe, scene sweep and extraction for [`crate::frames`]' rules, run as a dial (one row is
//! many ffmpeg calls whose output must be read).

use std::path::Path;

use crate::layout::Tree;
use crate::project::Project;
use crate::settings::{self, Paths};
use crate::{frames, layout, requests, run_stages, subprocess};

pub const FRAMES_TASK: &str = "naivepost:frames";

/// One row per video; the index rides along because a frame's name is its second on the file's clock (§F1.6 S4).
pub fn stage(project: &Project) -> run_stages::Stage {
    let tasks = project
        .sources
        .iter()
        .enumerate()
        .filter(|(_, source)| source.footage)
        .map(|(index, source)| {
            run_stages::Task::run_it(
                &format!("framing {}", crate::audio_task::source_lane(&source.path)),
                FRAMES_TASK,
                vec![source.path.clone(), index.to_string()],
            )
        })
        .collect();
    run_stages::Stage {
        track: crate::runqueue::TRACK_FRAMES,
        name: "frames",
        phase: 1,
        of: 2,
        kind: "frame",
        tasks,
    }
}

/// A row naming no source, or whose video is gone, stops naming the missing file.
pub fn run_task(task: &crate::run_stages::Task, log: &mut impl FnMut(&str)) -> Result<(), String> {
    let paths = settings::from_environment()
        .ok_or("nowhere to keep the settings -- neither XDG_CONFIG_HOME nor HOME is set")?;
    let session = crate::startup::open_dir();
    let tree = Tree::new(&session)
        .map_err(|_| format!("{}: not a project folder to frame into", session.display()))?;
    let source = task
        .args
        .first()
        .cloned()
        .ok_or("the frames row names no source")?;
    let index: usize = task
        .args
        .get(1)
        .and_then(|text| text.parse().ok())
        .ok_or("the frames row names no place on the session clock")?;
    let lane = crate::audio_task::source_lane(&source);
    let source_path = layout::resolve(tree.dir(), tree.dir(), &source);
    if !source_path.exists() {
        return Err(format!(
            "{lane}: no video to frame -- {} is not there",
            source_path.display()
        ));
    }
    stage_pass(&tree, &paths, &lane, &source_path, index, log)?;
    Ok(())
}

pub fn stage_pass(
    tree: &Tree,
    paths: &Paths,
    lane: &str,
    source_path: &Path,
    index: usize,
    log: &mut impl FnMut(&str),
) -> Result<frames::Outcome, String> {
    let conf = settings::read(paths).unwrap_or_default();
    let ffmpeg = crate::separate_media::program(&conf.ffmpeg);
    let duration = run_stages::probe_duration(&conf.ffmpeg, source_path, log)?;
    let start = clock_start(tree, index);
    let cpus = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);

    // S7: the held pictures, on their own file so a project extracted before the scan gets it too.
    scan_holds(tree, &ffmpeg, lane, source_path, duration, log)?;

    // S1 first: a matching marker owes one sentence and no processes, not even the sweep.
    if frames::marker_matches(
        requests::read_frames_marker(tree, lane)?,
        frames::GRID,
        frames::SCENE_THRESHOLD,
    ) {
        // Already extracted: nothing to say.
        let renamed = rename_session_named(tree, lane, session_zero(tree))?;
        if renamed > 0 {
            log(&format!(
                ">>> [{lane}] {renamed} frame(s) renamed from session seconds to the recording's own date and time"
            ));
        }
        let moved = follow_start(tree, lane, start)?;
        if moved > 0 {
            log(&format!(
                ">>> [{lane}] {moved} frame(s) renamed to where the recording starts now"
            ));
        }
        return Ok(frames::Outcome {
            skipped: true,
            ..Default::default()
        });
    }
    // Counted as handed over, so `frames::progress_log`'s line prints before the ffmpeg calls it stands for.
    let next_chunk = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(1));
    let chunk_total = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(1));

    // S2 over the whole video: `metadata=print:file=-` puts every frame's score on stdout; `-f null` drops the pixels.
    let mut sweep: Vec<String> = vec!["-i".to_string(), source_path.display().to_string()];
    sweep.extend(frames::scene_pass_plan());
    let owned: Vec<&str> = sweep.iter().map(String::as_str).collect();
    let scores = subprocess::run(&ffmpeg, &owned, &mut *log)?;
    // The grid runs to the last picture the sweep saw, not to the end of the sound.
    let duration = frames::picture_end(duration, &frames::parse_scores(&scores));
    let changes_for_count = frames::scene_changes(
        &frames::parse_scores(&scores),
        frames::SCENE_THRESHOLD,
        frames::SCENE_MIN_GAP,
    );
    let planned = frames::frame_seconds(
        &changes_for_count
            .iter()
            .map(|change| change.time)
            .collect::<Vec<_>>(),
        duration,
        frames::GRID,
    );
    chunk_total.store(
        frames::chunks(
            &(0..planned.len()).collect::<Vec<_>>(),
            frames::workers(cpus, planned.len()),
        )
        .len()
        .max(1),
        std::sync::atomic::Ordering::SeqCst,
    );

    let dir = tree.frames_dir(lane);
    let input = source_path.display().to_string();
    let outcome = frames::run(
        tree,
        lane,
        lane,
        duration,
        start,
        frames::SCENE_THRESHOLD,
        frames::GRID,
        cpus,
        &scores,
        |seconds| {
            let step = frames::progress_log(
                next_chunk.fetch_add(1, std::sync::atomic::Ordering::SeqCst),
                chunk_total.load(std::sync::atomic::Ordering::SeqCst),
            );
            extract_chunk(
                &ffmpeg, &input, lane, seconds, &dir, start, duration, cpus, &step, log,
            )
        },
    )?;
    for line in &outcome.logs {
        log(line);
    }
    Ok(outcome)
}

/// Over the whole session (leaving one file out slides every other); unreadable or past the end starts at zero.
fn clock_start(tree: &Tree, index: usize) -> f64 {
    let Ok(project) = crate::project::load(tree.dir()) else {
        return 0.0;
    };
    let clock = crate::group_time::clock(&project);
    if index >= project.sources.len() {
        return clock.zero;
    }
    clock.zero + clock.offset(index)
}

/// The earliest recording's stamp; 0 when unreadable or unstamped.
pub fn session_zero(tree: &Tree) -> f64 {
    let Ok(project) = crate::project::load(tree.dir()) else {
        return 0.0;
    };
    crate::group_time::clock(&project).zero
}

/// Renames an old extraction's 1970-dated frames (and scaled copies) to real instants; answers how many.
fn rename_session_named(tree: &Tree, lane: &str, zero: f64) -> Result<usize, String> {
    if zero < crate::clock::SESSION_NAMED_BEFORE {
        return Ok(0);
    }
    let mut renamed = 0usize;
    for (dir, shift) in [
        (tree.frames_dir(lane), zero),
        (tree.llm_frames_dir(lane), f64::NAN),
    ] {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let shift = if shift.is_nan() {
            crate::describe_scale::name_base(tree, lane)
        } else {
            shift
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(stem) = name.strip_suffix(".jpg") else {
                continue;
            };
            let Some(at) = crate::clock::read_frame(stem) else {
                continue;
            };
            if at >= crate::clock::SESSION_NAMED_BEFORE {
                continue;
            }
            let to = dir.join(format!("{}.jpg", crate::clock::frame_name(at + shift)));
            std::fs::rename(entry.path(), &to)
                .map_err(|why| format!("{}: {why}", entry.path().display()))?;
            renamed += 1;
        }
    }
    Ok(renamed)
}

/// A recording that moved on the session clock (its group was given a time, 03 §4 "Starts at") takes its pictures
/// along: frames are named by their instant, the first by the recording's start, so the stored frames and their
/// scaled copies are named again by how far that first one stands from `start`. Answers how many.
pub fn follow_start(tree: &Tree, lane: &str, start: f64) -> Result<usize, String> {
    let stamped = |dir: &Path| -> Vec<(f64, std::path::PathBuf)> {
        let mut out: Vec<(f64, std::path::PathBuf)> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let at = crate::clock::read_frame(name.strip_suffix(".jpg")?)?;
                Some((at, entry.path()))
            })
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    };
    let Some(first) = stamped(&tree.frames_dir(lane)).first().map(|(at, _)| *at) else {
        return Ok(0);
    };
    let moved = start - first;
    if moved.abs() < 0.0005 {
        return Ok(0);
    }
    let mut renamed = 0usize;
    for dir in [tree.frames_dir(lane), tree.llm_frames_dir(lane)] {
        let mut files = stamped(&dir);
        // Moving later, the last name goes first, so no file is renamed onto one still waiting its turn.
        if moved > 0.0 {
            files.reverse();
        }
        for (at, path) in files {
            let to = dir.join(format!("{}.jpg", crate::clock::frame_name(at + moved)));
            std::fs::rename(&path, &to).map_err(|why| format!("{}: {why}", path.display()))?;
            renamed += 1;
        }
    }
    Ok(renamed)
}

/// Scoped threads bounded by the worker count, each collecting its own lines, appended in order after the join.
#[allow(clippy::too_many_arguments)]
fn extract_chunk(
    ffmpeg: &str,
    input: &str,
    lane: &str,
    seconds: &[f64],
    dir: &Path,
    start: f64,
    end: f64,
    cpus: usize,
    chunk_step: &str,
    log: &mut impl FnMut(&str),
) -> Result<usize, String> {
    if seconds.is_empty() {
        return Ok(0);
    }
    std::fs::create_dir_all(dir).map_err(|why| format!("{}: {why}", dir.display()))?;
    let plans = frames::extract_plan(input, seconds, dir, start);
    // The same clamp inside a chunk keeps a two-frame chunk from spawning twenty threads.
    let threads =
        frames::workers(cpus, seconds.len().max(frames::TINY_JOB_FRAMES + 1)).min(plans.len());
    let mut written = 0usize;
    let mut notes: Vec<String> = Vec::new();
    log(chunk_step);
    // The file's existence afterwards is the only proof the frame exists.
    let expected: Vec<String> = plans
        .iter()
        .map(|plan| plan.last().cloned().unwrap_or_default())
        .collect();
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        let pairs: Vec<(&Vec<String>, &String)> = plans.iter().zip(expected.iter()).collect();
        let share = pairs.chunks(pairs.len().div_ceil(threads.max(1)));
        for group in share {
            let ffmpeg = ffmpeg.to_string();
            let lane_name = lane.to_string();
            let group: Vec<(&Vec<String>, String)> = group
                .iter()
                .map(|(plan, out)| (*plan, (*out).clone()))
                .collect();
            handles.push(scope.spawn(move || {
                let mut lines: Vec<String> = Vec::new();
                let mut count = 0usize;
                let mut failure: Option<String> = None;
                for (plan, out) in group {
                    let owned: Vec<&str> = plan.iter().map(String::as_str).collect();
                    match subprocess::run(&ffmpeg, &owned, |line| lines.push(line.to_string())) {
                        Ok(_) => {
                            // A command that exits 0 having written nothing is a failure.
                            if Path::new(&out).exists() {
                                count += 1;
                            } else if near_the_end(plan, end) {
                                // Past the last picture by under a second: said, not failed.
                                lines.push(format!(
                                    ">>> [{lane_name}] no picture at the very end ({}) -- skipped",
                                    Path::new(&out)
                                        .file_name()
                                        .map(|name| name.to_string_lossy().to_string())
                                        .unwrap_or_default()
                                ));
                            } else {
                                failure = Some(format!("{out}: ffmpeg wrote no frame"));
                                break;
                            }
                        }
                        Err(_) if near_the_end(plan, end) => {
                            lines.push(format!(
                                ">>> [{lane_name}] no picture at the very end -- skipped"
                            ));
                        }
                        Err(why) => {
                            failure = Some(why);
                            break;
                        }
                    }
                }
                (count, lines, failure)
            }));
        }
        for handle in handles {
            let (count, lines, failure) = handle
                .join()
                .map_err(|_| "a frame extraction thread panicked".to_string())?;
            notes.extend(lines);
            if let Some(why) = failure {
                return Err(why);
            }
            written += count;
        }
        Ok::<(), String>(())
    })?;
    for note in &notes {
        log(note);
    }
    Ok(written)
}

/// Within the last second of the take: the only place a missing picture is the video's short end.
fn near_the_end(plan: &[String], end: f64) -> bool {
    plan.iter()
        .position(|arg| arg == "-ss")
        .and_then(|at| plan.get(at + 1))
        .and_then(|second| second.parse::<f64>().ok())
        .is_some_and(|second| second + 1.0 >= end)
}

/// 04 F1.6 S7: visible freezes into `holds.tsv`, said when it stutters; a current file is read, not made again.
pub fn scan_holds(
    tree: &Tree,
    ffmpeg: &str,
    lane: &str,
    source_path: &Path,
    duration: f64,
    log: &mut impl FnMut(&str),
) -> Result<Vec<crate::holds::Hold>, String> {
    let file = tree.frames_dir(lane).join(HOLDS_FILE);
    let modified = |path: &Path| {
        std::fs::metadata(path)
            .and_then(|meta| meta.modified())
            .ok()
    };
    let fresh = match (modified(&file), modified(source_path)) {
        (Some(made), Some(recorded)) => made >= recorded,
        _ => false,
    };
    let kept = if fresh {
        std::fs::read_to_string(&file).ok()
    } else {
        None
    };
    let holds = if let Some(text) = kept.filter(|text| crate::holds::tsv_is_current(text)) {
        crate::holds::parse_tsv(&text)
    } else {
        let mut plan: Vec<String> = vec!["-i".to_string(), source_path.display().to_string()];
        plan.extend(crate::holds::scan_plan());
        let owned: Vec<&str> = plan.iter().map(String::as_str).collect();
        let out = subprocess::run(ffmpeg, &owned, &mut *log)?;
        let holds = crate::holds::holds(&crate::holds::parse_scan(&out));
        std::fs::create_dir_all(tree.frames_dir(lane))
            .map_err(|why| format!("{}: {why}", file.display()))?;
        std::fs::write(&file, crate::holds::tsv(&holds))
            .map_err(|why| format!("{}: {why}", file.display()))?;
        holds
    };
    if crate::holds::stutters(&holds, duration) {
        log(&crate::holds::stutter_log(lane, &holds, duration));
    }
    Ok(holds)
}

pub const HOLDS_FILE: &str = "holds.tsv";
