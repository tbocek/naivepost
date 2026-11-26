//! F1.6 Frames per video (spec/04-prepare.md) — the frames stage walked as a Prepare run walks it, against stub
//! ffmpeg/ffprobe: `scenes.tsv`, the `.frames` marker, the pictures on disk and the calls that made them.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use crate::common;
use crate::common::params;
use common::temp_dir_tagged;
use naivepost::layout::Tree;
use naivepost::project::{Project, Source};
use naivepost::requests;
use naivepost::run::{self, Subprocesses};
use naivepost::run_stages;
use naivepost::settings::{self, Conf, Paths};
use naivepost::{clock, frames};

/// OBS's stamp spelling, which puts the frames on the file's own clock (§S4); the head of [`LANE`].
const STAMP: &str = "2026-05-01 10-00-00";
const LANE: &str = "2026-05-01 10-00-00-lecture";
fn recording() -> String {
    format!("sources/{LANE}.mkv")
}

/// The env and cwd belong to the process and tests run as threads, so movers take turns.
static ENV: Mutex<()> = Mutex::new(());
static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// `duration` is what the ffprobe stub answers: the take's length as far as the program knows.
struct Scene {
    root: PathBuf,
    paths: Paths,
    tools: PathBuf,
    tree: Tree,
    last_log: Mutex<Vec<String>>,
}

impl Scene {
    fn new(duration: &str) -> Self {
        let root = temp_dir_tagged(&format!(
            "f16-run-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let session = naivepost::startup::session_dir(&root);
        std::fs::create_dir_all(session.join("sources")).expect("the sources folder");
        std::fs::write(session.join(recording()), b"mkv-bytes").expect("the recording");
        // The conf gets the roots: `settings::paths_from` appends `naivepost` itself.
        let paths = Paths {
            config_dir: root.join("cfg/naivepost"),
            data_dir: root.join("data/naivepost"),
        };
        let tools = stubs(&format!("{}-{}", std::process::id(), duration), duration);
        let mut conf = Conf::default();
        conf.ffmpeg = tools.join("ffmpeg").to_string_lossy().into_owned();
        settings::save(&paths, &conf).expect("the conf is written");
        naivepost::project::save(
            &Project {
                sources: vec![Source {
                    path: recording(),
                    footage: true,
                    narrator: 0,
                    sepvoice: false,
                    tracks: vec![],
                    sound_off: false,
                    sound_from: Vec::new(),
                    group: String::new(),
                    clip: false,
                }],
                ..Project::default()
            },
            &session,
        )
        .expect("the project file");
        let tree = Tree::new(session).expect("the session tree");
        Scene {
            root,
            paths,
            tools,
            tree,
            last_log: Mutex::new(Vec::new()),
        }
    }

    fn missing_video() -> Self {
        let scene = Scene::new("20.0");
        std::fs::remove_file(naivepost::startup::session_dir(&scene.root).join(recording()))
            .expect("gone");
        scene
    }

    fn enter(&self) {
        std::env::set_var("XDG_CONFIG_HOME", self.root.join("cfg"));
        std::env::set_var("XDG_DATA_HOME", self.root.join("data"));
        std::env::set_current_dir(&self.root).expect("the scene is the working folder");
    }

    fn leave(&self) {
        crate::common::park_env("XDG_CONFIG_HOME");
        crate::common::park_env("XDG_DATA_HOME");
        std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).expect("back to the crate folder");
    }

    fn stages(&self) -> Vec<run_stages::Stage> {
        let project = naivepost::project::load(&naivepost::startup::session_dir(&self.root))
            .expect("the project");
        run_stages::plan(run::Step::Prepare, &project)
            .into_iter()
            .filter(|stage| stage.name == "frames")
            .collect()
    }

    fn walk(&self) -> (run_stages::Drive, Vec<String>) {
        let mut queue = naivepost::runqueue::Queue::new();
        let mut procs = Subprocesses::default();
        let mut log: Vec<String> = Vec::new();
        let drive = run_stages::drive_walk(
            &self.stages(),
            &mut queue,
            || false,
            || false,
            |line| {
                log.push(line.to_string());
            },
            &mut procs,
        );
        run_stages::say_outcome(&drive, |line| log.push(line.to_string()));
        *self.last_log.lock().expect("the log lock") = log.clone();
        (drive, log)
    }

    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.tools.join("argv.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// ffmpeg's command echoes are where the tools' paths appear; `argv.log` holds arguments only.
    fn log_lines(&self) -> Vec<String> {
        self.last_log.lock().expect("the log lock").clone()
    }

    fn frames_on_disk(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.tree.frames_dir(LANE))
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok())
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .filter(|name| name.ends_with(".jpg"))
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
}

/// The pass's own sentences, without ffmpeg's command echoes (indented four) and raw `-progress` output.
fn said(log: &[String]) -> Vec<&str> {
    log.iter()
        .map(String::as_str)
        .filter(|line| {
            line.starts_with(">>> [") || line.starts_with("!!! ") || line.starts_with("extracting ")
        })
        .collect()
}

fn walk(scene: &Scene) -> (run_stages::Drive, Vec<String>) {
    let _guard = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    scene.enter();
    let outcome = scene.walk();
    scene.leave();
    outcome
}

/// The session's zero plus the source's offset, computed over the whole session's base names as the door does.
fn clock_start(scene: &Scene) -> f64 {
    let project = naivepost::project::load(&naivepost::startup::session_dir(&scene.root))
        .expect("the project");
    let names: Vec<&str> = project
        .sources
        .iter()
        .map(|source| source.path.rsplit('/').next().unwrap_or(&source.path))
        .collect();
    let clock = clock::clock(&names);
    clock.zero + clock.offset(0)
}

/// ffmpeg's `metadata=print` output: a slide change near 1.0 s over several frames (merged), a score exactly on
/// the threshold at 2.0 s, a change at 5.0 s, and the last picture at 19.75 s.
fn scene_log() -> String {
    [
        "frame:0    pts:0       pts_time:0",
        "lavfi.scd.score=0.118",
        "frame:1    pts:400     pts_time:0.25",
        "lavfi.scd.score=0.104",
        "frame:4    pts:1600    pts_time:1.0",
        "streamindex:0   streamid:N/A",
        "tag:lavfi.scd.score=58.310",
        "frame:5    pts:2000    pts_time:1.25",
        "tag:lavfi.scd.score=41.200",
        "frame:6    pts:2400    pts_time:1.4",
        "tag:lavfi.scd.score=12.900",
        "frame:8    pts:3200    pts_time:2.0",
        "tag:lavfi.scd.score=1.0",
        "frame:9    pts:3600    pts_time:2.25",
        "tag:lavfi.scd.score=0.090",
        "frame:20   pts:8000    pts_time:5.0",
        "tag:lavfi.scd.score=77.400",
        "frame:79   pts:31600   pts_time:19.75",
        "tag:lavfi.scd.score=0.050",
    ]
    .join("\n")
}

/// `ffmpeg` logs each argv, answers `scdet` with [`scene_log`] and otherwise writes the file named before
/// `-progress`; called through a space-free wrapper, since the recording's name carries a space.
fn stubs(tag: &str, duration: &str) -> PathBuf {
    // A distinct folder per call: the next scene's `remove_dir_all` must not delete stubs a conf still names.
    let dir = temp_dir_tagged(&format!("np-f16-tools-{tag}"));
    let probe = dir.join("ffprobe");
    common::write_script(&probe, format!("#!/bin/sh\necho \"{duration}\"\n"))
        .expect("the probe stub");
    let report = base64_line(&scene_log());
    // The frame's path is the argument before `-progress`, so `out` is reset at the flag.
    let script = dir.join("ffmpeg.sh");
    common::write_script(
        &script,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"{dir}/argv.log\"\ncase \"$*\" in\n  *scdet*)\n  printf '%s' \"$(printf '{report}' | base64 -d)\"\n  exit 0\n    ;;\nesac\nout=''\nprev=''\nfor a in \"$@\"; do\n  if [ \"$a\" = \"-progress\" ]; then break; fi\n  out=\"$a\"\ndone\nprintf 'out_time_us=250000\\n'\nmkdir -p \"$(dirname -- \"$out\")\"\nprintf JPEG > \"$out\"\n[ -f \"$out\" ]\n",
            dir = dir.display()
        ),
    )
    .expect("the ffmpeg stub");
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .expect("the script runs");
    let ffmpeg = dir.join("ffmpeg");
    common::write_script(
        &ffmpeg,
        format!("#!/bin/sh\nexec \"{}\" \"$@\"\n", script.display()),
    )
    .expect("the ffmpeg wrapper");
    for tool in [&probe, &ffmpeg] {
        std::fs::set_permissions(tool, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .expect("the stub runs");
    }
    dir
}

fn base64_line(text: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = text.as_bytes();
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut buf = [0u8; 3];
        buf[..chunk.len()].copy_from_slice(chunk);
        let bits = ((buf[0] as u32) << 16) | ((buf[1] as u32) << 8) | buf[2] as u32;
        for index in 0..4 {
            if index > chunk.len() {
                out.push('=');
                continue;
            }
            out.push(TABLE[((bits >> (18 - 6 * index)) & 0x3f) as usize] as char);
        }
    }
    out
}

/// §10's spelled values, so the run is compared against §10 rather than against `frames.rs`.
fn catalogued(id: &str) -> String {
    params::find(id)
        .unwrap_or_else(|| panic!("{id} is not catalogued"))
        .spelled
}

/// Changes merge inside the gap; a score that merely reaches the threshold is not a change.
#[test]
fn f1_6_s2_the_scene_pass_runs_over_the_whole_video_and_scenes_tsv_holds_each_change() {
    assert_eq!(
        catalogued("P.machine.sceneThreshold"),
        "1",
        "the row spells 1.0 as §10 does"
    );
    assert_eq!(
        catalogued("P.machine.sceneMinGapSeconds"),
        "0.5",
        "and the gap as §10 does"
    );
    let scene = Scene::new("20.0");
    let (drive, log) = walk(&scene);
    assert!(
        matches!(drive, run_stages::Drive::Done { .. }),
        "the frames stage finished: {drive:?} / {log:?}"
    );
    // Every tool came from the conf's folder, not PATH.
    let box_dir = Path::new(&scene.conf().ffmpeg)
        .parent()
        .expect("a tool folder")
        .to_path_buf();
    let commands: Vec<String> = scene
        .log_lines()
        .into_iter()
        .filter(|line| line.starts_with("    "))
        .collect();
    assert!(
        commands.len() >= 2,
        "the walk logged no commands: {:?}",
        commands
    );
    assert!(
        commands
            .iter()
            .all(|line| line.contains(&box_dir.display().to_string())),
        "a tool off PATH was called: {commands:?}"
    );

    // One sweep at 4 fps, reporting every score so the threshold is applied once, in the program.
    let sweeps: Vec<String> = scene
        .calls()
        .into_iter()
        .filter(|line| line.contains("scdet"))
        .collect();
    assert_eq!(
        sweeps.len(),
        1,
        "one sweep over the whole video: {sweeps:?}"
    );
    let sweep = &sweeps[0];
    assert!(sweep.contains("fps=4"), "four frames a second: {sweep}");
    assert!(
        sweep.contains("scale=640"),
        "the throwaway stream is 640 wide: {sweep}"
    );
    assert!(
        sweep.contains("scdet=threshold=0"),
        "every score is reported: {sweep}"
    );
    assert!(
        sweep.contains("-i"),
        "the sweep is asked about the video itself: {sweep}"
    );

    // Over `P.machine.sceneThreshold` is the bound: the 2.0 s score exactly on it is not a change.
    let scenes = crate::common::read_scenes(&scene.tree, LANE);
    let times: Vec<f64> = scenes.iter().map(|change| change.time).collect();
    assert_eq!(
        times,
        vec![1.0, 5.0],
        "the merged changes, and no row for the start: {scenes:?}"
    );
    assert_eq!(
        scenes[0].score, 58.310,
        "the FIRST of a merged run keeps its score"
    );
    let text = std::fs::read_to_string(scene.tree.scenes_tsv(LANE)).expect("on disk");
    assert_eq!(
        text, "1.00\t58.31\n5.00\t77.4\n",
        "`time\\tscore` per row: {text:?}"
    );
    assert_eq!(
        frames::scene_changes(&frames::parse_scores(&scene_log()), 1.0, 0.5).len(),
        scenes.len(),
        "the file holds exactly what the rule makes"
    );
}

/// Extracted unscaled; the log carries ffmpeg's own `-progress` reading, proof the door parsed it.
#[test]
fn f1_6_s3_frames_land_on_the_grid_restarted_at_every_change_and_the_pass_reports_progress() {
    assert_eq!(
        catalogued("P.eng.frameGridSeconds"),
        "0.25",
        "the grid is §10's 0.25 s"
    );
    let scene = Scene::new("20.0");
    let (drive, log) = walk(&scene);
    assert!(
        matches!(drive, run_stages::Drive::Done { .. }),
        "{drive:?} / {log:?}"
    );

    let changes: Vec<f64> = crate::common::read_scenes(&scene.tree, LANE)
        .into_iter()
        .map(|change| change.time)
        .collect();
    let grid: f64 = catalogued("P.eng.frameGridSeconds")
        .parse()
        .expect("a number");
    let wanted = frames::frame_seconds(&changes, 20.0, grid);
    let on_disk = scene.frames_on_disk();
    assert_eq!(
        on_disk.len(),
        wanted.len(),
        "one file per planned second: {} on disk, {} planned",
        on_disk.len(),
        wanted.len()
    );
    let start = clock_start(&scene);
    for change in &changes {
        let name = frames::frame_file(start, *change);
        assert!(
            on_disk.contains(&name),
            "the first picture of a new scene is there: {name} not in {on_disk:?}"
        );
    }
    assert!(
        log.iter()
            .any(|line| line.starts_with("extracting frames 1/")),
        "the chunk progress never reached the run: {log:?}"
    );
    // The recording's frames are said once, by its own line: no worker says its share beside it.
    assert!(
        !log.iter().any(|line| line.contains("frames extracted")),
        "a worker's share is not a line of its own: {log:?}"
    );
    // No frame extraction scales or re-times the video (the sweep and S7's scan read it small, writing no frame).
    for line in scene
        .calls()
        .iter()
        .filter(|line| !line.contains("scdet") && !line.contains("tblend"))
    {
        assert!(
            !line.contains("scale="),
            "an extraction scaled the frame: {line}"
        );
        assert!(
            !line.contains("fps="),
            "an extraction re-timed the video: {line}"
        );
    }
}

/// The stamped instant the recording's name claims, not the session's zero, and the name reads back.
#[test]
fn f1_6_s4_every_frame_is_named_by_its_second_on_the_files_clock() {
    let scene = Scene::new("20.0");
    let (drive, log) = walk(&scene);
    assert!(
        matches!(drive, run_stages::Drive::Done { .. }),
        "{drive:?} / {log:?}"
    );
    let start = clock::name_stamp(&recording())
        .expect("the row's name has to carry a stamp for this to mean anything");
    assert!(
        start >= clock::SESSION_NAMED_BEFORE,
        "a real instant, not a session second: {start}"
    );
    assert_eq!(
        STAMP.split(' ').next().unwrap(),
        "2026-05-01",
        "the date half first, §8's rule"
    );

    let changes: Vec<f64> = crate::common::read_scenes(&scene.tree, LANE)
        .into_iter()
        .map(|change| change.time)
        .collect();
    let grid: f64 = catalogued("P.eng.frameGridSeconds")
        .parse()
        .expect("a number");
    let wanted = frames::frame_seconds(&changes, 20.0, grid);
    let on_disk = scene.frames_on_disk();
    for at in [wanted[0], *wanted.last().expect("more than one frame")] {
        let name = frames::frame_file(start, at);
        assert!(
            on_disk.contains(&name),
            "{name} ({at} s) is not among {on_disk:?}"
        );
        assert_eq!(
            name.len(),
            "YYYY-MM-DD_HH-MM-SS.mmm.jpg".len(),
            "{name} is not the shape"
        );
        // The name reads back as its instant, so a later frame cannot rename the ones on disk.
        let read_back = clock::read_frame(name.trim_end_matches(".jpg")).expect("a readable stamp");
        assert!(
            (read_back - (start + at)).abs() < 0.001,
            "{name} reads back as {read_back}"
        );
    }
    assert_eq!(
        on_disk[0],
        format!("{}.jpg", clock::frame_name(start)),
        "the first picture: {on_disk:?}"
    );
    assert_eq!(
        on_disk[0], "2026-05-01_10-00-00.000.jpg",
        "its real date and time"
    );
}

/// The marker is written last; a second walk skips without asking ffmpeg again.
#[test]
fn f1_6_s5_the_marker_is_written_last_and_a_second_walk_skips_the_pass() {
    let scene = Scene::new("20.0");
    let (drive, log) = walk(&scene);
    assert!(
        matches!(drive, run_stages::Drive::Done { .. }),
        "{drive:?} / {log:?}"
    );
    let on_disk = scene.frames_on_disk();
    let changes = crate::common::read_scenes(&scene.tree, LANE).len();
    assert_eq!(
        said(&log).last().copied().unwrap_or_default(),
        frames::done_log(LANE, on_disk.len(), changes).as_str(),
        "the pass said what it made, last: {:?}",
        said(&log)
    );
    let marker = requests::read_frames_marker(&scene.tree, LANE).expect("readable");
    let grid: f64 = catalogued("P.eng.frameGridSeconds").parse().unwrap();
    let threshold: f64 = catalogued("P.machine.sceneThreshold").parse().unwrap();
    assert_eq!(
        marker,
        Some((grid, threshold)),
        "the marker holds `<grid>|<threshold>`"
    );
    assert!(
        scene.tree.frames_marker(LANE).is_file(),
        "and the file is there"
    );

    // S1's skip asks nothing of ffmpeg, not even the sweep.
    let before = scene.calls().len();
    let (_drive, log) = walk(&scene);
    // And says nothing about it per recording.
    assert!(
        !log.iter().any(|line| line.contains("already extracted")),
        "the skip is silent: {log:?}"
    );
    assert_eq!(
        scene.calls().len(),
        before,
        "nothing was re-extracted: {:?}",
        &scene.calls()[before.min(scene.calls().len())..]
    );
}

/// A take shorter than one grid step has one picture; its sweep may still find a change, so the count is read.
#[test]
fn f1_6_s2_a_short_take_gets_its_first_frame_alone() {
    let scene = Scene::new("0.1");
    let (drive, log) = walk(&scene);
    assert!(
        matches!(drive, run_stages::Drive::Done { .. }),
        "{drive:?} / {:?}",
        said(&log)
    );
    let on_disk = scene.frames_on_disk();
    assert_eq!(
        on_disk,
        vec![frames::frame_file(clock_start(&scene), 0.0)],
        "one frame, the first: {on_disk:?}"
    );
    assert_eq!(
        said(&log)
            .iter()
            .filter(|line| line.starts_with("extracting frames"))
            .count(),
        1,
        "one worker for one frame: {:?}",
        said(&log)
    );
    let changes = crate::common::read_scenes(&scene.tree, LANE).len();
    assert_eq!(
        said(&log).last().copied().unwrap_or_default(),
        frames::done_log(LANE, 1, changes).as_str(),
        "it said one frame and the changes it found: {:?}",
        said(&log)
    );
}

/// §Failure-is-specific: name the missing file rather than blame the tool that never ran.
#[test]
fn f1_6_s2_a_missing_video_names_itself_and_fails_the_stage() {
    let scene = Scene::missing_video();
    let (drive, log) = walk(&scene);
    match drive {
        run_stages::Drive::Failed { stage, error } => {
            assert_eq!(stage, "frames", "the frames stage failed: {stage}");
            assert!(
                error.contains("no video to frame"),
                "it named the reason: {error}"
            );
            assert!(
                error.contains(&format!("{LANE}:")),
                "it named the row: {error}"
            );
            assert!(
                error.contains(&recording()),
                "it named the missing file: {error}"
            );
        }
        other => panic!("a missing video must fail the stage, not {other:?} / {log:?}"),
    }
    assert!(
        !scene.tree.frames_marker(LANE).exists(),
        "no marker without frames"
    );
    assert!(scene.frames_on_disk().is_empty(), "no pictures either");
}

impl Scene {
    pub fn conf(&self) -> Conf {
        conf_of(&self.paths)
    }
}

/// The door re-reads the conf per request (§1), so a rewritten conf changes the next walk.
pub fn conf_of(paths: &Paths) -> Conf {
    settings::read(paths).unwrap_or_default()
}

/// Frames named by session seconds (1970 dates) are renamed in place on resume, scaled copies too, without ffmpeg.
#[test]
fn f1_6_s4_a_1970_named_folder_is_renamed_to_the_recordings_date_on_resume() {
    let scene = Scene::new("20.0");
    let (drive, _) = walk(&scene);
    assert!(matches!(drive, run_stages::Drive::Done { .. }), "{drive:?}");
    let real = scene.frames_on_disk();
    // Plant the old naming: session seconds (0 for the only source).
    let start = clock_start(&scene);
    let dir = scene.tree.frames_dir(LANE);
    let llm = scene.tree.llm_frames_dir(LANE);
    std::fs::create_dir_all(&llm).unwrap();
    for name in &real {
        let at = clock::read_frame(name.trim_end_matches(".jpg")).unwrap() - start;
        let old = format!("{}.jpg", clock::frame_name(at));
        assert!(old.starts_with("1970-01-01_"), "{old}");
        std::fs::rename(dir.join(name), dir.join(&old)).unwrap();
        std::fs::write(llm.join(&old), b"scaled").unwrap();
    }
    let calls_before = scene.calls().len();

    let (drive, log) = walk(&scene);
    assert!(matches!(drive, run_stages::Drive::Done { .. }), "{drive:?}");
    assert_eq!(
        scene.frames_on_disk(),
        real,
        "every frame has its real name back"
    );
    let mut copies: Vec<String> = std::fs::read_dir(&llm)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    copies.sort();
    assert_eq!(copies, real, "the scaled copies carry the same names");
    assert_eq!(
        scene.calls().len(),
        calls_before,
        "renamed, not extracted again"
    );
    assert!(
        log.iter()
            .any(|line| line.contains(&format!("{} frame(s) renamed", real.len() * 2))),
        "the rename is said: {log:?}"
    );
}
