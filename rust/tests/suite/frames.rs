//! F1.6 Frames per video (04-prepare): which seconds become frames, what each ffmpeg command asks for, the split
//! across workers and the files on disk — never that ffmpeg ran (00 §5).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::common;
use common::temp_dir_created as temp_dir;
use naivepost::clock::{self, read_frame};
use naivepost::frames::{self, GRID, SCENE_MIN_GAP, SCENE_THRESHOLD, TINY_JOB_FRAMES, WORKERS_MAX};
use naivepost::layout::Tree;
use naivepost::requests;

const SOURCE: &str = "mic.wav";
const BASE: &str = "mic";

fn project(tag: &str) -> (PathBuf, Tree) {
    let root = temp_dir(tag);
    let dir = root.join("talk.naivepost");
    fs::create_dir_all(&dir).unwrap();
    let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
    fs::create_dir_all(tree.frames_dir(SOURCE)).unwrap();
    (root, tree)
}

/// ffmpeg's `metadata=print` log for a short clip: four frames a second, one animated slide change around 1.0 s.
fn scene_log() -> String {
    [
        "frame:0    pts:0       pts_time:0",
        "lavfi.scd.score=0.118",
        "frame:1    pts:400     pts_time:0.25",
        "lavfi.scd.score=0.104",
        // The transition: three frames over the threshold within half a second, merging into one change.
        "frame:4    pts:1600    pts_time:1.0",
        "streamindex:0   streamid:N/A",
        "tag:lavfi.scd.score=58.310",
        "frame:5    pts:2000    pts_time:1.25",
        "tag:lavfi.scd.score=41.200",
        "frame:6    pts:2400    pts_time:1.4",
        "tag:lavfi.scd.score=12.900",
        // Exactly on the threshold is not over it, so this is not a change.
        "frame:8    pts:3200    pts_time:2.0",
        "tag:lavfi.scd.score=1.0",
        "frame:9    pts:3600    pts_time:2.25",
        "tag:lavfi.scd.score=0.090",
        // A change later than the merge gap from the first one is its own scene.
        "frame:20   pts:8000    pts_time:5.0",
        "tag:lavfi.scd.score=77.400",
    ]
    .join("\n")
}

/// The extraction seam: records every chunk handed over, and in `mid_run` whether the marker existed yet.
#[derive(Clone, Default)]
struct Extract {
    chunks: Arc<Mutex<Vec<Vec<f64>>>>,
    mid_run: Arc<Mutex<Vec<bool>>>,
    marker: PathBuf,
    fail_from: Option<usize>,
}

impl Extract {
    fn new(marker: PathBuf) -> Self {
        Self {
            marker,
            ..Default::default()
        }
    }

    /// Fail this chunk (counting from one) with ffmpeg's own words.
    fn failing(mut self, chunk: usize) -> Self {
        self.fail_from = Some(chunk);
        self
    }

    fn calls(&self) -> Vec<Vec<f64>> {
        self.chunks.lock().unwrap().clone()
    }

    fn seconds(&self) -> Vec<f64> {
        self.calls().into_iter().flatten().collect()
    }

    fn mid_run(&self) -> Vec<bool> {
        self.mid_run.lock().unwrap().clone()
    }

    fn run(&mut self, at: &[f64]) -> Result<usize, String> {
        let index = {
            let mut chunks = self.chunks.lock().unwrap();
            chunks.push(at.to_vec());
            chunks.len()
        };
        self.mid_run.lock().unwrap().push(self.marker.is_file());
        if self.fail_from == Some(index) {
            return Err("ffmpeg exited 1".into());
        }
        Ok(at.len())
    }
}

#[test]
fn f1_6_s1_a_marker_matching_grid_and_threshold_skips_the_pass() {
    // P.eng.frameGridSeconds and P.machine.sceneThreshold, both exactly.
    assert!(frames::marker_matches(
        Some((GRID, SCENE_THRESHOLD)),
        GRID,
        SCENE_THRESHOLD
    ));
    assert!(
        !frames::marker_matches(None, GRID, SCENE_THRESHOLD),
        "no marker, no skip"
    );
    assert!(!frames::marker_matches(
        Some((0.5, SCENE_THRESHOLD)),
        GRID,
        SCENE_THRESHOLD
    ));
    // Another threshold re-runs the scene pass: those frames miss the changes this one would find.
    assert!(!frames::marker_matches(
        Some((GRID, 2.0)),
        GRID,
        SCENE_THRESHOLD
    ));
}

#[test]
fn f1_6_s1_a_skip_rewrites_nothing() {
    let (_root, tree) = project("s1-skip");
    requests::write_frames_marker(&tree, SOURCE, GRID, SCENE_THRESHOLD).unwrap();
    requests::write_scenes(
        &tree,
        SOURCE,
        &[requests::SceneChange {
            time: 9.0,
            score: 9.0,
        }],
    )
    .unwrap();
    let before = fs::read_to_string(tree.frames_marker(SOURCE)).unwrap();

    let mut extract = Extract::new(tree.frames_marker(SOURCE));
    let outcome = frames::run(
        &tree,
        SOURCE,
        BASE,
        10.0,
        0.0,
        SCENE_THRESHOLD,
        GRID,
        8,
        &scene_log(),
        |at| extract.run(at),
    )
    .expect("a skip is not a failure");

    assert!(outcome.skipped);
    assert!(
        outcome.logs.is_empty(),
        "a skip is silent: {:?}",
        outcome.logs
    );
    assert!(extract.calls().is_empty(), "the tool was asked anyway");
    assert!(extract.mid_run().is_empty());
    assert_eq!(
        fs::read_to_string(tree.frames_marker(SOURCE)).unwrap(),
        before
    );
    let scenes = crate::common::read_scenes(&tree, SOURCE);
    assert_eq!(scenes.len(), 1);
    assert_eq!(scenes[0].time, 9.0);
}

#[test]
fn f1_6_s2_the_scene_pass_is_four_frames_a_second_with_every_score_reported() {
    // P.machine.sceneThreshold is applied by `scene_changes`, not by ffmpeg: scdet runs at threshold 0.
    let plan = frames::scene_pass_plan();
    let filter = plan
        .iter()
        .skip_while(|arg| *arg != "-vf")
        .nth(1)
        .expect("a -vf");
    assert!(filter.contains("fps=4"), "{filter}");
    assert!(filter.contains("scale=640:-2"), "{filter}");
    assert!(filter.contains("scdet=threshold=0"), "{filter}");
    assert!(filter.contains("metadata=print"), "{filter}");
    assert!(plan.contains(&"-an".to_string()), "{plan:?}");
    assert!(
        plan.windows(2).any(|pair| pair == ["-f", "null"]),
        "{plan:?}"
    );

    // The delivered frames stay at the video's own size; the model's smaller copies are F1.7's.
    let dir = Path::new("/tmp/naivepost-frames-s2-plan");
    for command in frames::extract_plan(SOURCE, &[0.0, 0.25], dir, 0.0) {
        let text = command.join(" ");
        assert!(!text.contains("scale"), "{text}");
        assert!(!text.contains("fps"), "{text}");
        assert!(
            !command.iter().any(|arg| arg == "-s" || arg == "-vf"),
            "{text}"
        );
    }
}

#[test]
fn f1_6_s2_a_change_is_a_score_over_the_threshold_and_near_ones_merge_into_the_first() {
    let scored = frames::parse_scores(&scene_log());
    assert_eq!(scored.len(), 8, "{scored:?}");
    assert_eq!(scored[0], (0.0, 0.118));
    assert_eq!(scored[2], (1.0, 58.310));
    // A score with no time before it is dropped: a change at the wrong second restarts the grid there.
    assert_eq!(frames::parse_scores("tag:lavfi.scd.score=99.0").len(), 0);

    let changes = frames::scene_changes(&scored, SCENE_THRESHOLD, SCENE_MIN_GAP);
    let times: Vec<f64> = changes.iter().map(|change| change.time).collect();
    // The transition's three frames are one change, at the first; 5.0 s is past P.machine.sceneMinGapSeconds.
    assert_eq!(times, vec![1.0, 5.0], "{changes:?}");
    assert_eq!(
        changes[0].score, 58.310,
        "the first of the merged frames keeps its score"
    );

    let on = [(2.0, 1.0)];
    assert!(frames::scene_changes(&on, SCENE_THRESHOLD, SCENE_MIN_GAP).is_empty());
    let quiet: Vec<(f64, f64)> = (0..8).map(|n| (n as f64 * 0.25, 0.1)).collect();
    assert!(frames::scene_changes(&quiet, SCENE_THRESHOLD, SCENE_MIN_GAP).is_empty());
    // A change nearer than the gap to another is dropped, not moved.
    let pair = [(1.0, 9.0), (1.25, 8.0)];
    let merged = frames::scene_changes(&pair, SCENE_THRESHOLD, SCENE_MIN_GAP);
    assert_eq!(merged.len(), 1);
    assert_eq!((merged[0].time, merged[0].score), (1.0, 9.0));

    // Through the driver: `scenes.tsv` rows are read back, not compared as text.
    let (_root, tree) = project("s2-scenes");
    let mut extract = Extract::new(tree.frames_marker(SOURCE));
    frames::run(
        &tree,
        SOURCE,
        BASE,
        10.0,
        0.0,
        SCENE_THRESHOLD,
        GRID,
        8,
        &scene_log(),
        |at| extract.run(at),
    )
    .expect("a pass");
    let saved = crate::common::read_scenes(&tree, SOURCE);
    let saved_times: Vec<f64> = saved.iter().map(|change| change.time).collect();
    assert_eq!(saved_times, times);
}

#[test]
fn f1_6_s3_extraction_runs_in_parallel_chunks_and_reports_progress() {
    // clamp(CPU/4, 2, 8), and one worker for a job too small to be worth splitting.
    assert_eq!(frames::workers(8, TINY_JOB_FRAMES + 1), 2);
    assert_eq!(frames::workers(16, TINY_JOB_FRAMES + 1), 4);
    assert_eq!(frames::workers(100, TINY_JOB_FRAMES + 1), WORKERS_MAX);
    assert_ne!(
        frames::workers(1, TINY_JOB_FRAMES + 1),
        0,
        "no machine has no workers"
    );
    assert_eq!(
        frames::workers(1, TINY_JOB_FRAMES + 1),
        2,
        "the floor holds"
    );
    assert_eq!(
        frames::workers(64, TINY_JOB_FRAMES),
        1,
        "a tiny job is one worker's"
    );

    let indexes: Vec<usize> = (0..23).collect();
    let chunks = frames::chunks(&indexes, 2);
    assert_eq!(chunks.len(), 2, "{chunks:?}");
    assert_eq!(
        chunks.concat(),
        indexes,
        "each frame exactly once, in order"
    );
    assert!(chunks.iter().all(|chunk| !chunk.is_empty()), "{chunks:?}");
    // Even chunks, so no worker waits on another.
    let spread = chunks.iter().map(|chunk| chunk.len()).collect::<Vec<_>>();
    assert!(
        spread[0].abs_diff(*spread.last().unwrap()) <= 1,
        "{spread:?}"
    );
    assert_eq!(frames::chunks(&[0, 1], 8).len(), 2);
    assert_eq!(frames::chunks(&[0], 4), vec![vec![0usize]]);
    assert!(frames::chunks(&[], 4).is_empty());

    // 3 s would be a tiny job (12 frames), so a longer one shows two workers taking it in order.
    let (_root, tree) = project("s3-workers");
    let mut extract = Extract::new(tree.frames_marker(SOURCE));
    let outcome = frames::run(
        &tree,
        SOURCE,
        BASE,
        60.0,
        0.0,
        SCENE_THRESHOLD,
        GRID,
        8,
        "",
        |at| extract.run(at),
    )
    .expect("two workers");
    assert_eq!(outcome.workers, 2);
    let calls = extract.calls();
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!(extract.seconds().len(), 240, "{} chunks", calls.len());
    for pair in extract.seconds().windows(2) {
        assert!(pair[1] > pair[0], "{:?}", extract.seconds());
    }
}

#[test]
fn f1_6_s4_every_frame_is_named_by_its_exact_second_on_the_files_clock() {
    assert!(
        frames::frame_file(0.0, 0.0).starts_with("1970-01-01_00-00-00.000"),
        "{:?}",
        frames::frame_file(0.0, 0.0)
    );

    // A frame's name is the recording's stamp plus the second, never a list position, so new frames rename none.
    let start = 1_789_740_000.0;
    assert_eq!(
        frames::frame_file(start, 0.0),
        "2026-09-18_14-00-00.000.jpg"
    );
    assert_eq!(
        frames::frame_file(start, 0.25),
        "2026-09-18_14-00-00.250.jpg"
    );
    assert_eq!(
        frames::frame_file(start, 3661.5),
        "2026-09-18_15-01-01.500.jpg"
    );

    // The name reads back as its second, which lets Cut place a picture from its file name alone.
    for at in [0.0, 0.25, 3661.5] {
        let name = frames::frame_file(start, at)
            .trim_end_matches(".jpg")
            .to_string();
        let back = read_frame(&name).unwrap_or_else(|| panic!("{name} does not read back"));
        assert!((back - (start + at)).abs() < 0.001, "{name} -> {back}");
    }

    // A quarter-second grid and millisecond stamps never repeat a name, so no `-n` suffix is needed.
    let names: Vec<String> = (0..8)
        .map(|step| frames::frame_file(start, step as f64 * GRID))
        .collect();
    let unique: std::collections::HashSet<&String> = names.iter().collect();
    assert_eq!(unique.len(), names.len(), "{names:?}");

    let (_root, tree) = project("s4-names");
    let dir = tree.frames_dir(SOURCE);
    let plan = frames::extract_plan(SOURCE, &[0.0, 0.25], &dir, start);
    assert_eq!(plan.len(), 2, "one command per frame");
    for (index, command) in plan.iter().enumerate() {
        assert_eq!(command[0], "-ss", "{command:?}");
        let input = command
            .iter()
            .position(|arg| arg == "-i")
            .expect("an input");
        assert!(
            command[0] == "-ss" && input > 1,
            "the seek leads: {command:?}"
        );
        let frames_at = command
            .iter()
            .position(|arg| arg == "-frames:v")
            .expect("one frame");
        assert_eq!(command[frames_at + 1], "1", "{command:?}");
        assert!(
            command.last().unwrap().contains(dir.to_str().unwrap()),
            "{command:?}"
        );
        assert!(
            command.last().unwrap().ends_with(&names[index]),
            "{command:?} vs {}",
            names[index]
        );
    }
    assert_eq!(clock::frame_name(start), "2026-09-18_14-00-00.000");
}

#[test]
fn f1_6_s5_the_marker_is_written_last_and_the_pass_says_what_it_made() {
    let (_root, tree) = project("s5-marker");
    let mut extract = Extract::new(tree.frames_marker(SOURCE));
    let outcome = frames::run(
        &tree,
        SOURCE,
        BASE,
        10.0,
        0.0,
        SCENE_THRESHOLD,
        GRID,
        8,
        &scene_log(),
        |at| extract.run(at),
    )
    .expect("a pass");

    // Written before the work, the resume marker would skip the next run too.
    let mid_run = extract.mid_run();
    assert!(!mid_run.is_empty(), "{mid_run:?}");
    assert!(mid_run.iter().all(|existed| !*existed), "{mid_run:?}");

    // It reads back as this grid and threshold, which is what S1 compares on a later run.
    let marker = requests::read_frames_marker(&tree, SOURCE).unwrap();
    assert_eq!(marker, Some((GRID, SCENE_THRESHOLD)));

    let written: usize = extract.calls().iter().map(|chunk| chunk.len()).sum();
    let changes = crate::common::read_scenes(&tree, SOURCE).len();
    assert_eq!(outcome.logs, vec![frames::done_log(BASE, written, changes)]);
    let last = outcome.logs.last().unwrap();
    assert!(last.starts_with(">>> [mic] "), "{last}");
    assert!(last.contains(&format!("{written} frames")), "{last}");
    assert!(last.contains(&format!("{changes} scene changes")), "{last}");
    assert_eq!(outcome.frames.len(), written);

    // A recording with no changes at all still gets its grid, and says so.
    let (_root, tree) = project("s5-static");
    let mut extract = Extract::new(tree.frames_marker(SOURCE));
    let outcome = frames::run(
        &tree,
        SOURCE,
        BASE,
        1.0,
        0.0,
        SCENE_THRESHOLD,
        GRID,
        8,
        "frame:0 pts:0 pts_time:0\ntag:lavfi.scd.score=0.02\n",
        |at| extract.run(at),
    )
    .expect("a static recording is a normal recording");
    assert_eq!(outcome.changes, 0);
    assert_eq!(outcome.logs, vec![">>> [mic] 4 frames, 0 scene changes"]);
    assert!(requests::read_frames_marker(&tree, SOURCE)
        .unwrap()
        .is_some());

    // And a failure leaves no marker, so the next run extracts rather than skipping.
    let (_root, tree) = project("s5-failed");
    let mut extract = Extract::new(tree.frames_marker(SOURCE)).failing(1);
    let err = frames::run(
        &tree,
        SOURCE,
        BASE,
        60.0,
        0.0,
        SCENE_THRESHOLD,
        GRID,
        8,
        "",
        |at| extract.run(at),
    )
    .expect_err("a failed extraction is not a success");
    assert_eq!(err, "ffmpeg exited 1");
    assert!(requests::read_frames_marker(&tree, SOURCE)
        .unwrap()
        .is_none());
    assert!(!tree.frames_marker(SOURCE).exists());
}

/// S2 through real ffmpeg: the scene pass's command is one ffmpeg accepts, and its scores find a hard cut.
#[test]
fn f1_6_s2_the_scene_pass_runs_on_real_ffmpeg_and_finds_a_cut() {
    let dir = crate::common::temp_dir_tagged("scene-pass-real");
    std::fs::create_dir_all(&dir).unwrap();
    let clip = dir.join("cut.mkv");
    // Two seconds of one colour, then two of another: one cut at 2 s.
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=320x180:d=2:r=25",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=320x180:d=2:r=25",
            "-filter_complex",
            "[0][1]concat=n=2:v=1:a=0",
        ])
        .arg(&clip)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the clip was written");
    let mut argv: Vec<String> = vec!["-i".into(), clip.display().to_string()];
    argv.extend(frames::scene_pass_plan());
    let out = std::process::Command::new("ffmpeg")
        .args(&argv)
        .output()
        .expect("ffmpeg runs");
    assert!(
        out.status.success(),
        "ffmpeg accepts the scene pass: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let scores = frames::parse_scores(&String::from_utf8_lossy(&out.stdout));
    let changes = frames::scene_changes(&scores, SCENE_THRESHOLD, frames::SCENE_MIN_GAP);
    assert!(
        changes.iter().any(|change| (change.time - 2.0).abs() < 0.3),
        "the cut at 2 s is found: {changes:?}"
    );
}
