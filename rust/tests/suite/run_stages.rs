//! F0.5 S2/S3 walked (spec/03-shell.md F0.5) — `naivepost::run_stages` drives real `/bin/sh -c` tasks through
//! `qJob → qPush → (checkpoint → qTake → run → prog)* → qDone`, with the checkpoint between subprocesses.

use std::time::{Duration, Instant};

use naivepost::project::Project;
use naivepost::run::{self, RunBar, Subprocesses};
use naivepost::run_stages::{self, Stage, Task};
use naivepost::runqueue::{Queue, CHECKPOINT_POLL, TRACK_FRAMES, TRACK_STT};

/// Each task writes its own marker file, so whether it ran is answered by the filesystem.
fn marker_task(dir: &std::path::Path, name: &str) -> Task {
    let stamp = dir.join(format!("{name}.ran"));
    Task {
        label: format!("task {name}"),
        program: "/bin/sh".to_string(),
        args: vec!["-c".to_string(), format!("touch {}", stamp.display())],
    }
}

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("naivepost-f05-walk-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch folder");
    dir
}

#[test]
fn f0_5_s2_drive_runs_job_push_take_prog_done_in_that_order() {
    let dir = scratch("order");
    let stages = vec![Stage {
        track: TRACK_STT,
        name: "speech",
        phase: 1,
        of: 2,
        kind: "chunk",
        tasks: vec![marker_task(&dir, "one"), marker_task(&dir, "two")],
    }];
    let mut queue = Queue::new();
    let mut procs = Subprocesses::default();
    let drive = run_stages::drive_walk(&stages, &mut queue, || false, || false, |_| {}, &mut procs);
    assert_eq!(drive, run_stages::Drive::Done { ran: 2 });
    assert!(dir.join("one.ran").exists(), "the first task spawned");
    assert!(dir.join("two.ran").exists(), "the second task spawned");
    let track = queue.track(TRACK_STT);
    assert_eq!(track.job, "speech", "qJob named the stage");
    assert_eq!(track.queued, 2, "qPush put both tasks on the track");
    assert_eq!(track.taken, 2, "every task was taken, none skipped");
    assert!(track.done_job, "qDone closed the track");
    assert_eq!(
        queue.fraction(),
        1.0,
        "a finished stage fills its half of the bar"
    );
}

#[test]
fn f0_5_s3_checkpoint_is_asked_between_every_task() {
    let dir = scratch("stop");
    let tasks = vec![
        marker_task(&dir, "a"),
        marker_task(&dir, "b"),
        marker_task(&dir, "c"),
    ];
    let stages = vec![Stage {
        track: TRACK_STT,
        name: "speech",
        phase: 1,
        of: 1,
        kind: "chunk",
        tasks,
    }];
    let seen = std::rc::Rc::new(std::cell::Cell::new(0usize));
    let probe = dir.clone();
    let counting = seen.clone();
    let stopping = move || {
        if probe.join("a.ran").exists() {
            counting.set(counting.get() + 1);
            return true;
        }
        false
    };
    let mut queue = Queue::new();
    let mut procs = Subprocesses::default();
    let drive = run_stages::drive_walk(&stages, &mut queue, || false, stopping, |_| {}, &mut procs);
    match drive {
        run_stages::Drive::Stopped { ran, left } => {
            assert_eq!(
                ran, 1,
                "only the task that started before the stop got done"
            );
            assert_eq!(left, 2, "the two later tasks were never begun");
        }
        other => panic!("a stop between tasks must end the walk, got {other:?}"),
    }
    assert!(!dir.join("b.ran").exists(), "nothing after the stop ran");
    assert!(!dir.join("c.ran").exists(), "nothing after the stop ran");
    assert!(seen.get() >= 1, "the checkpoint was re-asked between tasks");
    let track = queue.track(TRACK_STT);
    assert_eq!(track.taken, 1, "only what ran was taken");
}

/// S3: a pause costs one poll each time and then lets the run go on — neither a block nor a spin.
#[test]
fn f0_5_s3_a_pause_polls_and_then_runs() {
    let dir = scratch("pause");
    let stages = vec![Stage {
        track: TRACK_STT,
        name: "speech",
        phase: 1,
        of: 1,
        kind: "chunk",
        tasks: vec![marker_task(&dir, "paused-then-run")],
    }];
    let polls = std::cell::Cell::new(0usize);
    let paused = move || {
        polls.set(polls.get() + 1);
        polls.get() <= 2
    };
    let mut queue = Queue::new();
    let mut procs = Subprocesses::default();
    let started = Instant::now();
    let drive = run_stages::drive_walk(&stages, &mut queue, paused, || false, |_| {}, &mut procs);
    let waited = started.elapsed();
    assert_eq!(drive, run_stages::Drive::Done { ran: 1 });
    assert!(
        waited >= CHECKPOINT_POLL,
        "a parked run waited at least one 200 ms poll, it waited {waited:?}"
    );
    assert!(
        waited < Duration::from_secs(5),
        "and it did not hang: {waited:?}"
    );
    assert!(
        dir.join("paused-then-run.ran").exists(),
        "the task ran once released"
    );
}

#[test]
fn f0_5_s4_a_failed_task_names_its_program_and_is_not_a_mystery() {
    let stages = vec![Stage {
        track: TRACK_STT,
        name: "speech",
        phase: 1,
        of: 1,
        kind: "chunk",
        tasks: vec![Task::run_it(
            "recognising",
            "definitely-not-installed-ffmpeg",
            vec!["-i".to_string(), "take.wav".to_string()],
        )],
    }];
    let mut queue = Queue::new();
    let mut procs = Subprocesses::default();
    let drive = run_stages::drive_walk(&stages, &mut queue, || false, || false, |_| {}, &mut procs);
    match drive {
        run_stages::Drive::Failed { stage, error } => {
            assert_eq!(stage, "speech", "the failing stage is named");
            assert!(
                error.contains("definitely-not-installed-ffmpeg"),
                "the error names the program that would not start: {error}"
            );
        }
        other => panic!("a missing program must fail the walk, got {other:?}"),
    }
}

/// An empty session plans no work; a session with recordings plans tasks from the real argv builders.
#[test]
fn f0_5_s2_the_plan_comes_from_the_project_through_the_real_argv_builders() {
    let empty = Project::default();
    assert!(
        run_stages::plan(run::Step::Prepare, &empty).is_empty(),
        "an empty session has no work to put on the bar"
    );

    let mut project = Project::default();
    project.sources.push(naivepost::project::Source {
        path: "sources/recording.mkv".to_string(),
        footage: true,
        narrator: 1,
        sepvoice: false,
        tracks: vec![],
        sound_off: false,
        sound_from: Vec::new(),
        group: String::new(),
        clip: false,
    });
    project.sources.push(naivepost::project::Source {
        path: "sources/talk.wav".to_string(),
        footage: false,
        narrator: 2,
        sepvoice: false,
        tracks: vec![],
        sound_off: false,
        sound_from: Vec::new(),
        group: String::new(),
        clip: false,
    });
    let stages = run_stages::plan(run::Step::Prepare, &project);
    assert_eq!(stages[0].name, "sync", "lining up comes first");
    assert_eq!(stages[0].tasks[0].program, naivepost::sync_sound::SYNC_TASK);
    let stages = &stages[1..];
    // §04 S6's order: ingest first, then the stages that read what it wrote: text gate and describe, then fix.
    assert_eq!(
        stages.len(),
        5,
        "frames, speech, textgate, describe, fix: one stage each"
    );
    let names: Vec<&str> = stages.iter().map(|stage| stage.name).collect();
    assert_eq!(names[2..4], ["textgate", "describe"], "{names:?}");
    assert_eq!(
        stages[2].tasks[0].program,
        naivepost::text_gate::TEXT_GATE_TASK,
        "the gate is planned without a decision model"
    );
    assert_eq!(
        stages[0].track, TRACK_FRAMES,
        "frames ride their own half of the bar"
    );
    assert_eq!(stages[1].track, TRACK_STT, "speech rides the other half");
    // The frames row is a dial of `frames_run`, not one spawned command: the sweep's scores have to be read.
    assert_eq!(
        stages[0].tasks[0].program,
        naivepost::frames_run::FRAMES_TASK,
        "the frames pass is a dial of frames_run, not a spawned cut"
    );
    let sweep = naivepost::frames::scene_pass_plan().join(" ");
    assert!(
        sweep.contains("fps=4") && sweep.contains("scdet"),
        "the planned sweep is the scene detector: {sweep}"
    );
    assert_eq!(
        stages[1].tasks[0].program,
        run_stages::AUDIO_TASK,
        "speech is a dial of audio.cpp, not a spawned cut"
    );
    let heard: Vec<&str> = stages[1]
        .tasks
        .iter()
        .map(|task| task.args[0].as_str())
        .collect();
    assert_eq!(
        heard,
        ["sources/recording.mkv", "sources/talk.wav"],
        "F1.3 S0: the video is heard as well as the microphone"
    );
    // §F1.8's session rows bracket the fix requests: placement first, merge last, both dials of `fix_session`.
    let fix_programs: Vec<&str> = stages[4]
        .tasks
        .iter()
        .map(|task| task.program.as_str())
        .collect();
    assert_eq!(
        fix_programs.first().copied(),
        Some(naivepost::fix_session::PLACEMENT_TASK),
        "the fix stage opens with S1's placement row: {fix_programs:?}"
    );
    assert_eq!(
        fix_programs.get(1).copied(),
        Some(run_stages::TEXT_TASK),
        "the fix rows are a chat dial, named by their own program: {fix_programs:?}"
    );
    assert_eq!(
        fix_programs.last().copied(),
        Some(naivepost::fix_session::SESSION_TASK),
        "the fix stage closes with S5-S7's merge row: {fix_programs:?}"
    );
    // The row carries only the recording and the language; where chunks are cut is the door's own plan (§F1.3).
    assert_eq!(
        stages[1].tasks[1].args,
        vec![
            "sources/talk.wav".to_string(),
            project.policy.language.value.clone()
        ],
        "the speech row names its source and the session language"
    );
    // Narrate and Produce drive their own queues, so they would not be counted twice onto the bar.
    assert!(run_stages::plan(run::Step::Narrate, &project).is_empty());
    assert!(run_stages::plan(run::Step::Produce, &project).is_empty());
}

/// `drive_worker` reads the run's flags at each checkpoint (mirrored off the bar), not once at start.
#[test]
fn f0_5_s3_drive_worker_reads_the_run_flags_at_each_checkpoint() {
    let mut project = Project::default();
    project.sources.push(naivepost::project::Source {
        path: "sources/talk.wav".to_string(),
        footage: false,
        narrator: 1,
        sepvoice: false,
        tracks: vec![],
        sound_off: false,
        sound_from: Vec::new(),
        group: String::new(),
        clip: false,
    });
    let mut bar = RunBar::default();
    run_stages::mirror_switches(&bar);
    // No stop up: the walk fails at the first row it cannot do (no decoded audio to ask audio.cpp about).
    let mut stages_seen: Vec<String> = Vec::new();
    let drive = run_stages::drive_worker(
        run::Step::Prepare,
        &project,
        Queue::new(),
        &mut |_, stage| stages_seen.push(stage.to_string()),
    );
    assert!(
        !stages_seen.is_empty(),
        "the walk shows the window its queue and stage as it goes"
    );
    match drive {
        run_stages::Drive::Failed { stage, error } => {
            assert!(
                matches!(stage, "frames" | "speech"),
                "a real stage failed: {stage}"
            );
            assert!(
                error.contains("no decoded audio") || error.contains("ffmpeg"),
                "it named why the row could not run: {error}"
            );
        }
        other => panic!("with nothing to transcribe the walk must report that, got {other:?}"),
    }
    bar.stop_flag = true;
    run_stages::mirror_switches(&bar);
    let stopped =
        run_stages::drive_worker(run::Step::Prepare, &project, Queue::new(), &mut |_, _| {});
    bar.stop_flag = false;
    run_stages::mirror_switches(&bar);
    match stopped {
        run_stages::Drive::Stopped { ran, .. } => {
            assert_eq!(ran, 0, "a stopped run starts nothing")
        }
        other => panic!("⏹ up must stop the walk, got {other:?}"),
    }
}

/// F1.3 S0: a project of videos alone is transcribed, one speech row per video.
#[test]
fn f1_3_s0_every_source_is_heard_a_videos_own_sound_too() {
    let mut project = Project::default();
    for name in ["a.mkv", "b.mkv"] {
        project.sources.push(naivepost::project::Source {
            path: format!("sources/{name}"),
            footage: true,
            ..Default::default()
        });
    }
    let stages = run_stages::plan(run::Step::Prepare, &project);
    let speech = stages
        .iter()
        .find(|stage| stage.name == "speech")
        .expect("a speech stage for a project of videos");
    let heard: Vec<&str> = speech
        .tasks
        .iter()
        .map(|task| task.args[0].as_str())
        .collect();
    assert_eq!(heard, ["sources/a.mkv", "sources/b.mkv"]);
}

/// ⏹ cancels the dial on the wire and the row errors: the run says stopped, not FAILED.
#[test]
fn a_row_that_errors_under_stop_is_a_stop_not_a_failure() {
    let stage = |program: &str| Stage {
        track: naivepost::runqueue::TRACK_DESCRIBE,
        name: "describe",
        phase: 1,
        of: 1,
        kind: "chunk",
        tasks: vec![Task {
            label: "row".to_string(),
            program: program.to_string(),
            args: Vec::new(),
        }],
    };
    let asked = std::cell::Cell::new(0);
    let drive = naivepost::run_stages::drive_walk(
        &[stage("/no/such/program")],
        &mut naivepost::runqueue::Queue::new(),
        || false,
        || {
            asked.set(asked.get() + 1);
            asked.get() > 1
        },
        |_| {},
        &mut Subprocesses::default(),
    );
    assert!(
        matches!(
            drive,
            naivepost::run_stages::Drive::Stopped { ran: 0, left: 1 }
        ),
        "{drive:?}"
    );
    let drive = naivepost::run_stages::drive_walk(
        &[stage("/no/such/program")],
        &mut naivepost::runqueue::Queue::new(),
        || false,
        || false,
        |_| {},
        &mut Subprocesses::default(),
    );
    assert!(
        matches!(drive, naivepost::run_stages::Drive::Failed { .. }),
        "{drive:?}"
    );
}
