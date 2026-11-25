//! F0.5 S2/S3 — the walk that puts a step's work on the bar and runs it under the bookkeeping.

use crate::prepare_run;
use crate::project::Project;
use crate::run::{self, Subprocesses};
use crate::runqueue::{self, Queue};
use crate::subprocess;
use std::path::Path;

pub const FFMPEG: &str = "ffmpeg";

#[derive(Debug, Clone)]
pub struct Task {
    pub label: String,
    pub program: String,
    pub args: Vec<String>,
}

impl Task {
    pub fn run_it(label: &str, program: &str, args: Vec<String>) -> Self {
        Task {
            label: label.to_string(),
            program: program.to_string(),
            args,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Stage {
    pub track: usize,
    pub name: &'static str,
    pub phase: usize,
    pub of: usize,
    pub kind: &'static str,
    pub tasks: Vec<Task>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Drive {
    Done {
        ran: usize,
    },
    /// §S3: ⏹ at a checkpoint, between tasks; not a failure.
    Stopped {
        ran: usize,
        left: usize,
    },
    Failed {
        stage: &'static str,
        error: String,
    },
}

pub fn say_outcome(drive: &Drive, mut log: impl FnMut(&str)) -> bool {
    match drive {
        Drive::Done { .. } => false,
        Drive::Stopped { ran, left } => {
            log(&format!(">>> stopped after {ran} task(s), {left} not run"));
            true
        }
        Drive::Failed { stage, error } => {
            log(&format!("!!! {stage} failed \u{2014} {error}"));
            true
        }
    }
}

pub fn plan(step: run::Step, project: &Project) -> Vec<Stage> {
    match step {
        run::Step::Prepare => {
            let mut stages = Vec::new();
            // §F1.14 first: every later time is on the session clock, so recordings are lined up by sound first.
            let sync = crate::sync_sound::stage(project);
            if !sync.tasks.is_empty() {
                stages.push(sync);
            }
            let frames = crate::frames_run::stage(project);
            if !frames.tasks.is_empty() {
                stages.push(frames);
            }
            let speech = speech_stage(project);
            if !speech.tasks.is_empty() {
                stages.push(speech);
            }
            let separation = crate::separate_run::stage(project);
            if !separation.tasks.is_empty() {
                stages.push(separation);
            }
            // §F1.6 S6: every recording judged before any is described, so two models sharing a server each load once.
            let gate = crate::text_gate::stage(project);
            if !gate.tasks.is_empty() {
                stages.push(gate);
            }
            let describe = crate::describe_call::stage(project);
            if !describe.tasks.is_empty() {
                stages.push(describe);
            }
            // §F1.8 fix after describe: §04 S6's understand phase runs describe → fix → marking.
            let fix = crate::fix_call::stage(project);
            if !fix.tasks.is_empty() {
                stages.push(fix);
            }
            let who = crate::who::stage(project);
            if !who.tasks.is_empty() {
                stages.push(who);
            }
            // §F1.17 last: nothing made before it reads the pictures it replaces.
            let smooth = crate::smooth::stage(project);
            if !smooth.tasks.is_empty() {
                stages.push(smooth);
            }
            stages
        }
        run::Step::Suggest => Vec::new(),
        run::Step::Narrate | run::Step::Produce => Vec::new(),
    }
}

pub const VISION_TASK: &str = "naivepost:vision";

/// "Dial the text model for this row": the clean-transcript job of §2, one request per block of lines.
pub const TEXT_TASK: &str = "naivepost:text";

pub const AUDIO_TASK: &str = "naivepost:audio";

fn speech_stage(project: &Project) -> Stage {
    // A clip from elsewhere is not the talk: its sound is not transcribed.
    let tasks = project
        .sources
        .iter()
        .filter(|source| !source.clip)
        .map(|source| {
            Task::run_it(
                &format!(
                    "transcribing {}",
                    crate::audio_task::source_lane(&source.path)
                ),
                AUDIO_TASK,
                vec![source.path.clone(), project.policy.language.value.clone()],
            )
        })
        .collect();
    Stage {
        track: runqueue::TRACK_STT,
        name: "speech",
        phase: 1,
        of: 2,
        kind: "chunk",
        tasks,
    }
}

pub fn phase_of_stage(name: &str) -> Option<prepare_run::Phase> {
    match name {
        "separation" => Some(prepare_run::Phase::Separate),
        "sync" | "frames" | "speech" => Some(prepare_run::Phase::Ingest),
        // Smoothing (F1.17) walks last and shares understand's slice, so the bar only moves forward into it.
        "textgate" | "describe" | "fix" | "who" | "smooth" => Some(prepare_run::Phase::Understand),
        _ => None,
    }
}

pub fn phase_slices(stages: &[Stage], separation_asked: bool) -> Vec<(f64, f64)> {
    let phases: Vec<Option<prepare_run::Phase>> = stages
        .iter()
        .map(|stage| phase_of_stage(stage.name))
        .collect();
    phases
        .iter()
        .enumerate()
        .map(|(index, phase)| {
            let Some(phase) = phase else {
                return (0.0, 1.0);
            };
            let (start, end) = prepare_run::share(*phase, separation_asked);
            let width = end - start;
            let same = phases
                .iter()
                .filter(|other| *other == &Some(*phase))
                .count()
                .max(1);
            let before = phases[..index]
                .iter()
                .filter(|other| *other == &Some(*phase))
                .count();
            let each = width / same as f64;
            (start + each * before as f64, each)
        })
        .collect()
}

static PAUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static STOPPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn mirror_switches(bar: &run::RunBar) {
    use std::sync::atomic::Ordering;
    PAUSED.store(
        bar.running.as_ref().is_some_and(|running| running.paused),
        Ordering::SeqCst,
    );
    STOPPED.store(bar.stop_flag, Ordering::SeqCst);
}

const PARK_POLL: std::time::Duration = std::time::Duration::from_millis(200);

static PARKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn park_while(paused: impl Fn() -> bool, stopped: impl Fn() -> bool) -> bool {
    use std::sync::atomic::Ordering;
    while paused() && !stopped() {
        PARKED.store(true, Ordering::SeqCst);
        std::thread::sleep(PARK_POLL);
    }
    PARKED.store(false, Ordering::SeqCst);
    !stopped()
}

pub fn park_at_checkpoint() -> bool {
    use std::sync::atomic::Ordering;
    park_while(
        || PAUSED.load(Ordering::SeqCst),
        || STOPPED.load(Ordering::SeqCst) || crate::cancel_leg::cancelled(),
    )
}

pub fn parked() -> bool {
    PARKED.load(std::sync::atomic::Ordering::SeqCst)
}

/// A self-driving step's sentence and, once it has one, its fraction of the bar.
static PROGRESS: std::sync::Mutex<Option<(String, Option<f64>)>> = std::sync::Mutex::new(None);

/// Kept until the run closes: the repaint after each worker line draws from the run queue, which such a step empties.
static SHOWN: std::sync::Mutex<Option<f64>> = std::sync::Mutex::new(None);

pub fn report_progress(status: &str, fraction: Option<f64>) {
    if let Ok(mut held) = PROGRESS.lock() {
        *held = Some((status.to_string(), fraction));
    }
    if let (Some(fraction), Ok(mut shown)) = (fraction, SHOWN.lock()) {
        *shown = Some(fraction.clamp(0.0, 1.0));
    }
}

pub fn shown_fraction() -> Option<f64> {
    SHOWN.lock().ok().and_then(|held| *held)
}

/// A run opened or closed: the bar is the queue's again until a self-driving step reports.
pub fn forget_shown() {
    if let Ok(mut held) = SHOWN.lock() {
        *held = None;
    }
}

/// The clip being encoded: sentence, share start, share size and seconds of picture ([`encoded_to`] fills it).
static ENCODING: std::sync::Mutex<Option<(String, f64, f64, f64)>> = std::sync::Mutex::new(None);

pub fn encoding(status: &str, from: f64, share: f64, seconds: f64) {
    if let Ok(mut held) = ENCODING.lock() {
        *held = Some((status.to_string(), from, share, seconds));
    }
    report_progress(status, Some(from));
}

pub fn encoding_done() {
    if let Ok(mut held) = ENCODING.lock() {
        *held = None;
    }
}

pub fn encoded_to(t: f64) {
    let held = ENCODING.lock().ok().and_then(|held| held.clone());
    if let Some((status, from, share, seconds)) = held {
        let done = if seconds > 0.0 {
            (t / seconds).clamp(0.0, 1.0)
        } else {
            0.0
        };
        report_progress(&status, Some(from + share * done));
    }
}

pub fn take_progress() -> Option<(String, Option<f64>)> {
    PROGRESS.lock().ok().and_then(|mut held| held.take())
}

static RUNNING_CHILDREN: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());

pub fn list_child(pid: u32) {
    if let Ok(mut running) = RUNNING_CHILDREN.lock() {
        running.push(pid);
    }
}

pub fn unlist_child(pid: u32) {
    if let Ok(mut running) = RUNNING_CHILDREN.lock() {
        running.retain(|listed| *listed != pid);
    }
}

pub fn take_running_children() -> Vec<u32> {
    RUNNING_CHILDREN
        .lock()
        .map(|mut held| std::mem::take(&mut *held))
        .unwrap_or_default()
}

pub fn drive_worker(
    step: run::Step,
    project: &Project,
    queue: Queue,
    on_queue: &mut dyn FnMut(&Queue, &str),
) -> Drive {
    use std::sync::atomic::Ordering;
    let stages = plan(step, project);
    if stages.is_empty() {
        return Drive::Done { ran: 0 };
    }
    // §S6: Prepare moves through the bar's slices (0–10 / 10–30 / 30–100); other steps get none.
    let slices = if step == run::Step::Prepare {
        phase_slices(&stages, prepare_run::separation_asked(project))
    } else {
        Vec::new()
    };
    let mut queue = queue;
    let mut procs = Subprocesses::default();
    walk(
        &stages,
        &mut queue,
        || PAUSED.load(Ordering::SeqCst),
        || STOPPED.load(Ordering::SeqCst),
        crate::ui::window::log_line,
        &mut procs,
        &slices,
        on_queue,
    )
}

pub fn drive_walk<FN, FS>(
    stages: &[Stage],
    queue: &mut Queue,
    paused: FN,
    stop_flag: FS,
    log: impl FnMut(&str),
    procs: &mut Subprocesses,
) -> Drive
where
    FN: Fn() -> bool,
    FS: Fn() -> bool,
{
    walk(
        stages,
        queue,
        paused,
        stop_flag,
        log,
        procs,
        &[],
        &mut |_, _| {},
    )
}

pub fn drive_walk_watched_for_test(
    stages: &[Stage],
    queue: &mut Queue,
    log: impl FnMut(&str),
    slices: &[(f64, f64)],
    on_queue: &mut dyn FnMut(&Queue, &str),
) -> Drive {
    walk(
        stages,
        queue,
        || false,
        || false,
        log,
        &mut Subprocesses::default(),
        slices,
        on_queue,
    )
}

pub fn drive_walk_with_slices_for_test<FN, FS>(
    stages: &[Stage],
    queue: &mut Queue,
    paused: FN,
    stop_flag: FS,
    log: impl FnMut(&str),
    procs: &mut Subprocesses,
    slices: &[(f64, f64)],
) -> Drive
where
    FN: Fn() -> bool,
    FS: Fn() -> bool,
{
    walk(
        stages,
        queue,
        paused,
        stop_flag,
        log,
        procs,
        slices,
        &mut |_, _| {},
    )
}

#[allow(clippy::too_many_arguments)] // the walk's whole state: stages, bar, switches, log, children, slices, hook
fn walk<FN, FS>(
    stages: &[Stage],
    queue: &mut Queue,
    paused: FN,
    stop_flag: FS,
    mut log: impl FnMut(&str),
    procs: &mut Subprocesses,
    slices: &[(f64, f64)],
    on_queue: &mut dyn FnMut(&Queue, &str),
) -> Drive
where
    FN: Fn() -> bool,
    FS: Fn() -> bool,
{
    let walked: Vec<(&Stage, Option<(f64, f64)>)> = if slices.len() == stages.len() {
        stages
            .iter()
            .zip(slices)
            .map(|(stage, &slice)| (stage, Some(slice)))
            .collect()
    } else {
        stages.iter().map(|stage| (stage, None)).collect()
    };
    let mut ran = 0usize;
    for (stage, slice) in walked {
        if let Some((base, share)) = slice {
            queue.phase(base, share);
        }
        queue.job(stage.track, stage.name, stage.phase, stage.of);
        queue.push(stage.track, stage.tasks.len(), stage.kind);
        on_queue(queue, stage.name);
        let total = stage.tasks.len();
        if total > 0 {
            log(&crate::log_shown::stage_line(
                stage.name,
                stage.phase,
                stage.of,
            ));
        }
        // A stop reports this, the tasks never reached, not a guess off the loop index.
        let mut progress = Progress::at_start(total);
        // A describe stage counts requests over the whole stage: each row's planned chunks, corrected as rows run.
        let mut planned: Vec<usize> = stage
            .tasks
            .iter()
            .map(|task| {
                if task.program == VISION_TASK {
                    crate::describe_call::planned_requests(task)
                } else {
                    0
                }
            })
            .collect();
        let mut requests_total: usize = planned.iter().sum();
        let mut requests_done = 0usize;
        let mut side_by_side_until = 0usize;
        let mut slots_asked = false;
        for (index, task) in stage.tasks.iter().enumerate() {
            if index < side_by_side_until {
                continue;
            }
            if !slots_asked && crate::rows_at_once::starts_run(stage, index) {
                slots_asked = true;
                if let Some((at_once, range)) = crate::rows_at_once::at_once_for(stage, index) {
                    side_by_side_until = range.end;
                    let rows = range.len();
                    match crate::rows_at_once::walk(
                        stage,
                        range,
                        at_once,
                        progress.done,
                        queue,
                        &paused,
                        &stop_flag,
                        &mut log,
                        on_queue,
                    ) {
                        crate::rows_at_once::Walked::Done { ran: walked } => {
                            ran += walked;
                            for _ in 0..rows {
                                progress = progress.advanced();
                            }
                        }
                        crate::rows_at_once::Walked::Stopped { ran: walked, left } => {
                            return Drive::Stopped {
                                ran: ran + walked,
                                left: left + total - side_by_side_until,
                            };
                        }
                        crate::rows_at_once::Walked::Failed(error) => {
                            return Drive::Failed {
                                stage: stage.name,
                                error,
                            };
                        }
                    }
                    continue;
                }
            }
            let label = if total > 1 {
                format!("{} of {total}, {}", index + 1, task.label)
            } else {
                task.label.clone()
            };
            on_queue(queue, stage.name);
            // §S3: ask before every task. A pause waits one poll and asks again; a stop leaves now.
            if !wait_for_go(&paused, &stop_flag) {
                return Drive::Stopped {
                    ran,
                    left: progress.left,
                };
            }
            queue.take(stage.track);
            // The status names the task now running from its first moment, not the label of the one that ended.
            queue.prog(stage.track, stage_at(stage, progress.done), &label);
            on_queue(queue, stage.name);
            if task.program == AUDIO_TASK {
                let worked = if task.args.first().map(String::as_str)
                    == Some(crate::separate_run::SEPARATE_MARK)
                {
                    crate::separate_run::run_task(task, &mut log)
                } else {
                    dial_task(task, &mut log)
                };
                if let Err(error) = worked {
                    return ended_by(&stop_flag, stage.name, error, ran, progress.left);
                }
                ran += 1;
                progress = progress.advanced();
                queue.prog(stage.track, stage_at(stage, progress.done), &label);
                continue;
            }
            if task.program == crate::who::WHO_TASK {
                if let Err(error) = crate::who::run_task(task, &mut log) {
                    return ended_by(&stop_flag, stage.name, error, ran, progress.left);
                }
                ran += 1;
                progress = progress.advanced();
                queue.prog(stage.track, stage_at(stage, progress.done), &label);
                continue;
            }
            if task.program == crate::sync_sound::SYNC_TASK {
                if let Err(error) = crate::sync_sound::run_task(task, &mut log) {
                    return ended_by(&stop_flag, stage.name, error, ran, progress.left);
                }
                ran += 1;
                progress = progress.advanced();
                queue.prog(stage.track, stage_at(stage, progress.done), &label);
                continue;
            }
            if task.program == crate::smooth::SMOOTH_TASK {
                let done = progress.done;
                let mut reached = |within: f64, words: &str| {
                    report_within(queue, on_queue, stage, &label, done, within, words);
                };
                if let Err(error) = crate::smooth::run_task(task, &mut log, &mut reached) {
                    return ended_by(&stop_flag, stage.name, error, ran, progress.left);
                }
                ran += 1;
                progress = progress.advanced();
                queue.prog(stage.track, stage_at(stage, progress.done), &label);
                continue;
            }
            if task.program == crate::frames_run::FRAMES_TASK {
                if let Err(error) = crate::frames_run::run_task(task, &mut log) {
                    return ended_by(&stop_flag, stage.name, error, ran, progress.left);
                }
                ran += 1;
                progress = progress.advanced();
                queue.prog(stage.track, stage_at(stage, progress.done), &label);
                continue;
            }
            if task.program == crate::text_gate::TEXT_GATE_TASK {
                let done = progress.done;
                let mut reached = |at: crate::text_gate::Reached| {
                    report_within(
                        queue,
                        on_queue,
                        stage,
                        &label,
                        done,
                        at.fraction(),
                        &at.words(),
                    );
                };
                if let Err(error) = crate::text_gate::run_task(task, &mut log, &mut reached) {
                    return ended_by(&stop_flag, stage.name, error, ran, progress.left);
                }
                ran += 1;
                progress = progress.advanced();
                queue.prog(stage.track, stage_at(stage, progress.done), &label);
                continue;
            }
            if task.program == VISION_TASK {
                let done = progress.done;
                let before = requests_done;
                let mut answered_here = None;
                let mut reached = |answered: usize, row_total: usize| {
                    if row_total != planned[index] {
                        requests_total = requests_total + row_total - planned[index];
                        planned[index] = row_total;
                    }
                    answered_here = Some(answered);
                    let within = if row_total > 0 {
                        answered as f64 / row_total as f64
                    } else {
                        1.0
                    };
                    let words = format!("{} of {requests_total} requests", before + answered);
                    report_within(queue, on_queue, stage, &label, done, within, &words);
                };
                let described = crate::describe_call::run_task(task, &mut log, &mut reached);
                match answered_here {
                    Some(answered) => requests_done = before + answered,
                    None => {
                        requests_total -= planned[index];
                        planned[index] = 0;
                    }
                }
                if let Err(error) = described {
                    return ended_by(&stop_flag, stage.name, error, ran, progress.left);
                }
                ran += 1;
                progress = progress.advanced();
                queue.prog(stage.track, stage_at(stage, progress.done), &label);
                continue;
            }
            // §F1.13's word list reads the files the rows above wrote and contacts no model.
            if task.program == crate::word_list::WORDS_TASK {
                if let Err(error) = crate::word_list::run_task(task, &mut log) {
                    return ended_by(&stop_flag, stage.name, error, ran, progress.left);
                }
                ran += 1;
                progress = progress.advanced();
                queue.prog(stage.track, stage_at(stage, progress.done), &label);
                continue;
            }
            if task.program == TEXT_TASK {
                if let Err(error) = crate::fix_call::run_task(task, &mut log) {
                    return ended_by(&stop_flag, stage.name, error, ran, progress.left);
                }
                ran += 1;
                progress = progress.advanced();
                queue.prog(stage.track, stage_at(stage, progress.done), &label);
                continue;
            }
            if task.program == crate::fix_session::PLACEMENT_TASK
                || task.program == crate::fix_session::SESSION_TASK
            {
                let done = progress.done;
                let mut reached = |within: f64, words: &str| {
                    report_within(queue, on_queue, stage, &label, done, within, words);
                };
                let worked = if task.program == crate::fix_session::PLACEMENT_TASK {
                    crate::fix_session::run_placement(task, &mut log)
                } else {
                    crate::fix_session::run_session(task, &mut log, &mut reached)
                };
                if let Err(error) = worked {
                    return ended_by(&stop_flag, stage.name, error, ran, progress.left);
                }
                ran += 1;
                progress = progress.advanced();
                queue.prog(stage.track, stage_at(stage, progress.done), &label);
                continue;
            }
            if let Err(why) = spawn_task(task, procs, &mut log) {
                return ended_by(&stop_flag, stage.name, why, ran, progress.left);
            }
            ran += 1;
            progress = progress.advanced();
            queue.prog(stage.track, stage_at(stage, progress.done), &label);
        }
        queue.done(stage.track, 1.0);
        on_queue(queue, stage.name);
    }
    Drive::Done { ran }
}

/// Under ⏹ the error is the stop's own doing (the dial was cancelled): stopped, not failed.
fn ended_by(
    stopped: &dyn Fn() -> bool,
    stage: &'static str,
    error: String,
    ran: usize,
    left: usize,
) -> Drive {
    if stopped() {
        Drive::Stopped { ran, left }
    } else {
        Drive::Failed { stage, error }
    }
}

pub const MERGE_ROW_SHARE: f64 = 0.75;

/// 0..1; tasks share the stage evenly, except a last marking-pass task takes [`MERGE_ROW_SHARE`].
pub fn stage_at(stage: &Stage, done: usize) -> f64 {
    let total = stage.tasks.len();
    let merges_last = stage
        .tasks
        .last()
        .is_some_and(|task| task.program == crate::fix_session::SESSION_TASK);
    if !merges_last || total < 2 {
        return position(done, total);
    }
    let before = total - 1;
    if done <= before {
        (1.0 - MERGE_ROW_SHARE) * done as f64 / before as f64
    } else {
        1.0
    }
}

pub(crate) fn report_within(
    queue: &mut Queue,
    on_queue: &mut dyn FnMut(&Queue, &str),
    stage: &Stage,
    label: &str,
    done: usize,
    within: f64,
    words: &str,
) {
    let at = stage_at(stage, done)
        + within.clamp(0.0, 1.0) * (stage_at(stage, done + 1) - stage_at(stage, done));
    queue.prog(stage.track, at, &format!("{label} -- {words}"));
    on_queue(queue, stage.name);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub left: usize,
}

impl Progress {
    pub fn at_start(total: usize) -> Self {
        Progress {
            done: 0,
            left: total,
        }
    }

    pub fn advanced(self) -> Self {
        Progress {
            done: self.done + 1,
            left: self.left.saturating_sub(1),
        }
    }
}

fn wait_for_go(paused: &impl Fn() -> bool, stop_flag: &impl Fn() -> bool) -> bool {
    loop {
        match runqueue::checkpoint(paused(), stop_flag()) {
            runqueue::Checkpoint::Ran => return true,
            runqueue::Checkpoint::Stopped => return false,
            runqueue::Checkpoint::Waited => std::thread::sleep(runqueue::CHECKPOINT_POLL),
        }
    }
}

fn position(done: usize, total: usize) -> f64 {
    if total == 0 {
        1.0
    } else {
        done as f64 / total as f64
    }
}

fn dial_task(task: &Task, log: &mut impl FnMut(&str)) -> Result<(), String> {
    let paths = crate::settings::from_environment()
        .ok_or("nowhere to keep the settings -- neither XDG_CONFIG_HOME nor HOME is set")?;
    let tree = crate::layout::Tree::new(crate::startup::open_dir()).ok();
    let source = task.args.first().cloned().unwrap_or_default();
    let lane = crate::audio_task::source_lane(&source);
    let conf = crate::settings::read(&paths).unwrap_or_default();
    let language = task.args.get(1).cloned().unwrap_or_default();
    let Some(tree) = tree else {
        return Err("no project folder to write the transcript into".to_string());
    };
    let source_path = crate::layout::resolve(tree.dir(), tree.dir(), &source);
    // A missing recording is named before ffmpeg is asked (§Failure-is-specific).
    if !source_path.exists() {
        return Err(format!(
            "{lane}: no decoded audio to transcribe -- {} is not there",
            source_path.display()
        ));
    }
    let pcm = crate::decode_audio::ensure(&tree, &lane, &source_path, &conf.ffmpeg, log)?;
    crate::wave_build::ensure(&tree, &lane, &source_path, log)?;
    // §F1.15: a row carrying another's sound is written up as silence, so later steps find its files.
    if let Some(carrier) = crate::sync_sound::same_as(&tree, &lane) {
        // F1.3 S2's start/stop path, with its own line said in place of theirs.
        let _ = pcm;
        crate::audio_task::transcribe_source(&tree, &paths, &lane, 0.0, &language, log)?;
        log(&format!(
            ">>> [{lane}] the same sound as {carrier} -- not transcribed again"
        ));
        return Ok(());
    }
    let duration = probe_duration(&conf.ffmpeg, &pcm, log)?;
    let passage =
        crate::audio_task::transcribe_source(&tree, &paths, &lane, duration, &language, log)?;
    for line in &passage.logs {
        log(line);
    }
    Ok(())
}

pub fn probe_duration(
    configured_ffmpeg: &str,
    path: &Path,
    log: &mut impl FnMut(&str),
) -> Result<f64, String> {
    let ffprobe = crate::services::ffprobe_for(configured_ffmpeg, "ffprobe");
    let shown = [
        "-show_entries",
        "format=duration",
        "-of",
        "default=nw=1:nk=1",
        &path.display().to_string(),
    ];
    let out = subprocess::run(&ffprobe, &shown, |line| log(line))?
        .trim()
        .parse::<f64>()
        .map_err(|_| format!("{}: ffprobe answered no duration", path.display()))?;
    Ok(out)
}

/// The pid is registered so ⏹ can reach it; the command is logged first, and a failure carries it and its tail.
pub fn spawn_task(
    task: &Task,
    procs: &mut Subprocesses,
    log: &mut impl FnMut(&str),
) -> Result<(), String> {
    let owned: Vec<&str> = task.args.iter().map(String::as_str).collect();
    log(&subprocess::log_line(&task.program, &owned));
    let child = subprocess::spawn_piped(&task.program, &owned)
        .map_err(|err| format!("{} failed: {err}", subprocess::shown(&task.program, &owned)))?;
    let pid = child.id();
    procs.register(pid);
    list_child(pid);
    let out = child.wait_with_output();
    unlist_child(pid);
    let out = out.map_err(|err| subprocess::failure(&task.program, &owned, &err.to_string()))?;
    if out.status.success() {
        return Ok(());
    }
    let mut combined = String::from_utf8_lossy(&out.stdout).into_owned();
    combined.push_str(&String::from_utf8_lossy(&out.stderr));
    Err(subprocess::failure(&task.program, &owned, &combined))
}

pub const BEFORE_JOB: &str = "prepare";
pub const BEFORE_POLICY: &str = "reading the User Context";
pub const BEFORE_AUDIO: &str = "asking the audio server";
pub const BEFORE_PLAN: &str = "planning the stages";
