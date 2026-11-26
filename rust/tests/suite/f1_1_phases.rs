//! F1.1 S6 — the bar's phase shares (separation 0–10 % when asked, ingest to 30 %, understand to 100 %), as
//! plain numbers, per stage (`phase_of_stage`) and through a real walk.

use naivepost::prepare_run::{self, Phase};
use naivepost::project::{Project, Source};
use naivepost::run::Subprocesses;
use naivepost::run_stages::{self, Stage, Task};
use naivepost::runqueue::{Queue, TRACK_FRAMES, TRACK_STT};

fn source(path: &str, footage: bool, sepvoice: bool) -> Source {
    Source {
        path: path.to_string(),
        footage,
        narrator: 0,
        sepvoice,
        tracks: vec![],
        sound_off: false,
        sound_from: Vec::new(),
        group: String::new(),
        clip: false,
    }
}

fn project(rows: Vec<Source>) -> Project {
    Project {
        sources: rows,
        ..Project::default()
    }
}

fn noop_task(label: &str) -> Task {
    Task {
        label: label.to_string(),
        program: "/bin/true".to_string(),
        args: vec![],
    }
}

fn stage(name: &'static str, track: usize, kind: &'static str) -> Stage {
    Stage {
        track,
        name,
        phase: 1,
        of: 2,
        kind,
        tasks: vec![noop_task(name)],
    }
}

#[test]
fn f1_1_s6_the_bar_slices_prepare_three_ways() {
    assert_eq!(prepare_run::share(Phase::Separate, true), (0.0, 0.10));
    assert_eq!(prepare_run::share(Phase::Ingest, true), (0.10, 0.30));
    assert_eq!(prepare_run::share(Phase::Understand, true), (0.30, 1.0));
}

#[test]
fn f1_1_s6_a_run_nobody_asked_to_separate_starts_at_ingest() {
    assert_eq!(prepare_run::share(Phase::Separate, false), (0.0, 0.0));
    assert_eq!(prepare_run::share(Phase::Ingest, false), (0.10, 0.30));
    assert_eq!(prepare_run::share(Phase::Understand, false), (0.30, 1.0));

    // `Queue::phase` seeds both concurrent tracks at `base/2`, so one track a quarter through reads base + a quarter.
    let mut queue = Queue::new();
    let (base, share) = prepare_run::share(Phase::Ingest, false);
    queue.phase(base, share);
    queue.push(TRACK_STT, 4, "chunk");
    queue.take(TRACK_STT);
    queue.prog(TRACK_STT, 0.25, "transcribing lecture");
    let expected = base + 0.25 * share;
    assert!(
        (queue.fraction() - expected).abs() < f64::EPSILON,
        "ingest's slice is what the bar shows: {} vs {expected}",
        queue.fraction()
    );
    assert!(
        queue.fraction() > 0.0 && queue.fraction() <= 0.40,
        "inside ingest's slice, and nowhere near understand's: {}",
        queue.fraction()
    );
}

#[test]
fn f1_1_s6_understand_finished_is_a_full_bar() {
    let mut queue = Queue::new();
    let (base, share) = prepare_run::share(Phase::Understand, false);
    queue.phase(base, share);
    queue.done(TRACK_STT, 1.0);
    queue.done(TRACK_FRAMES, 1.0);
    assert!(
        (queue.fraction() - 1.0).abs() < f64::EPSILON,
        "the last phase's finished tracks fill the bar: {}",
        queue.fraction()
    );
}

/// The set is asserted first, so this cannot pass quietly against stage names `plan` no longer uses.
#[test]
fn f1_1_s6_the_stage_names_map_to_phases() {
    let with_split = project(vec![
        source("project:sources/lecture.mkv", true, true),
        source("project:sources/mic.wav", false, false),
    ]);
    let names: Vec<&str> = run_stages::plan(naivepost::run::Step::Prepare, &with_split)
        .iter()
        .map(|stage| stage.name)
        .collect();
    assert!(
        names.contains(&"frames") && names.contains(&"speech"),
        "ingest stages are planned for this session: {names:?}"
    );
    assert!(
        names.contains(&"separation"),
        "and 🗣 plans separation: {names:?}"
    );
    for name in names.clone() {
        assert!(
            run_stages::phase_of_stage(name).is_some(),
            "`plan` produced {name:?}, which maps to no §S6 phase -- the mapping has drifted: {names:?}"
        );
    }
    assert_eq!(
        run_stages::phase_of_stage("separation"),
        Some(Phase::Separate)
    );
    assert_eq!(run_stages::phase_of_stage("frames"), Some(Phase::Ingest));
    assert_eq!(run_stages::phase_of_stage("speech"), Some(Phase::Ingest));
    assert_eq!(
        run_stages::phase_of_stage("describe"),
        Some(Phase::Understand)
    );
    assert_eq!(run_stages::phase_of_stage("fix"), Some(Phase::Understand));
    // A stage outside Prepare's phases keeps the whole bar rather than being forced into a slice.
    assert_eq!(run_stages::phase_of_stage("align"), None);
}

#[test]
fn f1_1_s6_a_planned_run_gets_one_slice_per_stage_in_order() {
    let with_split = project(vec![
        source("project:sources/lecture.mkv", true, true),
        source("project:sources/mic.wav", false, false),
    ]);
    let stages = run_stages::plan(naivepost::run::Step::Prepare, &with_split);
    let slices = run_stages::phase_slices(&stages, prepare_run::separation_asked(&with_split));
    assert_eq!(slices.len(), stages.len());
    assert!(
        prepare_run::separation_asked(&with_split),
        "a footage row with \u{1f5e3} asks for separation"
    );
    for phase in [Phase::Separate, Phase::Ingest, Phase::Understand] {
        let (start, end) = prepare_run::share(phase, true);
        let mut at = start;
        for (stage, slice) in stages.iter().zip(&slices) {
            match run_stages::phase_of_stage(stage.name) {
                Some(found) if found == phase => {
                    assert!(
                        (slice.0 - at).abs() < 1e-9,
                        "{} starts where the one before ended: {slices:?}",
                        stage.name
                    );
                    at = slice.0 + slice.1;
                }
                Some(_) => {}
                None => panic!("{} mapped to no phase", stage.name),
            }
        }
        assert!(
            (at - end).abs() < 1e-9,
            "{phase:?} is filled to its end: {slices:?}"
        );
    }
    let plain = project(vec![source("project:sources/lecture.mkv", true, false)]);
    let plain_stages = run_stages::plan(naivepost::run::Step::Prepare, &plain);
    let plain_slices =
        run_stages::phase_slices(&plain_stages, prepare_run::separation_asked(&plain));
    assert!(
        !plain_slices.contains(&(0.0, 0.10)),
        "no separation stage means no separation slice: {plain_slices:?}"
    );
}

#[test]
fn f1_1_s6_the_walk_puts_each_stage_in_its_slice() {
    let stages = vec![
        stage("separation", TRACK_STT, "file"),
        stage("frames", TRACK_FRAMES, "frame"),
    ];
    let mut queue = Queue::new();
    let mut procs = Subprocesses::default();
    let slices = run_stages::phase_slices(&stages, true);
    // The list `drive_page` hands the walk, driven directly so the assertion is about the queue, not a window.
    let drive = run_stages::drive_walk_with_slices_for_test(
        &stages,
        &mut queue,
        || false,
        || false,
        |_| {},
        &mut procs,
        &slices,
    );
    assert_eq!(drive, naivepost::run_stages::Drive::Done { ran: 2 });
    // The last stage, frames, re-seeded the queue at ingest's base and finished inside it: ingest's end, 30 %.
    let (_, expected) = prepare_run::share(Phase::Ingest, true);
    assert!(
        (queue.fraction() - expected).abs() < 1e-9,
        "the frames stage finished inside ingest's slice: {} vs {expected}",
        queue.fraction()
    );
    assert!(
        queue.fraction() > 0.0 && queue.fraction() < 1.0,
        "a run still inside ingest does not read as finished: {}",
        queue.fraction()
    );
}

#[test]
fn f1_1_s6_the_bar_moves_forward_and_is_full_only_at_the_end() {
    let rows = |name: &'static str, track: usize, n: usize| Stage {
        track,
        name,
        phase: 1,
        of: 2,
        kind: "row",
        tasks: (0..n).map(|i| noop_task(&format!("{name} {i}"))).collect(),
    };
    let stages = vec![
        rows("frames", TRACK_FRAMES, 3),
        rows("speech", TRACK_STT, 3),
        rows("textgate", TRACK_STT, 3),
        rows("describe", TRACK_STT, 3),
        rows("fix", TRACK_FRAMES, 22),
    ];
    let slices = run_stages::phase_slices(&stages, false);
    let mut queue = Queue::new();
    let mut seen: Vec<(String, f64)> = Vec::new();
    let drive = run_stages::drive_walk_watched_for_test(
        &stages,
        &mut queue,
        |_| {},
        &slices,
        &mut |queue, _| seen.push((queue.text_and_tip().0, queue.fraction())),
    );
    assert!(
        matches!(drive, run_stages::Drive::Done { ran: 34, .. }),
        "{drive:?}"
    );
    let fractions: Vec<f64> = seen.iter().map(|(_, f)| *f).collect();
    assert!(
        fractions.windows(2).all(|pair| pair[1] + 1e-9 >= pair[0]),
        "the bar never goes back: {seen:?}"
    );
    let last_row = seen
        .iter()
        .find(|(line, _)| line.ends_with("fix 21"))
        .expect("the last fix row was named");
    assert!(
        last_row.1 < 0.99,
        "while the last row of the last stage runs the bar is not full: {last_row:?}"
    );
    assert!(
        (queue.fraction() - 1.0).abs() < 1e-9,
        "the end of the walk is a full bar: {}",
        queue.fraction()
    );
}

/// §03-shell §2: "describe 1/2: 2 of 3, describe 1" while the second of three rows runs; one row says no count.
#[test]
fn f1_1_s6_the_status_line_counts_the_rows_of_the_stage() {
    let rows = |name: &'static str, n: usize| Stage {
        track: TRACK_STT,
        name,
        phase: 1,
        of: 2,
        kind: "row",
        tasks: (0..n).map(|i| noop_task(&format!("{name} {i}"))).collect(),
    };
    let stages = vec![rows("describe", 3), rows("fix", 1)];
    let mut queue = Queue::new();
    let mut seen: Vec<String> = Vec::new();
    run_stages::drive_walk_watched_for_test(&stages, &mut queue, |_| {}, &[], &mut |queue, _| {
        seen.push(queue.text_and_tip().0)
    });
    assert!(
        seen.iter()
            .any(|line| line == "describe 1/2 \u{b7} 2/3 \u{b7} describe 1"),
        "the second of three rows says its place in the queue: {seen:?}"
    );
    assert!(
        seen.iter().any(|line| line == "fix 1/2 \u{b7} fix 0"),
        "a stage of one row says no count: {seen:?}"
    );
}
