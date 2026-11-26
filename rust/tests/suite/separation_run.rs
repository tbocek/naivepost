//! §02-services §1 The four servers, the separation half: a row's ✂ tick becomes a real `POST /v1/tasks/run` to a
//! loopback audio.cpp, and the two stems that come back become the files [`naivepost::separate`] names.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use naivepost::layout::Tree;
use naivepost::project::{Project, Source};
use naivepost::run::{self, Subprocesses};
use naivepost::run_stages;
use naivepost::separate_run;
use naivepost::services;
use naivepost::settings::{self, Conf, Paths};

use crate::common;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// An ASR and nothing else, so the shipped separation id is genuinely missing.
const MODEL_LIST: &str = r#"{"data":[{"id":"qwen3-asr","family":"qwen3","task":"asr"}]}"#;

/// The env and cwd are process-wide and these tests are threads: one scene at a time.
static ENV: Mutex<()> = Mutex::new(());

/// The variables get the roots: [`naivepost::settings::paths_from`] appends `naivepost` itself.
fn enter(scene: &Scene) {
    std::env::set_var("XDG_CONFIG_HOME", scene.root.join("cfg"));
    std::env::set_var("XDG_DATA_HOME", scene.root.join("data"));
    std::env::set_current_dir(&scene.root).expect("the scene is the working folder");
}

/// Call before `drop(_guard)`: dropping the guard first lets another thread into this scene's folders.
fn leave() {
    crate::common::park_env("XDG_CONFIG_HOME");
    crate::common::park_env("XDG_DATA_HOME");
    std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).expect("back to the crate folder");
}

struct Scene {
    root: PathBuf,
    url: String,
    fake: common::Fake,
}

impl Scene {
    /// The caller must hold [`ENV`]: even `std::env::temp_dir()` is read here, and the tests are threads.
    fn new(answer: &'static str, status: u16) -> Self {
        let root = std::env::temp_dir().join(format!(
            "np-sep-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("the temp folder");
        let session = naivepost::startup::session_dir(&root);
        // The split reads the decoded audio under §F1.3's lane; ffprobe is stubbed, so its bytes are only counted.
        std::fs::create_dir_all(session.join(format!("prepare/inputs/{LANE}")))
            .expect("the input folder");
        std::fs::write(
            session.join(format!("prepare/inputs/{LANE}/voice16k.wav")),
            b"pcm-bytes",
        )
        .expect("the decoded audio");
        // §F1.2's ▶ decodes from the source, so the file the row names must exist.
        std::fs::create_dir_all(session.join("sources")).expect("the sources folder");
        std::fs::write(session.join("sources/lecture.mkv"), b"mkv-bytes").expect("the recording");

        let paths = Paths {
            config_dir: root.join("cfg/naivepost"),
            data_dir: root.join("data/naivepost"),
        };
        let fake = fake_audio(answer, status);
        let url = fake.url();
        let tools = stubs(&common::temp_dir_tagged("np-sep-tools"));
        // §1: ffprobe comes from the same folder as a configured ffmpeg; these stubs stand in for both.
        let mut conf = Conf::default();
        conf.audio_server = url.clone();
        conf.ffmpeg = tools.join("ffmpeg").to_string_lossy().into_owned();
        settings::save(&paths, &conf).expect("the conf is written");
        Scene { root, url, fake }
    }

    fn project(&self, sources: Vec<Source>) {
        naivepost::project::save(
            &Project {
                sources,
                ..Project::default()
            },
            &naivepost::startup::session_dir(&self.root),
        )
        .expect("the project file");
    }

    fn tree(&self) -> Tree {
        Tree::new(naivepost::startup::session_dir(&self.root)).expect("the session tree")
    }

    fn mine(&self) -> Vec<common::Seen> {
        self.fake.seen()
    }

    /// Panics naming what is missing. Matched by path, not by a request count: a missing model adds a
    /// `GET /v1/models`, and a leg may be retried.
    fn wait_for(&self, path: &str) -> common::Seen {
        let deadline = std::time::Instant::now() + crate::common::WAIT_LIMIT;
        loop {
            if let Some(row) = self
                .mine()
                .into_iter()
                .find(|seen| seen.line().contains(path))
            {
                return row;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "no request for {path:?} reached the fake audio.cpp server within {:?}; the fake saw {:?}",
                crate::common::WAIT_LIMIT,
                self.mine()
                    .iter()
                    .map(common::Seen::line)
                    .collect::<Vec<_>>()
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

/// Stub `ffprobe` (a duration) and an `ffmpeg` that creates its output: `-c:v copy` copies the second `-i`,
/// `concat` joins the list's files, anything else copies the first `-i`; a `-` output answers volumedetect.
fn stubs(dir: &std::path::Path) -> PathBuf {
    std::fs::create_dir_all(dir).expect("the stub folder");
    for (name, script) in [
        ("ffprobe", "#!/bin/sh\necho \"12.5\"\n"),
        (
            "ffmpeg",
            r#"#!/bin/sh
last=''
for arg in "$@"; do last="$arg"; done
if [ "$last" = "-" ]; then
  echo "avg_volume: -18.0 dB" >&2
  exit 0
fi
first_input=""
second_input=""
seen=0
for arg in "$@"; do
  if [ "$arg" = "-i" ]; then
    pending=1
    continue
  fi
  if [ "${pending:-0}" = 1 ]; then
    pending=0
    seen=$((seen + 1))
    if [ "$seen" = 1 ]; then first_input="$arg"; fi
    if [ "$seen" = 2 ]; then second_input="$arg"; fi
  fi
done
case "$*" in
  *"-c:v copy"*) cp "$second_input" "$last" ;;
  *concat*)
    : > "$last"
    # The list's lines read `file <quote>/path<quote>`: cut the two apostrophes with octal escapes,
    # because an apostrophe literal would open a shell string inside this script.
    grep ^file "$first_input" | tr -d "\047" | cut -d" " -f2- | while read -r part; do
      cat "$part" >> "$last"
    done
    ;;
  *)
    if [ -f "$first_input" ]; then
      cp "$first_input" "$last"
    elif [ "$last" != "" ]; then
      printf 'STUB-AUDIO' > "$last"
    fi
    ;;
esac
"#,
        ),
    ] {
        let path = dir.join(name);
        common::write_script(&path, script).expect("the stub is written");
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .expect("the stub runs");
    }
    dir.to_path_buf()
}

/// `POST /v1/tasks/run` gets `answer` at `status`; a stem path answers the bytes named in it; others 404.
fn fake_audio(answer: &'static str, status: u16) -> common::Fake {
    common::Fake::answering(move |seen| {
        let path = seen.path.as_str();
        // Management endpoints first: a stem path lives under `/uploads/` like an upload's answer.
        if path.contains("/v1/tasks/run") {
            common::Reply::status(status, answer)
        } else if path.contains("/v1/ui/upload") {
            "{\"path\":\"/uploads/lecture.wav\"}".into()
        } else if path.contains("/v1/models") {
            MODEL_LIST.into()
        } else if path.ends_with("voice.wav") {
            "VOICE-BYTES".into()
        } else if path.contains("/uploads/") {
            "REST-BYTES".into()
        } else {
            common::Reply::status(404, "{\"error\":\"no such thing\"}")
        }
    })
}

/// The cwd's own `session.naivepost`, resolved as `run_stages::dial_task` does.
fn session_folder() -> PathBuf {
    naivepost::startup::session_dir(&std::env::current_dir().expect("a working folder"))
}

fn source(path: &str, sepvoice: bool) -> Source {
    Source {
        path: path.to_string(),
        footage: false,
        narrator: 1,
        sepvoice,
        tracks: vec![],
        sound_off: false,
        sound_from: Vec::new(),
        group: String::new(),
        clip: false,
    }
}

/// §F1.3's stem of the scene's recording, which names its decoded audio.
const LANE: &str = "lecture";

/// Only the separation stage: the frames pass belongs to another item.
fn only_separation(stages: Vec<run_stages::Stage>) -> Vec<run_stages::Stage> {
    stages
        .into_iter()
        .filter(|stage| stage.name == "separation")
        .collect()
}

/// Nothing is planned for an unticked row, and the row is a dial, not a spawn.
#[test]
fn sec_02_services_1_the_four_servers_s1_a_ticked_row_plans_a_separation_dial() {
    let mut split = Project::default();
    split.sources.push(source("sources/lecture.mkv", true));
    let stages = run_stages::plan(run::Step::Prepare, &split);
    let names: Vec<&str> = stages.iter().map(|stage| stage.name).collect();
    assert!(
        names.contains(&"separation"),
        "the tick asked for it: {names:?}"
    );
    let stage = stages
        .iter()
        .find(|stage| stage.name == "separation")
        .expect("the stage");
    assert_eq!(stage.tasks.len(), 1, "one row, one task");
    assert_eq!(
        stage.tasks[0].program,
        run_stages::AUDIO_TASK,
        "it is a dial, not a spawn"
    );
    assert_eq!(
        stage.tasks[0].args[0],
        separate_run::SEPARATE_MARK,
        "the row says which dial"
    );
    assert_eq!(
        stage.tasks[0].args[1], "sources/lecture.mkv",
        "and which recording"
    );
    assert_eq!(stage.tasks[0].args[2], "0", "and where that row is");

    let mut plain = Project::default();
    plain.sources.push(source("sources/lecture.mkv", false));
    let none = run_stages::plan(run::Step::Prepare, &plain);
    assert!(
        !none.iter().any(|stage| stage.name == "separation"),
        "nothing ticked, so nothing is asked: {:?}",
        none.iter().map(|stage| stage.name).collect::<Vec<_>>()
    );
}

#[test]
fn sec_02_services_1_the_four_servers_s1_the_separation_asks_audio_cpp_and_writes_both_halves() {
    // Everything that reads the env or cwd, scene layout included, happens inside the guard.
    let _guard = ENV.lock().expect("the env lock");
    let scene = Scene::new(
        "{\"voice\":\"/uploads/lecture/voice.wav\",\"rest\":\"/uploads/lecture/rest.wav\"}",
        200,
    );
    for name in ["NAIVEPOST_TTS_URL", "AUDIOCPP_SERVER"] {
        std::env::remove_var(name);
    }
    enter(&scene);
    scene.project(vec![source("sources/lecture.mkv", true)]);

    let mut queue = naivepost::runqueue::Queue::new();
    let mut procs = Subprocesses::default();
    let mut log: Vec<String> = Vec::new();
    let stages = run_stages::plan(
        run::Step::Prepare,
        &naivepost::project::load(&session_folder()).expect("the project"),
    );
    let stages = only_separation(stages);
    let drive = run_stages::drive_walk(
        &stages,
        &mut queue,
        || false,
        || false,
        |line| {
            log.push(line.to_string());
        },
        &mut procs,
    );
    leave();
    drop(_guard);
    assert!(
        matches!(drive, run_stages::Drive::Done { .. }),
        "the walk finished: {drive:?} / log {log:?}"
    );

    let tree = scene.tree();
    let voice = tree.split_voice(LANE);
    // The no-voice half keeps the source's container: `.mkv` for a video row (§F1.2 S5).
    let rest = tree.split_novoice(LANE, "mkv");
    assert_eq!(
        std::fs::read(&voice).ok().as_deref(),
        Some("VOICE-BYTES".as_bytes()),
        "{voice:?}"
    );
    assert_eq!(
        std::fs::read(&rest).ok().as_deref(),
        Some("REST-BYTES".as_bytes()),
        "{rest:?}"
    );
    // S7: the row became two, and the wish is cleared so the next ▶ does not split a voice off a voice.
    let after = naivepost::project::load(&naivepost::startup::session_dir(&scene.root))
        .expect("the project");
    assert_eq!(after.sources.len(), 2, "the session now holds both halves");
    assert!(
        after.sources.iter().all(|row| !row.sepvoice),
        "neither half asks again"
    );

    let upload = scene.wait_for("/v1/ui/upload");
    // The upload's `X-Audiocpp-Filename` is how §1 names the file; the task envelope says where it went.
    assert!(
        upload
            .header("x-audiocpp-filename")
            .unwrap_or_default()
            .contains("lecture"),
        "the upload named the recording it carried: {upload:?}"
    );
    let task = scene.wait_for("/v1/tasks/run");
    assert!(
        task.line().contains("POST"),
        "a task run is a POST: {}",
        task.line()
    );
    let voice_stem = scene.wait_for("/uploads/lecture/voice.wav");
    let rest_stem = scene.wait_for("/uploads/lecture/rest.wav");
    println!(
        "separation_run: stems fetched at {:?}",
        [voice_stem.line(), rest_stem.line()]
    );
    // The envelope §5 confirms: the shipped separation id, and a server path rather than a local one.
    let sent: serde_json::Value = serde_json::from_str(&task.body).expect("a JSON envelope");
    assert_eq!(
        sent["model"],
        services::SEP_MODEL,
        "the separation model §1 ships"
    );
    assert!(
        sent["request"]["audio"]
            .as_str()
            .is_some_and(|audio| audio.starts_with('/')),
        "the task names a server path, not a local one: {sent}"
    );
    assert!(
        log.iter()
            .any(|line| line.contains("split into lecture.split-novoice.mkv")),
        "the run said what the split produced: {log:?}"
    );
    // §6 names every exchange's step, so a separation is findable in `requests.tsv` by what it was.
    let ledger = std::fs::read_to_string(tree.requests_tsv()).expect("the request log");
    assert!(
        ledger
            .lines()
            .any(|row| row.split('\t').nth(2) == Some("Separate")),
        "the split left its row in the log: {ledger}"
    );
    let host = task.header("host").unwrap_or_default();
    assert!(
        host.starts_with("127.0.0.1") && scene.url == format!("http://{host}"),
        "the split asked the loopback address the settings name: {task:?} from {}",
        scene.url
    );
}

#[test]
fn sec_02_services_1_the_four_servers_s4_a_missing_separation_model_reaches_the_log_with_its_hint()
{
    let _guard = ENV.lock().expect("the env lock");
    let scene = Scene::new("{\"error\":\"model not found\"}", 404);
    for name in ["NAIVEPOST_TTS_URL", "AUDIOCPP_SERVER"] {
        std::env::remove_var(name);
    }
    enter(&scene);
    scene.project(vec![source("sources/lecture.mkv", true)]);

    let mut queue = naivepost::runqueue::Queue::new();
    let mut procs = Subprocesses::default();
    let mut log: Vec<String> = Vec::new();
    let stages = run_stages::plan(
        run::Step::Prepare,
        &naivepost::project::load(&naivepost::startup::session_dir(&scene.root))
            .expect("the project"),
    );
    let stages = only_separation(stages);
    let drive = run_stages::drive_walk(
        &stages,
        &mut queue,
        || false,
        || false,
        |line| {
            log.push(line.to_string());
        },
        &mut procs,
    );
    leave();
    drop(_guard);
    let error = match drive {
        run_stages::Drive::Failed { stage, error } => {
            assert_eq!(
                stage, "separation",
                "the separation stage is the one that failed"
            );
            error
        }
        other => panic!("a 404 on the shipped model must fail the walk, got {other:?}"),
    };
    assert!(
        error.contains("the weights install with:") && error.contains(services::SEP_MODEL),
        "the reason carries §1's install hint and names the model: {error}"
    );
}

/// §04 F1.2: an earlier split's halves move every row after it.
#[test]
fn f1_2_a_split_finds_its_row_by_the_recording_after_the_list_moved() {
    let _guard = ENV.lock().expect("the env lock");
    let scene = Scene::new(
        "{\"voice\":\"/uploads/lecture/voice.wav\",\"rest\":\"/uploads/lecture/rest.wav\"}",
        200,
    );
    for name in ["NAIVEPOST_TTS_URL", "AUDIOCPP_SERVER"] {
        std::env::remove_var(name);
    }
    enter(&scene);
    scene.project(vec![source("sources/lecture.mkv", true)]);
    let stages = only_separation(run_stages::plan(
        run::Step::Prepare,
        &naivepost::project::load(&session_folder()).expect("the project"),
    ));
    // An earlier split's halves now stand before the row the plan named at index 0.
    scene.project(vec![
        source("sources/talk.split-voice.wav", false),
        source("sources/talk.split-novoice.wav", false),
        source("sources/lecture.mkv", true),
    ]);
    let mut queue = naivepost::runqueue::Queue::new();
    let mut procs = Subprocesses::default();
    let mut log: Vec<String> = Vec::new();
    let drive = run_stages::drive_walk(
        &stages,
        &mut queue,
        || false,
        || false,
        |line| log.push(line.to_string()),
        &mut procs,
    );
    leave();
    drop(_guard);
    assert!(
        matches!(drive, run_stages::Drive::Done { .. }),
        "the split ran on lecture.mkv, not on the row now at its old index: {drive:?} / {log:?}"
    );
    let after = naivepost::project::load(&naivepost::startup::session_dir(&scene.root))
        .expect("the project");
    assert!(
        after
            .sources
            .iter()
            .any(|row| row.path.contains("lecture.split-voice")),
        "lecture.mkv was split: {:?}",
        after
            .sources
            .iter()
            .map(|row| row.path.clone())
            .collect::<Vec<_>>()
    );
}
