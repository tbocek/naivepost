//! F1.7 Describe (§04-prepare), the ▶ path: the describe stage run through `run_stages::drive_walk`, so the row's
//! `VISION_TASK` dial is exercised end to end with a stub ffmpeg and a fake LLM.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use crate::common;
use common::temp_dir_tagged;
use naivepost::clock::frame_name;
use naivepost::describe::{self, FRAMES_PER_REQ};
use naivepost::layout::Tree;
use naivepost::project::{Project, Source};
use naivepost::run::{self, Subprocesses};
use naivepost::run_stages;
use naivepost::settings::{self, Conf, Paths};

/// The stem of the footage row's name, which names `events.tsv`, `state.txt` and `.llmframes/`.
const LANE: &str = "lecture";

/// Env and working folder belong to the process, so tests that move them take turns.
static ENV: Mutex<()> = Mutex::new(());
static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// The §3.2 answer for a batch of any size (the last chunk of nine at four a call is a batch of one).
fn events_answer(frames: usize) -> String {
    let mut calls = String::new();
    for frame in 1..=frames {
        calls.push_str(&format!(
            "{{\"function\":{{\"name\":\"record_event\",\"arguments\":\"{{\\\"frame\\\":{frame},\\\"text\\\":\\\"frame {frame} of the take\\\"}}\"}}}},",
        ));
    }
    calls.push_str(
        "{\"function\":{\"name\":\"set_state\",\"arguments\":\"{\\\"text\\\":\\\"mid-lecture, board half full\\\"}\"}},",
    );
    calls.push_str("{\"function\":{\"name\":\"finish\",\"arguments\":\"{}\"}}");
    format!("{{\"choices\":[{{\"message\":{{\"content\":\"\",\"tool_calls\":[{calls}]}}}}]}}")
}

/// One frame planted per heartbeat, so every planted frame is one describe sends.
const HEARTBEAT: f64 = naivepost::text_gate::HEARTBEAT_S;

struct Scene {
    root: PathBuf,
    tools: PathBuf,
    tree: Tree,
}

impl Scene {
    /// Frames `interval` apart from the epoch `clock::frame_name` names from; nothing is pre-scaled.
    fn new(interval: f64, frames: usize, llm_url: &str) -> Scene {
        let seconds: Vec<f64> = (0..frames).map(|index| index as f64 * interval).collect();
        Scene::planted(interval, &seconds, llm_url)
    }

    /// The same with exact seconds, for an every-frame folder whose spacing S0 reads.
    fn planted(_interval: f64, seconds: &[f64], llm_url: &str) -> Scene {
        let root = temp_dir_tagged(&format!(
            "f17-run-{}",
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let session = naivepost::startup::session_dir(&root);
        std::fs::create_dir_all(session.join("sources")).expect("the sources folder");
        std::fs::write(session.join("sources/lecture.mkv"), b"mkv-bytes").expect("the recording");
        let paths = Paths {
            config_dir: root.join("cfg/naivepost"),
            data_dir: root.join("data/naivepost"),
        };
        let tools = stubs(&format!("{}", COUNTER.load(Ordering::SeqCst)));
        let mut conf = Conf::default();
        conf.server = llm_url.to_string();
        conf.model = "qwen-vl".to_string();
        conf.ffmpeg = tools.join("ffmpeg").to_string_lossy().into_owned();
        settings::save(&paths, &conf).expect("the conf is written");
        let project = Project {
            sources: vec![Source {
                path: "project:sources/lecture.mkv".to_string(),
                footage: true,
                narrator: 0,
                sepvoice: false,
                tracks: vec![],
                sound_off: false,
                sound_from: Vec::new(),
                group: String::new(),
                clip: false,
            }],
            context: "a lecture on linear algebra".to_string(),
            ..Default::default()
        };
        naivepost::project::save(&project, &session).expect("the session file");
        let tree = Tree::new(session).expect("the session is a project");
        let frames_dir = tree.frames_dir(LANE);
        std::fs::create_dir_all(&frames_dir).expect("the frames folder");
        for at in seconds {
            std::fs::write(frames_dir.join(format!("{}.jpg", frame_name(*at))), b"jpeg")
                .expect("the frame");
        }
        // F1.6's marker, so the frames stage skips the placeholder frames.
        std::fs::write(tree.frames_marker(LANE), "0.25|1.0\n").expect("the marker");
        Scene { root, tools, tree }
    }

    /// A second, non-footage source: the microphone heard alongside the video (S1's log line).
    fn with_audio(&mut self, name: &str) {
        let mut project = self.project();
        project.sources.push(Source {
            path: format!("project:sources/{name}"),
            footage: false,
            narrator: 1,
            sepvoice: false,
            tracks: vec![],
            sound_off: false,
            sound_from: Vec::new(),
            group: String::new(),
            clip: false,
        });
        naivepost::project::save(&project, self.tree.dir()).expect("the session saves");
    }

    /// §S2's resume marker, one chunk's first row as a stopped run left it.
    fn seed_event_row(&self, at: f64, text: &str) {
        std::fs::create_dir_all(self.tree.describe_dir(LANE)).expect("the describe folder");
        std::fs::write(
            self.tree.events_tsv(LANE),
            format!("{}\t{}\t{text}\n", fmt(at), fmt(at + 1.0)),
        )
        .expect("events.tsv");
    }

    fn project(&self) -> Project {
        naivepost::project::load(self.tree.dir()).expect("the session")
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
        run_stages::plan(run::Step::Prepare, &self.project())
            .into_iter()
            .filter(|stage| stage.name == "describe")
            .collect()
    }

    /// The drive's answer and every line the walk logged, oldest first.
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
        (drive, log)
    }

    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.tools.join("argv.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// Sorted by name, which is sorted by second.
    fn copies(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.tree.llm_frames_dir(LANE))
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

    fn events(&self) -> String {
        std::fs::read_to_string(self.tree.events_tsv(LANE)).unwrap_or_default()
    }

    fn event_rows(&self) -> Vec<String> {
        self.events()
            .lines()
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect()
    }

    fn state(&self) -> String {
        std::fs::read_to_string(self.tree.describe_state(LANE)).unwrap_or_default()
    }
}

fn fmt(secs: f64) -> String {
    naivepost::textfmt::event_row(secs, secs, "x")
        .split('\t')
        .next()
        .unwrap_or("")
        .to_string()
}

fn walk(scene: &Scene) -> (run_stages::Drive, Vec<String>) {
    let _guard = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    scene.enter();
    let outcome = scene.walk();
    scene.leave();
    outcome
}

/// `ffprobe` answers a duration; `ffmpeg` logs its argv and writes the file it names, so no copies means no work.
fn stubs(tag: &str) -> PathBuf {
    let dir = temp_dir_tagged(&format!("np-f17-tools-{tag}"));
    let probe = dir.join("ffprobe");
    common::write_script(&probe, "#!/bin/sh\necho \"20.0\"\n").expect("the probe stub");
    let script = dir.join("ffmpeg.sh");
    // An output ending in `.jpg` is written as given, anything else is the directory named after the `-i` file.
    common::write_script(
        &script,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"{dir}/argv.log\"\ninput=''\nout=''\nprev=''\nfor a in \"$@\"; do\n  if [ \"$prev\" = \"-i\" ]; then input=\"$a\"; fi\n  out=\"$a\"\n  prev=\"$a\"\ndone\ncase \"$out\" in\n  *.jpg) mkdir -p \"$(dirname -- \"$out\")\"; printf JPEG > \"$out\" ;;\n  *) base=$(basename -- \"$input\"); mkdir -p \"$out\"; printf JPEG > \"$out/$base\" ;;\nesac\n[ -s \"$out\" ] || [ -d \"$out\" ]\n",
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
    .expect("the wrapper");
    for tool in [&probe, &ffmpeg] {
        std::fs::set_permissions(tool, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .expect("the stub runs");
    }
    dir
}

/// P.machine.describeFrameWidth
#[test]
fn f1_7_s1_the_frames_are_scaled_once_into_llmframes() {
    let fake = common::Fake::start(vec![events_answer(FRAMES_PER_REQ)]);
    let scene = Scene::new(HEARTBEAT, 4, &fake.url());
    let before = scene.copies().len();
    let (drive, log) = walk(&scene);
    assert!(
        matches!(drive, run_stages::Drive::Done { .. }),
        "the row walked: {drive:?} / {log:?}"
    );
    let picked = naivepost::describe::frames_on_disk(&scene.tree.frames_dir(LANE));
    let expected: Vec<String> = picked
        .iter()
        .map(|at| {
            describe::scaled_name(naivepost::describe_scale::name_base(&scene.tree, LANE), *at)
        })
        .collect();
    let copies = scene.copies();
    assert_eq!(before, 0, "nothing is pre-scaled by the test");
    assert_eq!(
        copies, expected,
        "one scaled copy per frame that goes, named by its second: {copies:?}"
    );
    let calls = scene.calls();
    let scales: Vec<&String> = calls
        .iter()
        .filter(|line| line.contains("scale=896:-2"))
        .collect();
    assert_eq!(
        scales.len(),
        picked.len(),
        "one ffmpeg per scaled frame: {calls:?}"
    );
    assert_eq!(describe::FRAME_WIDTH, 896, "P.machine.describeFrameWidth");
    assert!(
        !calls
            .iter()
            .any(|line| line.contains("scale=") && !line.contains("scale=896:-2")),
        "only the sent copies are scaled: {calls:?}"
    );
    fake.wait_for(1);
}

#[test]
fn f1_7_s1_a_second_walk_scales_nothing_again() {
    let fake = common::Fake::start(vec![events_answer(FRAMES_PER_REQ)]);
    let scene = Scene::new(HEARTBEAT, 4, &fake.url());
    let (_first, _) = walk(&scene);
    fake.wait_for(1);
    let calls_after_first = scene.calls().len();
    let asks_after_first = fake.seen().len();
    let (_second, log) = walk(&scene);
    assert_eq!(
        scene.calls().len(),
        calls_after_first,
        "the second walk ran no ffmpeg at all: {:?}",
        &scene.calls()[calls_after_first..]
    );
    assert_eq!(
        fake.seen().len(),
        asks_after_first,
        "and no chat request: {log:?}"
    );
    assert!(
        !log.iter().any(|line| line.contains("event log complete")),
        "a recording that went well says nothing in the log: {log:?}"
    );
}

/// Not fatal either: §Failure-is-specific keeps the run going with the sources that can be described.
#[test]
fn f1_7_s0_an_every_frame_folder_is_refused_and_costs_no_request() {
    // Spacing finer than the 250 ms grid (1/30 s apart) is an unthinned extraction.
    let seconds: Vec<f64> = (0..90).map(|index| index as f64 / 30.0).collect();
    let fake = common::Fake::start(vec![events_answer(12)]);
    let scene = Scene::planted(0.25, &seconds, &fake.url());
    let (drive, log) = walk(&scene);
    assert!(
        log.iter()
            .any(|line| line.contains(&describe::every_frame_refusal(LANE))),
        "S0's refusal, in its own words: {log:?}"
    );
    assert_eq!(
        fake.seen().len(),
        0,
        "an every-frame folder asks nothing of the model: {log:?}"
    );
    assert!(scene.copies().is_empty(), "and scales nothing");
    assert!(
        !log.iter()
            .any(|line| line.starts_with("!!! describe failed")),
        "the refusal is local, not the run's end: {log:?}"
    );
    assert!(
        matches!(drive, run_stages::Drive::Done { .. }),
        "the stage completed: {drive:?}"
    );
}

/// The scaling leg runs before any request; the seconds come from the marker's grid, so a hole is an error.
#[test]
fn f1_7_s1_a_frame_that_was_never_extracted_names_itself() {
    let fake = common::Fake::start(vec![events_answer(1)]);
    let scene = Scene::new(HEARTBEAT, 4, &fake.url());
    let gone = scene
        .tree
        .frames_dir(LANE)
        .join(format!("{}.jpg", frame_name(2.0 * HEARTBEAT)));
    std::fs::remove_file(&gone).expect("one stored frame goes");
    let (drive, log) = walk(&scene);
    assert!(
        matches!(drive, run_stages::Drive::Failed { .. }),
        "a missing source frame fails the row, named: {drive:?}"
    );
    assert_eq!(
        fake.seen().len(),
        0,
        "and nothing is asked of the model first: {log:?}"
    );
    assert!(
        log.iter()
            .any(|line| line.contains("no scaled frame") && line.contains("00-00-40.000")),
        "the refusal names the picture that is missing: {log:?}"
    );
}

#[test]
fn f1_7_s1_an_alongside_recording_is_logged_with_its_offset() {
    let fake = common::Fake::start(vec![events_answer(FRAMES_PER_REQ)]);
    let mut scene = Scene::new(HEARTBEAT, 4, &fake.url());
    scene.with_audio("mic.wav");
    let (_drive, log) = walk(&scene);
    // The video starts at second nought, so the mic's placement is its offset.
    let project = scene.project();
    let names: Vec<&str> = project
        .sources
        .iter()
        .map(|s| s.path.rsplit('/').next().unwrap())
        .collect();
    let offsets = naivepost::fix_transcripts::placement(&names);
    let mic = offsets.get(1).copied().unwrap_or(0.0);
    let wanted = describe::hearing_log(LANE, "mic.wav", mic);
    assert!(
        log.contains(&wanted),
        "S1's alongside line, verbatim: wanted {wanted} in {log:?}"
    );
    fake.wait_for(1);
}

#[test]
fn f1_7_s5_and_s6_the_answer_lands_as_one_row_per_frame_plus_the_state() {
    let fake = common::Fake::start(vec![events_answer(FRAMES_PER_REQ)]);
    let scene = Scene::new(HEARTBEAT, 4, &fake.url());
    let (_drive, log) = walk(&scene);
    let asks = fake.wait_for(1);
    assert_eq!(asks.len(), 1, "four frames fit one call: {log:?}");
    let sent: serde_json::Value = serde_json::from_str(&asks[0].body).expect("a JSON body");
    // The pictures ride on the user turn; §8's house rules lead as their own system message.
    let parts = sent["messages"][1]["content"]
        .as_array()
        .expect("the user parts");
    let images = parts
        .iter()
        .filter(|part| part["type"].as_str() == Some("image_url"))
        .count();
    assert_eq!(
        images, FRAMES_PER_REQ,
        "P.machine.describeFramesPerReq pictures in one call"
    );
    let rows = scene.event_rows();
    assert_eq!(
        rows.len(),
        FRAMES_PER_REQ,
        "one row per frame: {}",
        scene.events()
    );
    let picked = naivepost::describe::frames_on_disk(&scene.tree.frames_dir(LANE));
    for (index, row) in rows.iter().enumerate() {
        let fields: Vec<&str> = row.split('\t').collect();
        assert_eq!(fields.len(), 3, "§6's three fields: {row}");
        let start: f64 = fields[0].parse().expect("start is a number");
        let end: f64 = fields[1].parse().expect("end is a number");
        assert!(
            (start - picked[index]).abs() <= 0.01,
            "row {} starts at its own frame's second {picked:?}: {row}",
            index + 1
        );
        assert!(end >= start, "a row ends no earlier than it starts: {row}");
        assert!(
            fields[2].starts_with("frame "),
            "the model's own words: {row}"
        );
    }
    assert_eq!(
        scene.state().trim(),
        "mid-lecture, board half full",
        "the running STATE landed"
    );
}

#[test]
fn f1_7_s2_a_chunk_already_in_events_tsv_is_not_asked_again() {
    let fake = common::Fake::start(vec![events_answer(FRAMES_PER_REQ)]);
    let scene = Scene::new(HEARTBEAT, 8, &fake.url());
    // Eight frames at four a call is two chunks; the first one's start marks it answered.
    scene.seed_event_row(0.0, "answered by an earlier run");
    let (_drive, log) = walk(&scene);
    let asks = fake.wait_for(1);
    assert_eq!(asks.len(), 1, "only the second chunk was asked: {log:?}");
    // F1.7 S7: the resumed chunk is not said.
    assert!(
        !log.iter()
            .any(|line| line.contains("answered from the cache")),
        "the resumed chunk logs no line: {log:?}"
    );
    assert!(
        scene.events().contains("answered by an earlier run"),
        "the existing rows are kept: {}",
        scene.events()
    );
}

/// Nine frames at four a call is three chunks.
#[test]
fn f1_7_s7_the_pass_ends_with_its_chunk_count() {
    let fake = common::Fake::start(vec![events_answer(FRAMES_PER_REQ)]);
    let scene = Scene::new(HEARTBEAT, 9, &fake.url());
    let (_drive, log) = walk(&scene);
    fake.wait_for(3);
    let said: Vec<&str> = log
        .iter()
        .map(String::as_str)
        .filter(|line| line.starts_with(">>> ["))
        .collect();
    let last = said.last().copied().unwrap_or_default();
    assert!(
        !last.contains("event log complete"),
        "S7: a recording that went well says nothing at its end: {log:?}"
    );
    assert_eq!(
        crate::common::params::find("P.machine.describeFramesPerReq")
            .expect("the row is catalogued")
            .spelled,
        "4",
        "P.machine.describeFramesPerReq"
    );
}

/// The cache is keyed on the whole content including the images.
#[test]
fn f1_7_s4_an_unchanged_run_answers_from_the_cache() {
    let fake = common::Fake::start(vec![events_answer(FRAMES_PER_REQ)]);
    let scene = Scene::new(HEARTBEAT, 4, &fake.url());
    let (_first, _) = walk(&scene);
    fake.wait_for(1);
    // Wipe the answer files so only the request cache (S4) can answer, not S2's row-resume.
    let _ = std::fs::remove_file(scene.tree.events_tsv(LANE));
    let _ = std::fs::remove_file(scene.tree.describe_state(LANE));
    let (_second, log) = walk(&scene);
    assert_eq!(
        fake.seen().len(),
        1,
        "the second walk made no ask at all: {log:?}"
    );
    assert!(
        !log.iter()
            .any(|line| line.contains("answered from the cache")),
        "and logged no line for it (F1.7 S7): {log:?}"
    );
    // The replay wrote one row per frame in the model's words while the wire stayed silent; §6's forced line
    // stands only where the first frame has none (`events_rows`).
    let rows = scene.event_rows();
    assert_eq!(
        rows.len(),
        FRAMES_PER_REQ,
        "the replay wrote one row per frame: {rows:?}"
    );
    assert!(
        rows[0].ends_with("frame 1 of the take"),
        "the cold replay opens on the model's own reading of its first frame: {rows:?}"
    );
    assert_eq!(
        scene.state().trim(),
        "mid-lecture, board half full",
        "the cached replay restores the state its answer set"
    );
    assert!(
        !log.iter().any(|line| line.contains("event log complete")),
        "a recording that went well says nothing in the log: {log:?}"
    );
}
