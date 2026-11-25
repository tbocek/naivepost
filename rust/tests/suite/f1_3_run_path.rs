//! F1.3 Per source: audio → text → word times → speakers → segments — the ▶ round trip through the real walk,
//! against a loopback audio.cpp, with ffmpeg/ffprobe stubbed so each decode and cut is read back as asked.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::common;
use common::temp_dir_created as temp_dir;
use common::temp_dir_tagged;
use naivepost::asr;
use naivepost::layout::Tree;
use naivepost::project::{Project, Source};
use naivepost::requests::{self, Word, WordsDoc};
use naivepost::run::{self, Subprocesses};
use naivepost::run_stages;
use naivepost::separate_media as media;
use naivepost::services;
use naivepost::settings::{self, Conf, Paths};
use naivepost::transcribe;

const LANE: &str = "lecture";

/// Several-chunk scenes name a qwen3 id: the ceiling comes from the conf's ASR id, not the box's `family`.
const QWEN_ASR: &str = "qwen3-asr";

/// Deliberately not `services::ALIGN_PREFERENCE`, so the aligner role, not sorting, is what chose it.
const SCENE_ALIGNER: &str = "wav2vec-align";

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// The env and working folder are process-wide; tests that move them hold this.
static ENV: Mutex<()> = Mutex::new(());

struct Scene {
    root: PathBuf,
    tools: PathBuf,
    fake: common::Fake,
    /// Per scene, not process-wide: tests run as threads, so a shared switch could answer another test's request.
    fakes: SceneFakes,
}

#[derive(Default, Clone, Copy)]
struct Arms {
    /// Answer the first N ASR requests with "no room" (`asr::retryable` accepts it).
    oom_first: usize,
    /// Empty text on every ASR request: silence on the tape, an answer and not a failure.
    no_speech: bool,
    align_fails: bool,
    /// Text and no word times: an aligner refusal is then §F1.3 S4's hard stop (`transcribe::align_outcome`).
    asr_without_times: bool,
}

impl Scene {
    /// `duration` is what the ffprobe stub answers, `silences` what silencedetect prints; empty `asr_model` is the
    /// shipped id.
    fn new(duration: &str, silences: &[(f64, f64)], asr_model: &str) -> Self {
        let root = temp_dir(&format!(
            "f13-run-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let session = naivepost::startup::session_dir(&root);
        std::fs::create_dir_all(session.join("sources")).expect("the sources folder");
        std::fs::write(session.join("sources/lecture.wav"), b"mkv-bytes").expect("the recording");
        // Roots only: `settings::paths_from` appends `naivepost`, so `cfg/naivepost` would read the real `$HOME` conf.
        let paths = Paths {
            config_dir: root.join("cfg/naivepost"),
            data_dir: root.join("data/naivepost"),
        };
        let fakes = SceneFakes::new();
        let fake = fake_audio(fakes.clone());
        let url = fake.url();
        let tools = stubs(
            &format!("{}-{}-{}", std::process::id(), duration, silences.len()),
            duration,
            silences,
        );
        let mut conf = Conf::default();
        conf.audio_server = url.clone();
        conf.ffmpeg = tools.join("ffmpeg").to_string_lossy().into_owned();
        conf.asr_model = asr_model.to_string();
        settings::save(&paths, &conf).expect("the conf is written");
        Scene {
            root,
            tools,
            fake,
            fakes,
        }
    }

    fn arm_oom(&self, count: usize) {
        self.fakes.arms.lock().expect("the arms lock").oom_first = count;
    }

    fn arm_asr_without_times(&self) {
        self.fakes
            .arms
            .lock()
            .expect("the arms lock")
            .asr_without_times = true;
    }

    fn arm_no_speech(&self) {
        self.fakes.arms.lock().expect("the arms lock").no_speech = true;
    }

    fn arm_align_fails(&self) {
        self.fakes.arms.lock().expect("the arms lock").align_fails = true;
    }

    /// Forget the piece counts and diarizer script, so the next walk's Nth ask is piece N-1 of this recording.
    fn reset_pieces(&self) {
        self.fakes.reset();
    }

    /// Decode as §F1.3 S1 does, so the `asr/` a walk leaves belongs to the ASR stage alone.
    fn decode(&self) {
        let tree = self.tree();
        let paths = Paths {
            config_dir: self.root.join("cfg/naivepost"),
            data_dir: self.root.join("data/naivepost"),
        };
        let conf = settings::read(&paths).unwrap_or_default();
        let source = self.root.join("session.naivepost/sources/lecture.wav");
        naivepost::decode_audio::ensure(&tree, LANE, &source, &conf.ffmpeg, &mut |_| ())
            .expect("the stub decode writes the pcm");
    }

    /// The conf's ASR id decides the chunk ceiling; call after `enter()`.
    fn set_asr_model(&self, id: &str) {
        let paths = Paths {
            config_dir: self.root.join("cfg/naivepost"),
            data_dir: self.root.join("data/naivepost"),
        };
        let mut conf = settings::read(&paths).unwrap_or_default();
        conf.asr_model = id.to_string();
        settings::save(&paths, &conf).expect("the conf is rewritten");
    }

    /// One recording row; SPEAKS ONLY follows [`VOICE_ON`], since with it off there is no speech task to walk.
    fn project(&self) {
        let source = Source {
            path: "sources/lecture.wav".to_string(),
            footage: false,
            narrator: 0,
            sepvoice: VOICE_ON.load(Ordering::SeqCst) != 0,
            tracks: vec![],
            sound_off: false,
            sound_from: Vec::new(),
            group: String::new(),
            clip: false,
        };
        naivepost::project::save(
            &Project {
                sources: vec![source],
                ..Project::default()
            },
            &naivepost::startup::session_dir(&self.root),
        )
        .expect("the project file");
    }

    fn tree(&self) -> Tree {
        Tree::new(naivepost::startup::session_dir(&self.root)).expect("the session tree")
    }

    /// `XDG_CONFIG_HOME` for the settings, the working folder for the session.
    fn enter(&self) {
        std::env::set_var("XDG_CONFIG_HOME", self.root.join("cfg"));
        std::env::set_var("XDG_DATA_HOME", self.root.join("data"));
        std::env::set_current_dir(&self.root).expect("the scene is the working folder");
    }

    /// The speech stage only: frames, describe and fix fail on a one-file scene.
    fn stages(&self) -> Vec<run_stages::Stage> {
        let project = naivepost::project::load(&naivepost::startup::session_dir(&self.root))
            .expect("the project");
        run_stages::plan(run::Step::Prepare, &project)
            .into_iter()
            .filter(|stage| stage.name == "speech")
            .collect()
    }

    fn walk(&self) -> Vec<String> {
        let (drive, log) = self.walk_drive();
        assert!(
            matches!(drive, run_stages::Drive::Done { .. }),
            "the walk finished: {drive:?} / log {log:?}"
        );
        log
    }

    fn walk_fail(&self) -> Vec<String> {
        let (drive, mut log) = self.walk_drive();
        run_stages::say_outcome(&drive, |line| log.push(line.to_string()));
        log
    }

    fn walk_drive(&self) -> (run_stages::Drive, Vec<String>) {
        let mut queue = naivepost::runqueue::Queue::new();
        let mut procs = Subprocesses::default();
        let mut log: Vec<String> = Vec::new();
        let stages = self.stages();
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
        (drive, log)
    }

    fn mine(&self) -> Vec<common::Seen> {
        self.fake.seen()
    }

    /// Every `POST /v1/tasks/run` in answer order; the order is what two tests check.
    fn tasks(&self) -> Vec<common::Seen> {
        self.mine()
            .into_iter()
            .filter(|seen| seen.line().contains("/v1/tasks/run"))
            .collect()
    }

    /// Each request's task by its model id: the envelope has no task field, and the fake serves one id per role.
    fn task_order(&self) -> Vec<&'static str> {
        self.tasks()
            .iter()
            .map(|seen| {
                if seen.body.contains(SCENE_ALIGNER) {
                    "align"
                } else if seen.body.contains(services::DIAR_MODEL) {
                    "diarize"
                } else {
                    "asr"
                }
            })
            .collect()
    }
}

fn leave() {
    crate::common::park_env("XDG_CONFIG_HOME");
    crate::common::park_env("XDG_DATA_HOME");
    std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).expect("back to the crate folder");
}

/// Walks a scene expected to fail, the diarizer's answers queued after `reset_pieces` has cleared the queue.
fn walk_scene_failing_queued(scene: &Scene, answers: &[&'static str]) -> Vec<String> {
    let _guard = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for name in ["NAIVEPOST_TTS_URL", "AUDIOCPP_SERVER"] {
        std::env::remove_var(name);
    }
    scene.reset_pieces();
    voice_on(true);
    for answer in answers {
        scene.queue_diar(answer);
    }
    scene.enter();
    scene.project();
    let log = scene.walk_fail();
    leave();
    voice_on(false);
    log
}

fn walk_scene(scene: &Scene) -> Vec<String> {
    walk_scene_queued(scene, &[])
}

fn walk_scene_queued(scene: &Scene, answers: &[&'static str]) -> Vec<String> {
    let _guard = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for name in ["NAIVEPOST_TTS_URL", "AUDIOCPP_SERVER"] {
        std::env::remove_var(name);
    }
    scene.reset_pieces();
    voice_on(true);
    for answer in answers {
        scene.queue_diar(answer);
    }
    scene.enter();
    scene.project();
    let log = scene.walk();
    leave();
    voice_on(false);
    log
}

/// `ffprobe` answers `duration`; `ffmpeg` logs each argv to `argv.log`, prints silencedetect pairs on stderr (as
/// ffmpeg does), and otherwise creates its last argument from its first input.
fn stubs(tag: &str, duration: &str, silences: &[(f64, f64)]) -> PathBuf {
    // A distinct folder per call: `common::temp_dir` keys on pid + tag, so the next scene would delete these.
    let dir = temp_dir_tagged(&format!("np-f13-tools-{tag}"));
    let probe = dir.join("ffprobe");
    common::write_script(&probe, format!("#!/bin/sh\necho \"{duration}\"\n"))
        .expect("the probe stub");
    let report: String = silences
        .iter()
        .map(|(start, end)| {
            format!("echo \"silence_start: {start}\" >&2\necho \"silence_end: {end}\" >&2\n")
        })
        .collect();
    let ffmpeg = dir.join("ffmpeg");
    // A real silent wav: §F1.11's envelope reader parses `voice16k.wav`, so placeholder bytes would stop the row.
    std::fs::write(
        dir.join("silence.wav"),
        crate::common::silent_wav_bytes(20.0),
    )
    .expect("the stub's silence");
    common::write_script(
        &ffmpeg,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"{dir}/argv.log\"\ncase \"$*\" in\n  *silencedetect*)\n{report}  exit 0\n    ;;\nesac\nlast=''\nfor a in \"$@\"; do last=\"$a\"; done\nfirst=''\nseen=0\npending=0\nfor a in \"$@\"; do\n  if [ \"$a\" = \"-i\" ]; then pending=1; continue; fi\n  if [ \"$pending\" = 1 ]; then pending=0; seen=$((seen+1)); [ \"$seen\" = 1 ] && first=\"$a\"; fi\ndone\nif [ -f \"{dir}/silence.wav\" ]; then cp \"{dir}/silence.wav\" \"$last\"; elif [ -f \"$first\" ]; then cp \"$first\" \"$last\"; else printf 'STUB-AUDIO' > \"$last\"; fi\n[ -f \"$last\" ]\n",
            dir = dir.display(),
            report = report
        ),
    )
    .expect("the ffmpeg stub");
    for tool in [&probe, &ffmpeg] {
        std::fs::set_permissions(tool, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .expect("the stub runs");
    }
    dir
}

fn calls(tools: &Path) -> Vec<String> {
    std::fs::read_to_string(tools.join("argv.log"))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

/// The fake audio.cpp: `/v1/models` serves all three roles, then `/v1/ui/upload` and `/v1/tasks/run`; else 404.
fn fake_audio(fakes: SceneFakes) -> common::Fake {
    common::Fake::answering(move |seen| {
        // audio.cpp refuses an upload whose WAV header does not hold up; a lossy text copy fails here, as for real.
        let (code, payload) =
            if seen.path.contains("/v1/ui/upload") && !well_formed_wav(&seen.bytes) {
                (
                    500,
                    r#"{"error":{"message":"invalid WAV RIFF header","type":"server_error"}}"#
                        .to_string(),
                )
            } else {
                route(&fakes, &seen.path, &seen.body)
            };
        common::Reply::status(code, payload)
    })
}

/// One chunk's words in the chunk's own seconds; `asr::shift` moves them by its edge afterwards.
fn words_chunk(chunk: usize) -> String {
    let base = chunk * 2;
    format!(
        "{{\"text\":\"word{c} one{c}\",\"words\":[{{\"word\":\"word{c}\",\"start_sample\":{},\"end_sample\":{}}}]}}",
        base * 16000 + 1600,
        base * 16000 + 3200,
        c = chunk
    )
}

fn text_only_chunk(chunk: usize) -> String {
    format!("{{\"text\":\"word{c} one{c}\"}}", c = chunk)
}

/// The same words at the same seconds, so `align::restore` and the segments agree with the ASR.
fn words_aligned(chunk: usize) -> String {
    words_chunk(chunk)
}

/// RIFF size = file length − 8: what a WAV reader checks first.
fn well_formed_wav(bytes: &[u8]) -> bool {
    bytes.len() >= 12
        && &bytes[0..4] == b"RIFF"
        && &bytes[8..12] == b"WAVE"
        && u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize + 8 == bytes.len()
}

fn route(fakes: &SceneFakes, path: &str, body: &str) -> (u16, String) {
    if path.contains("/v1/models") {
        return (
            200,
            format!(
                "{{\"data\":[{{\"id\":\"{QWEN_ASR}\",\"family\":\"qwen3\",\"task\":\"asr\"}},{{\"id\":\"{SCENE_ALIGNER}\",\"task\":\"align\"}},{{\"id\":\"{}\",\"task\":\"diarize\"}}]}}",
                services::DIAR_MODEL
            ),
        );
    }
    if path.contains("/v1/ui/upload") {
        return (200, "{\"path\":\"/uploads/lecture.wav\"}".to_string());
    }
    if !path.contains("/v1/tasks/run") {
        return (404, "{\"error\":\"no such thing\"}".to_string());
    }
    let arms = *fakes.arms.lock().expect("the arms lock");
    if body.contains(services::DIAR_MODEL) {
        let asks = fakes.diar_asks.fetch_add(1, Ordering::SeqCst);
        return diar_answer_for(fakes, asks + 1);
    }
    if body.contains(SCENE_ALIGNER) {
        let chunk = fakes.windows.fetch_add(1, Ordering::SeqCst);
        if arms.align_fails {
            return (
                500,
                "{\"error\":\"the aligner model is not loaded\"}".to_string(),
            );
        }
        return (200, words_aligned(chunk));
    }
    if arms.asr_without_times {
        return (
            200,
            text_only_chunk(fakes.chunks.fetch_add(1, Ordering::SeqCst)),
        );
    }
    // Counted on requests, not pieces: a failed chunk never reaches the piece counter.
    if arms.oom_first != 0 {
        let asked = fakes.asr_asks.fetch_add(1, Ordering::SeqCst);
        if asked < arms.oom_first {
            return (500, "{\"error\":\"CUDA out of memory\"}".to_string());
        }
    }
    if arms.no_speech {
        // Empty text is how a server says nothing was heard; `asr_answer` would refuse no text and no times.
        return (200, "{\"text\":\"\"}".to_string());
    }
    (
        200,
        words_chunk(fakes.chunks.fetch_add(1, Ordering::SeqCst)),
    )
}

/// One scene's answer state, shared with its fake's thread. The diarizer is scripted as a queue in rung order,
/// since the envelope does not name the window being asked about.
#[derive(Clone)]
struct SceneFakes {
    arms: Arc<std::sync::Mutex<Arms>>,
    chunks: Arc<AtomicUsize>,
    windows: Arc<AtomicUsize>,
    asr_asks: Arc<AtomicUsize>,
    diar_asks: Arc<AtomicUsize>,
    diar_queue: Arc<Mutex<Vec<(&'static str, String)>>>,
    diar_replies: Arc<Mutex<Vec<&'static str>>>,
}

impl SceneFakes {
    fn new() -> Self {
        SceneFakes {
            arms: Arc::new(std::sync::Mutex::new(Arms::default())),
            chunks: Arc::new(AtomicUsize::new(0)),
            windows: Arc::new(AtomicUsize::new(0)),
            asr_asks: Arc::new(AtomicUsize::new(0)),
            diar_asks: Arc::new(AtomicUsize::new(0)),
            diar_queue: Arc::new(Mutex::new(Vec::new())),
            diar_replies: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn reset(&self) {
        for counter in [&self.chunks, &self.windows, &self.asr_asks, &self.diar_asks] {
            counter.store(0, Ordering::SeqCst);
        }
        self.diar_queue
            .lock()
            .expect("the reply queue lock")
            .clear();
        self.diar_replies
            .lock()
            .expect("the reply log lock")
            .clear();
    }
}

/// Diarizer answers: `"many"` (eight voices, more than any rung places), `"two"` (every rung plans), `"refusal"`
/// (no `turns`: the model's own failure). Queue them through the `_queued` walkers, after `reset_pieces`.
impl Scene {
    fn queue_diar(&self, answer: &'static str) {
        self.fakes
            .diar_queue
            .lock()
            .expect("the reply queue lock")
            .push((answer, self.payload_for(answer)));
    }

    fn diar_record(&self) -> Vec<&'static str> {
        self.fakes
            .diar_replies
            .lock()
            .expect("the reply log lock")
            .clone()
    }

    fn payload_for(&self, answer: &'static str) -> String {
        match answer {
            "many" => diar_voices(0.0, 25.0, 8),
            "refusal" => "{\"detail\":\"no turns here\"}".to_string(),
            _ => diar_two_voices(5.6),
        }
    }
}

/// Walks a SPEAKS ONLY row with the ASR id `id`, written to the conf after `enter()`; `fail` expects an error ending.
fn walk_scene_asr(scene: &Scene, id: &'static str, fail: bool) -> Vec<String> {
    walk_scene_armed(scene, id, fail, 0, false, false, false)
}

/// `walk_scene_asr` with arms set after `reset_pieces`. `decode` makes `voice16k.wav` first, so the decode's
/// `-ss 0 -t 140` is not counted as a cut and `asr/` holds only what the stage left.
fn walk_scene_armed(
    scene: &Scene,
    id: &'static str,
    fail: bool,
    oom_first: usize,
    no_speech: bool,
    align_fails: bool,
    decode: bool,
) -> Vec<String> {
    // `Scene::project` reads VOICE_ON when it writes the row, so it is armed first.
    let _guard = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for name in ["NAIVEPOST_TTS_URL", "AUDIOCPP_SERVER"] {
        std::env::remove_var(name);
    }
    scene.reset_pieces();
    voice_on(true);
    if oom_first != 0 {
        scene.arm_oom(oom_first);
    }
    if no_speech {
        scene.arm_no_speech();
    }
    if align_fails {
        scene.arm_align_fails();
    }
    scene.enter();
    scene.set_asr_model(id);
    scene.project();
    if decode {
        scene.decode();
    }
    let log = if fail {
        scene.walk_fail()
    } else {
        scene.walk()
    };
    leave();
    voice_on(false);
    log
}

/// The `/v1/tasks/run` bodies naming neither the aligner nor the diarizer, in arrival order.
fn asr_requests(scene: &Scene) -> Vec<String> {
    scene
        .tasks()
        .into_iter()
        .map(|seen| seen.body)
        .filter(|body| !body.contains(SCENE_ALIGNER) && !body.contains(services::DIAR_MODEL))
        .collect()
}

/// Cuts are `-ss <from> -t <span>` pairs; `-ss` alone would also match the S1 decode and count one too many.
fn cut_calls(tools: &Path) -> Vec<String> {
    calls(tools)
        .into_iter()
        .filter(|line| {
            line.split(" -ss ").nth(1).is_some_and(|rest| {
                rest.starts_with(|c: char| c.is_ascii_digit()) && line.contains("-t ")
            })
        })
        .collect()
}

/// Told apart by output path: each stage cuts into its own scratch (`asr/cNN.wav`, `align/`, `diar/`).
fn asr_cut_calls(tools: &Path) -> Vec<String> {
    cut_calls(tools)
        .into_iter()
        .filter(|line| line.contains("/asr/c"))
        .collect()
}

/// Whether `Scene::project` ticks SPEAKS ONLY; off for the F1.3 scenes, which are about the cut.
static VOICE_ON: AtomicUsize = AtomicUsize::new(0);

/// Walkers clear it on the way out, or the next test to walk would be ticked.
fn voice_on(on: bool) {
    VOICE_ON.store(usize::from(on), Ordering::SeqCst);
}

/// Two voices of 4.9 s and 5.0 s: anchor-length, yet under the smallest rung's anchor, so the first rung plans.
fn diar_reply() -> String {
    // Inside the first 13 s, so each voice is fully inside every window the ladder can ask about.
    diar_two_voices(4.9)
}

/// Answers front-first from the queue, recording each label in `DIAR_REPLIES`; empty, the ordinary reply.
fn diar_answer_for(fakes: &SceneFakes, _ask: usize) -> (u16, String) {
    let (label, payload) = {
        let mut queue = fakes.diar_queue.lock().expect("the reply queue lock");
        if queue.is_empty() {
            ("turns", diar_reply())
        } else {
            queue.remove(0)
        }
    };
    fakes
        .diar_replies
        .lock()
        .expect("the reply log lock")
        .push(label);
    (200, payload)
}

#[test]
fn f1_3_s1_the_walk_decodes_then_passes_the_recording_through_the_servers() {
    let scene = Scene::new("20.0", &[], "");
    let log = walk_scene(&scene);
    let tree = scene.tree();

    let argv = calls(&scene.tools);
    assert!(
        argv.iter()
            .any(|line| line.contains("-ar 16000") && line.contains("-ac 1")),
        "the decode asked for mono 16 kHz: {argv:?}"
    );
    assert!(
        argv.iter().any(|line| line.contains("silencedetect")),
        "quiet was measured: {argv:?}"
    );

    // An upload precedes every ask (a task may only name an uploaded path, §1), named by `X-Audiocpp-Filename`.
    let mine = scene.mine();
    let uploads: Vec<&common::Seen> = mine
        .iter()
        .filter(|seen| seen.line().contains("/v1/ui/upload"))
        .collect();
    let tasks = scene.tasks();
    assert_eq!(
        uploads.len(),
        tasks.len(),
        "every ask had its own upload ahead of it"
    );
    assert!(
        uploads.iter().any(|seen| {
            seen.header("x-audiocpp-filename")
                .is_some_and(|name| name.starts_with('c'))
        }),
        "the upload named the chunk it carried: {:?}",
        uploads
            .iter()
            .map(|seen| seen.header("x-audiocpp-filename"))
            .collect::<Vec<_>>()
    );
    // The ASR id on the wire is the conf's (`services::asr_model`, default the shipped id), not the box's list.
    assert!(
        tasks
            .iter()
            .any(|seen| seen.body.contains(services::ASR_MODEL)),
        "the ASR was asked: {:?}",
        tasks
            .iter()
            .map(|seen| seen.body.clone())
            .collect::<Vec<_>>()
    );
    assert!(
        tasks.iter().any(|seen| seen.body.contains(SCENE_ALIGNER)),
        "the aligner was asked"
    );
    assert!(
        tasks
            .iter()
            .any(|seen| seen.body.contains(services::DIAR_MODEL)),
        "the diarizer was asked"
    );

    // Each file is also its step's resume marker.
    assert!(tree.words_json(LANE).exists(), "words.json");
    assert!(tree.asrchunks_json(LANE).exists(), "asrchunks.json");
    assert!(tree.turns_json(LANE).exists(), "turns.json");
    assert!(tree.transcript_tsv(LANE).exists(), "transcript.tsv");
    assert!(tree.transcript_srt(LANE).exists(), "transcript.srt");
    let tsv = std::fs::read_to_string(tree.transcript_tsv(LANE)).expect("the transcript");
    // A 20 s take is one chunk with one word, so S6 makes one segment and one speaker.
    assert!(
        tsv.contains("SPEAKER_00"),
        "the speaker came from the turns: {tsv}"
    );

    assert!(
        log.iter()
            .any(|line| line == ">>> [lecture] 20.0 s of audio"),
        "S1's line: {log:?}"
    );
    assert!(
        log.iter()
            .any(|line| line.ends_with(" segments") && line.starts_with(">>> [lecture] ")),
        "S6's count: {log:?}"
    );
}

/// The aligner places the ASR's words, so it is asked only after `words.json` exists, with the ASR's text.
#[test]
fn f1_3_s4_alignment_is_asked_after_the_asr_wrote_its_words() {
    let scene = Scene::new("20.0", &[], "");
    walk_scene(&scene);

    let order = scene.task_order();
    let asr_at = order
        .iter()
        .position(|kind| *kind == "asr")
        .expect("the ASR was asked");
    let align_at = order
        .iter()
        .position(|kind| *kind == "align")
        .expect("the aligner was asked");
    assert!(
        asr_at < align_at,
        "the aligner is asked after the ASR, not before: {order:?}"
    );
    // Asked with the ASR's own text: `{"model","request":{"audio","text","language"}}`.
    let align = scene
        .tasks()
        .into_iter()
        .find(|seen| seen.body.contains(SCENE_ALIGNER))
        .expect("asked");
    let sent: serde_json::Value = serde_json::from_str(&align.body).expect("the envelope is JSON");
    // Its numbers said as words (F1.5 S4): "word0 one0" goes out as the aligner can hear it.
    assert_eq!(
        sent["request"]["text"].as_str(),
        Some(
            naivepost::spoken_numbers::spell("word0 one0", "en")
                .0
                .as_str()
        ),
        "the aligner was given the transcript, not an empty string: {sent}"
    );
}

/// `words.aligned.json` is the aligner's own write; without it the cut would keep the ASR's times.
#[test]
fn f1_3_s4_words_aligned_json_is_the_aligners_answer() {
    let scene = Scene::new("20.0", &[], "");
    walk_scene(&scene);
    let tree = scene.tree();
    assert!(
        tree.words_aligned_json(LANE).exists(),
        "the aligner's answer is on disk"
    );
    let aligned = requests::read_aligned(&tree, LANE)
        .expect("readable")
        .expect("present");
    assert!(!aligned.words.is_empty(), "and it holds words: {aligned:?}");
}

/// `words.json` on disk means the ASR is not asked again: its existence, since a silent take writes one too.
#[test]
fn f1_3_s3_an_existing_words_json_skips_the_asr_request() {
    let scene = Scene::new("20.0", &[], "");
    let tree = scene.tree();
    requests::write_words(
        &tree,
        LANE,
        &WordsDoc {
            text: "already here".into(),
            words: vec![Word {
                word: "here".into(),
                start_sample: 1600,
                end_sample: 3200,
            }],
        },
    )
    .expect("words.json");

    let log = walk_scene(&scene);
    assert!(
        !scene.task_order().contains(&"asr"),
        "the ASR was asked anyway: {:?}",
        scene.task_order()
    );
    assert!(
        log.iter()
            .any(|line| line == ">>> [lecture] ASR already done"),
        "it said why: {log:?}"
    );
}

/// The walk asks for the envelope under the lane key the edge rules read it back with (§01 §6's rate).
#[test]
fn f1_11_s1_a_prepare_press_leaves_a_wave_cache_behind() {
    let scene = Scene::new("20.0", &[], "");
    // The ASR is already done, so the envelope runs on its own resume rule, dialling no model.
    let tree = scene.tree();
    requests::write_words(
        &tree,
        LANE,
        &WordsDoc {
            text: "already here".into(),
            words: vec![Word {
                word: "here".into(),
                start_sample: 1600,
                end_sample: 3200,
            }],
        },
    )
    .expect("words.json");
    scene.decode();

    assert!(
        !tree.wave(LANE).exists(),
        "nothing measured before the press"
    );
    let log = walk_scene(&scene);

    assert!(
        log.iter()
            .any(|line| line == &naivepost::wave_build::measuring_log("lecture")),
        "the walk announced the measurement: {log:?}"
    );
    assert!(tree.wave(LANE).exists(), "the press left a wave cache");
    let source = scene.root.join("session.naivepost/sources/lecture.wav");
    let meta = std::fs::metadata(&source).expect("the recording");
    let mtime = meta
        .modified()
        .expect("a time")
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after the epoch")
        .as_secs() as i64;
    let read = naivepost::wave::read(&tree, LANE, meta.len() as i64, mtime)
        .expect("readable")
        .expect("stamped against this very recording");
    assert_eq!(
        read.hz,
        naivepost::wave_build::PEAK_HZ,
        "the rate §01 §6 names"
    );
    assert_eq!(read.chans.len(), 1, "folded from the mono decode");
    assert!(!read.chans[0].is_empty(), "and it holds buckets");
}

/// The ffprobe stub answers 1.0 s, under `P.policy.minTakeSeconds`: written up as silence.
#[test]
fn f1_3_s2_a_take_under_min_take_seconds_asks_no_server() {
    let scene = Scene::new("1.0", &[], "");
    let log = walk_scene(&scene);
    assert!(
        log.iter()
            .any(|line| line.contains("a start/stop, not a take")),
        "the short take was named: {log:?}"
    );
    assert!(
        scene.tasks().is_empty(),
        "nothing was asked of audio.cpp: {:?}",
        scene.mine()
    );
    let tree = scene.tree();
    assert!(tree.words_json(LANE).exists() && tree.turns_json(LANE).exists());
}

/// A 200 s take at qwen3's 60 s ceiling: the cut's `-ss` is the silence's midpoint, not the even edge beside it.
#[test]
fn f1_3_s3_chunks_cut_at_a_silence_not_on_the_clock() {
    assert_eq!(asr::chunk_limit(QWEN_ASR), asr::CHUNK_QWEN);
    // `cut_points(200, _, 60, 20)` steps every 40 s and reaches 10 s, so the 40.2 midpoint replaces the 40 edge.
    let scene = Scene::new("200.0", &[(39.8, 40.6)], QWEN_ASR);
    // SPEAKS ONLY ticked, as by every walker here: an unticked row would cut nothing.
    walk_scene(&scene);

    let argv = calls(&scene.tools);
    let cuts: Vec<&String> = argv.iter().filter(|line| line.contains("asr/c")).collect();
    assert!(
        cuts.len() > 1,
        "a 200 s take is more than one request: {argv:?}"
    );
    assert!(
        cuts.iter().any(|line| line.contains("-ss 40.2")),
        "the cut slid into the silence instead of landing on 40: {cuts:?}"
    );
    let tasks = scene.tasks();
    assert!(
        tasks
            .iter()
            .filter(|seen| seen.body.contains(QWEN_ASR))
            .count()
            > 1,
        "each piece was asked about on its own: {tasks:?}"
    );
    // Words from later chunks too (chunk N answers `wordN`); this geometry gives edges 0 / 40.2 / 100.2 / 200.
    let tsv = std::fs::read_to_string(scene.tree().transcript_tsv(LANE)).expect("the transcript");
    assert!(
        tsv.contains("word0") && tsv.contains("word1") && tsv.contains("word2"),
        "the pieces were joined, not truncated: {tsv}"
    );
}

/// `turns.json` is the diarization step's resume marker, including the `[]` of a session with nobody speaking.
#[test]
fn f1_3_s5_turns_already_on_disk_ask_the_diarizer_nothing() {
    let scene = Scene::new("20.0", &[], "");
    let tree = scene.tree();
    std::fs::create_dir_all(tree.input_dir(LANE)).expect("the input folder");
    std::fs::write(tree.turns_json(LANE), "[]").expect("turns.json");

    walk_scene(&scene);
    assert!(
        !scene.task_order().contains(&"diarize"),
        "the diarizer was asked over existing turns: {:?}",
        scene.task_order()
    );
    assert!(
        scene.task_order().contains(&"asr"),
        "the rest of the pass still went: {:?}",
        scene.task_order()
    );
}

/// Pairs become spans, a start with no end is dropped (an invented end would move a cut), chatter folds away.
#[test]
fn f1_3_s5_fold_spans_pairs_the_detector_report() {
    let report = concat!(
        "size=N/A time=00:00:20.00 bitrate=N/A speed=1e+03x\n",
        "[silencedetect @ 0x7f] silence_start: 59.8\n",
        "[silencedetect @ 0x7f] silence_end: 60.2 | silence_duration: 0.4\n",
        "frame=  500 fps=300 q=0.0 size=N/A\n",
        "[silencedetect @ 0x7f] silence_start: 100.0\n",
        "[silencedetect @ 0x7f] silence_end: 101.5 | silence_duration: 1.5\n",
    );
    assert_eq!(
        media::fold_spans(report),
        vec![
            asr::Silence {
                start: 59.8,
                end: 60.2
            },
            asr::Silence {
                start: 100.0,
                end: 101.5
            }
        ]
    );
    let shuffled = "silence_start: 10.0\nsilence_end: 11.0\nsilence_start: 2.0\nsilence_end: 3.0\n";
    assert_eq!(
        media::fold_spans(shuffled).first().map(|s| s.start),
        Some(2.0)
    );
    assert!(
        media::fold_spans("silence_start: 640\n").is_empty(),
        "an unmeasured gap is not a silence"
    );
    assert!(
        media::fold_spans("frame=  100 fps=30\n").is_empty(),
        "chatter alone is no silence"
    );
}

/// `voices` voices heard across `from..to`, in window-relative seconds. Each anchors `anchor_per(to - from)`,
/// so what refuses a rung is voices × anchor against the rung's width, not the count alone.
fn diar_voices(from: f64, to: f64, voices: usize) -> String {
    let start = (from * 16_000.0) as u64;
    let end = (to * 16_000.0) as u64;
    let entries: Vec<String> = (0..voices)
        .map(|voice| {
            format!("{{\"start_sample\":{start},\"end_sample\":{end},\"speaker_id\":{voice}}}")
        })
        .collect();
    format!("{{\"turns\":[{}]}}", entries.join(","))
}

/// Two `seconds`-long voices inside the first 13 s, so no rung's edge clips one (`diarize::plan` clips to the
/// window) and a window's room turns on `anchor_per(w)` alone.
fn diar_two_voices(seconds: f64) -> String {
    let edges = |from: f64| {
        (
            (from * 16_000.0) as u64,
            ((from + seconds) * 16_000.0) as u64,
        )
    };
    let (a0, a1) = edges(0.5);
    let (b0, b1) = edges(8.0);
    format!(
        "{{\"turns\":[{{\"start_sample\":{a0},\"end_sample\":{a1},\"speaker_id\":0}},\
         {{\"start_sample\":{b0},\"end_sample\":{b1},\"speaker_id\":1}}]}}"
    )
}

/// At 25 s two voices anchor 12.5 s and leave 11.5 s (`AnchorTooLong`); at 45 s they leave 21.5 s, which plans.
#[test]
fn f1_3_s5_two_voices_in_a_25s_window_leave_nothing_to_place() {
    let parse = |reply: String| {
        naivepost::audio_task::diar_answer(
            &serde_json::from_str::<serde_json::Value>(&reply).expect("json"),
        )
        .expect("turns")
    };
    // A 25 s rung of a 30 s take: two windows, both answered with two voices across them.
    let crowded: Vec<Vec<_>> = vec![
        parse(diar_voices(0.0, 25.0, 2)),
        parse(diar_voices(0.0, 25.0, 2)),
    ];
    assert!(matches!(
        naivepost::diarize::plan(30.0, 25.0, &[(0.0, 25.0), (16.7, 30.0)], &crowded),
        naivepost::diarize::Scan::AnchorTooLong { .. }
    ));
    assert!(matches!(
        naivepost::diarize::plan(
            30.0,
            45.0,
            &[(0.0, 30.0)],
            &[parse(diar_voices(0.0, 30.0, 2))]
        ),
        naivepost::diarize::Scan::Planned { .. }
    ));
}

/// `turns.json` is written from the serving rung's turns. The rung-by-rung move is checked on `diar_scan::run`
/// below: one recording's reply cannot starve one rung and feed another.
#[test]
fn f1_3_s5_the_ladder_stops_at_the_first_rung_that_fits() {
    // A 25 s take: every rung has exactly one window, so pass 1 is one request.
    let scene = Scene::new("25.0", &[], "");
    let log = walk_scene_queued(&scene, &["two", "two"]);
    let tree = scene.tree();

    // Two 5.6 s voices leave plenty, so the 90 s rung serves; one window has nothing to link, so no pass 2.
    assert_eq!(
        scene.diar_record(),
        vec!["two"],
        "one rung, one window, one ask: {log:?}"
    );
    assert!(
        log.iter().any(|line| line.contains("finding voices 1/1"))
            && log
                .iter()
                .any(|line| line.contains("speakers: 2 voice(s), 1 window(s) linked"))
            && !log.iter().any(|line| line.contains("placing speakers")),
        "pass 1 logged its count and the linking is said: {log:?}"
    );
    let turns = naivepost::requests::read_turns(&tree, LANE).expect("turns.json was written");
    let voices: Vec<u32> = turns.iter().map(|turn| turn.speaker_id).collect();
    assert_eq!(voices, vec![0, 1], "the two voices pass 1 heard: {turns:?}");
    assert!(
        tree.transcript_tsv(LANE).exists(),
        "and the pass finished: {log:?}"
    );
}

/// Parsed through `audio_task::diar_answer`, the same door the walk reads.
fn turns_of(reply: String) -> Vec<naivepost::requests::Turn> {
    naivepost::audio_task::diar_answer(
        &serde_json::from_str::<serde_json::Value>(&reply).expect("json"),
    )
    .expect("a diarizer answer")
}

/// Driven on `diar_scan::run`, where per-rung answers are scriptable; a 100 s take outlasts the 45 s rung.
#[test]
fn f1_3_s5_the_ladder_asks_the_next_rung_when_one_refuses() {
    let asks = std::cell::Cell::new(0usize);
    let rung = naivepost::diar_scan::run(
        100.0,
        services::DIAR_MODEL,
        LANE,
        |windows| {
            let which = asks.get();
            asks.set(which + 1);
            // Rung one: eight voices, 96 s of anchor against 90 s. Rung two: two short voices, which plans.
            if which == 0 {
                return Ok(windows
                    .iter()
                    .map(|(from, to)| turns_of(diar_voices(*from, *to, 8)))
                    .collect());
            }
            Ok(windows
                .iter()
                .map(|_| turns_of(diar_two_voices(5.6)))
                .collect())
        },
        // Only which rung served is checked here, so pass 2 answers nothing.
        |_, _| Ok(vec![]),
        |_| (),
    )
    .expect("a rung plans");

    assert_eq!(
        asks.get(),
        2,
        "the refused rung was asked, then the next one down"
    );
    assert_eq!(rung.window, 45.0, "the walk settled on the 45 s rung");
    // Three 45 s windows over 100 s, so each voice comes back once per window it was heard in.
    let voices: Vec<u32> = rung.turns.iter().map(|turn| turn.speaker_id).collect();
    assert_eq!(
        voices,
        vec![0, 1],
        "and kept the answers of the rung that served, once (its windows are linked), not the refused one's eight"
    );
}

/// No turns must mean nobody spoke, so every rung refusing is an `Err`, not an empty list.
#[test]
fn f1_3_s5_the_ladder_gives_up_and_names_the_model_when_no_rung_fits() {
    let asks = std::cell::Cell::new(0usize);
    let failed = naivepost::diar_scan::run(
        100.0,
        services::DIAR_MODEL,
        LANE,
        |windows| {
            asks.set(asks.get() + 1);
            // 8 × min(12, w/4) of anchor: 96 s against 90, 90 against 45, 50 against 25.
            Ok(windows
                .iter()
                .map(|(from, to)| turns_of(diar_voices(*from, *to, 8)))
                .collect())
        },
        |_, _| Ok(vec![]),
        |_| (),
    )
    .expect_err("no rung can hold eight voices' anchor across a whole window");

    assert_eq!(
        asks.get(),
        naivepost::diarize::ladder().len(),
        "every rung of the ladder was asked"
    );
    assert!(
        failed.contains(services::DIAR_MODEL),
        "the failure names the diarization model: {failed}"
    );
}

/// The walk reports the model and reason, writes no transcript and leaves `turns.json` absent.
#[test]
fn f1_3_s5_a_diarization_that_never_fits_fails_the_walk_and_names_the_model() {
    // 100 s, not 25: on a short take every rung measures the same narrow window and the 90 s rung would plan.
    // A rung asks once per window and an unanswered ask gets the ordinary reply, so eight answers are queued.
    let scene = Scene::new("100.0", &[], "");
    let log = walk_scene_failing_queued(
        &scene,
        &[
            "many", "many", "many", "many", "many", "many", "many", "many",
        ],
    );
    let tree = scene.tree();

    let replies = scene.diar_record();
    assert!(
        replies.len() >= naivepost::diarize::ladder().len(),
        "every rung of the 90 / 45 / 25 ladder was asked: {replies:?}"
    );
    let said = log.join("\n");
    assert!(
        said.contains(services::DIAR_MODEL),
        "the failure names the diarization model: {said}"
    );
    assert!(
        said.contains("anchor"),
        "and says why no rung could answer: {said}"
    );
    assert!(
        !tree.transcript_tsv(LANE).exists(),
        "S5 is fatal before S6 wrote anything"
    );
    assert!(
        !tree.turns_json(LANE).exists(),
        "a failed diarization leaves no resume marker"
    );
}

#[test]
fn f1_3_s4_an_aligner_failure_without_word_times_stops_the_walk() {
    // The aligner's refusal goes straight in as `Align::Failed`; the ASR's reply is text with no word times.
    let scene = Scene::new("20.0", &[], "");
    let tree = scene.tree();
    let pass = naivepost::transcribe::run(
        &tree,
        LANE,
        20.0,
        services::ASR_MODEL,
        |_| naivepost::transcribe::Align::Failed("the aligner model is not loaded".to_string()),
        || {
            Ok(WordsDoc {
                text: "hello there".to_string(),
                words: vec![],
            })
        },
        || Ok(vec![]),
    );
    let err = pass.expect_err("words nobody can time cannot be transcribed");
    assert!(err.contains("align"), "the failure names the step: {err}");
    assert!(
        err.contains("timed no words") || err.contains("no word times"),
        "and the hard reason, not a warning: {err}"
    );
    assert!(
        err.contains(services::ASR_MODEL),
        "and the model that answered: {err}"
    );
    assert!(
        !tree.transcript_tsv(LANE).exists(),
        "nothing was written from an untimeable transcript"
    );
}

/// The files the pass writes are the ones §04#4's row counts, read through `prepare`'s own accessor.
#[test]
fn f1_3_s6_what_the_pass_wrote_is_what_prepare_counts() {
    let scene = Scene::new("20.0", &[], "");
    let log = walk_scene(&scene);
    let tree = scene.tree();

    let tsv = std::fs::read_to_string(tree.transcript_tsv(LANE)).expect("transcript.tsv");
    let lines = tsv.lines().filter(|line| !line.is_empty()).count();
    assert!(lines > 0, "the pass wrote segments: {tsv}");
    let counted = log
        .iter()
        .find(|line| line.ends_with(" segments"))
        .and_then(|line| line.split_whitespace().nth(2))
        .and_then(|n| n.parse::<usize>().ok());
    assert_eq!(
        counted,
        Some(lines),
        "S6's count is the file's: log {log:?} / file {tsv}"
    );
    let project =
        naivepost::project::load(&naivepost::startup::session_dir(&scene.root)).expect("project");
    assert_eq!(
        naivepost::prepare::count(&tree, &project).lines,
        lines,
        "the run-bar row counts what the pass wrote"
    );
    let srt = std::fs::read_to_string(tree.transcript_srt(LANE)).expect("transcript.srt");
    assert!(
        srt.starts_with("1\n"),
        "the srt opens with its first block's number: {srt}"
    );
    assert_eq!(
        srt.lines().filter(|line| line.trim() == "1").count(),
        1,
        "the srt numbers its blocks from 1, once each: {srt}"
    );
}

// F1.4, the ASR's chunking flow, through the ▶ walk.

/// The same 140 s take is several requests against a qwen3 id (60 s) and one against any other (300 s).
#[test]
fn f1_4_s1_the_models_ceiling_decides_how_many_requests_a_take_becomes() {
    let qwen = Scene::new("140.0", &[], "");
    let log = walk_scene_asr(&qwen, QWEN_ASR, false);
    let chunks = asr_requests(&qwen).len();
    assert!(
        chunks > 1,
        "a 140 s take over a 60 s ceiling is several requests: {log:?}"
    );
    assert!(
        chunks <= 7,
        "and not a silly number of them (60 s at a time would be 3): {chunks}"
    );

    // The same length under a 300 s ceiling goes up whole (`asr::fits`).
    let whole = Scene::new("140.0", &[], "");
    let log = walk_scene_asr(&whole, "nemotron-asr", false);
    assert_eq!(
        asr_requests(&whole).len(),
        1,
        "140 s fits a 300 s ceiling, so the recording goes up in one request: {log:?}"
    );
}

#[test]
fn f1_4_s1_an_out_of_memory_answer_halves_the_limit_and_retries() {
    // The box refuses the first two asks: the ceiling halves twice and the third round answers.
    let scene = Scene::new("200.0", &[], QWEN_ASR);
    scene.arm_oom(2);
    let log = walk_scene_armed(&scene, QWEN_ASR, false, 2, false, false, false);
    let said = log.join("\n");
    let cuts = cut_calls(&scene.tools);

    let first = asr::halve(LANE, asr::chunk_limit(QWEN_ASR));
    assert_eq!(
        first.log.as_deref(),
        Some(">>> [lecture] ASR: no room for that much audio -- trying 30 s at a time"),
        "the sentence the run is meant to say out loud: {first:?}"
    );
    assert!(
        said.contains("no room for that much audio"),
        "the halving line reaches the run's log: {said}"
    );
    // Both failed rounds cut before they were thrown away, so there are more cuts than the serving round's.
    assert!(
        cuts.len() >= 6,
        "every round cut before it asked, including the two that failed: {cuts:?}"
    );
    let tree = scene.tree();
    assert!(
        tree.words_json(LANE).exists(),
        "the retry wrote the transcript: {said}"
    );
}

/// `asr/` is the stage's scratch: gone once the answer is on disk, kept when not, so a failed chunk can be checked
/// without asking again. Both halves start decoded, so the folder holds only what the stage made.
#[test]
fn f1_4_s2_the_asr_scratch_survives_a_failed_pass_and_goes_with_a_good_one() {
    // The success: three files, no scratch.
    let ok = Scene::new("140.0", &[], QWEN_ASR);
    let log = walk_scene_armed(&ok, QWEN_ASR, false, 0, false, false, true);
    let done = ok.tree();
    assert!(
        cut_calls(&ok.tools).len() > 1,
        "the chunks were cut before the folder went: {log:?}"
    );
    // The folder's own contents: `align/` and `diar/` sit beside `asr/`, and `asr::run` deletes only its own.
    let leftovers: Vec<String> = std::fs::read_dir(done.asr_scratch(LANE))
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert!(
        leftovers.is_empty(),
        "a pass that wrote its answer leaves no chunks lying around: {leftovers:?} / {log:?}"
    );

    // Text-only ASR plus a refusing aligner is fatal; the same refusal beside timed words only warns.
    let heard = WordsDoc {
        text: "hello there".into(),
        words: Vec::new(),
    };
    assert!(
        matches!(
            transcribe::align_step(
                LANE,
                transcribe::Align::Failed("not loaded".into()),
                &heard,
                false
            ),
            transcribe::AlignStep::Stops(_)
        ),
        "text-only ASR plus a refusing aligner stops the pass: {heard:?}"
    );
    let timed = WordsDoc {
        text: "hello there".into(),
        words: vec![Word {
            word: "hello".into(),
            start_sample: 0,
            end_sample: 8000,
        }],
    };
    assert!(
        matches!(
            transcribe::align_step(
                LANE,
                transcribe::Align::Failed("not loaded".into()),
                &timed,
                false
            ),
            transcribe::AlignStep::Warns(_)
        ),
        "the same refusal is only a warning when the ASR timed its own words: {timed:?}"
    );
    let bad = Scene::new("140.0", &[], QWEN_ASR);
    bad.arm_asr_without_times();
    bad.arm_align_fails();
    // Through the walk: the aligner refuses, the stage stops with nothing to write, and `asr/` keeps its chunks.
    let bad = Scene::new("140.0", &[], QWEN_ASR);
    bad.arm_asr_without_times();
    bad.arm_align_fails();
    let log = {
        let _guard = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        bad.reset_pieces();
        voice_on(true);
        bad.enter();
        bad.set_asr_model(QWEN_ASR);
        bad.project();
        bad.decode();
        let (drive, mut log) = bad.walk_drive();
        run_stages::say_outcome(&drive, |line| log.push(line.to_string()));
        leave();
        voice_on(false);
        log
    };
    let failed = bad.tree();
    let said = log.join("\n");
    assert!(
        said.contains("speech failed"),
        "the walk stopped on the speech stage: {log:?}"
    );
    assert!(
        !failed.words_aligned_json(LANE).exists(),
        "an aligner that refused every window left no aligned file: {log:?}"
    );
    // It leaves each window's `.plan` note in `align/`, written before the ask that failed.
    let align_notes: Vec<String> = std::fs::read_dir(failed.align_scratch(LANE))
        .expect("align/: the stage that ran left its folder")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".plan"))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        !align_notes.is_empty(),
        "a stopped pass keeps the windows it failed between: {said}"
    );
}

/// The walk also logs the bar's "recognising speech i/n" (`asr::progress`) once per piece, in order.
#[test]
fn f1_4_s3_every_ask_is_preceded_by_its_cut_and_names_audio_and_language() {
    let scene = Scene::new("140.0", &[], QWEN_ASR);
    let log = walk_scene_asr(&scene, QWEN_ASR, false);
    let cuts = asr_cut_calls(&scene.tools);
    let asked = asr_requests(&scene);
    let chunks = requests::read_chunks(&scene.tree(), LANE).expect("asrchunks.json reads back");

    let steps: Vec<String> = (0..asked.len())
        .map(|index| asr::progress(index, asked.len()))
        .collect();
    assert_eq!(
        steps,
        vec![
            "recognising speech 1/4",
            "recognising speech 2/4",
            "recognising speech 3/4",
            "recognising speech 4/4"
        ],
        "four pieces over a 140 s take at a 60 s ceiling: {chunks:?}"
    );
    assert_eq!(
        cuts.len(),
        asked.len(),
        "one cut per request -- nothing was asked about audio that was never cut: {log:?}"
    );
    let said = log.join("\n");
    assert!(
        said.contains(&asr::progress(0, asked.len())),
        "the first piece announced itself: {said}"
    );
    assert!(
        said.contains(&asr::progress(asked.len() - 1, asked.len())),
        "and so did the last: {said}"
    );
    for line in &cuts {
        // A cut is a `-ss` with a `-t` beside it; the S1 decode seeks without `-t`.
        let seek = line.find("-ss ").expect("a cut carries a seek");
        let span = line.find("-t ").expect("a cut names its length");
        assert!(
            span > seek && line[seek + 4..].starts_with(|c: char| c.is_ascii_digit()),
            "the cut's argv is `cut_plan`'s: -ss <from> then -t <span>: {line}"
        );
    }
    let said = log.join("\n");
    assert!(
        said.contains(&naivepost::transcribe::asr_log(LANE, QWEN_ASR)),
        "the pass said which model it was asking: {said}"
    );
    assert_eq!(
        chunks.len(),
        asked.len(),
        "every ask became exactly one row of the chunk file: {chunks:?}"
    );
    for body in &asked {
        let sent: serde_json::Value = serde_json::from_str(body).expect("the envelope is JSON");
        let request = sent.get("request").expect("the envelope wraps a request");
        assert!(
            request
                .get("audio")
                .and_then(|v| v.as_str())
                .is_some_and(|audio| !audio.is_empty()),
            "a task may only name a path an upload gave back: {body}"
        );
        assert!(
            request.get("language").is_some(),
            "the language travels with the audio: {body}"
        );
    }
}

/// `asr::shift` moved the last piece's words onto the recording's clock; unmoved times would sit near zero.
#[test]
fn f1_4_s4_the_three_files_and_word_times_on_the_recordings_clock() {
    let scene = Scene::new("140.0", &[], QWEN_ASR);
    let log = walk_scene_asr(&scene, QWEN_ASR, false);
    let tree = scene.tree();

    assert!(
        tree.transcript_txt(LANE).exists(),
        "transcript.txt: {log:?}"
    );
    assert!(
        tree.asrchunks_json(LANE).exists(),
        "asrchunks.json: {log:?}"
    );
    assert!(tree.words_json(LANE).exists(), "words.json last: {log:?}");

    let chunks = requests::read_chunks(&tree, LANE).expect("asrchunks.json reads back");
    assert!(
        chunks.len() > 1,
        "a 140 s take at a 60 s ceiling is several rows: {chunks:?}"
    );
    // Rows tile the recording: each starts where the last ended, and the last reaches the end.
    for pair in chunks.windows(2) {
        assert_eq!(
            pair[0].e, pair[1].s,
            "the rows are the recording cut into pieces, not overlapping guesses: {chunks:?}"
        );
    }
    assert_eq!(
        chunks.last().expect("a row").e,
        140.0,
        "the last row reaches the end"
    );

    let words = requests::read_words(&tree, LANE).expect("words.json reads back");
    let words = words.unwrap_or_default();
    assert!(
        !words.words.is_empty(),
        "the fake answers with word times: {words:?}"
    );
    let last_start = chunks.last().expect("a row").s;
    let beyond = words
        .words
        .iter()
        .filter(|word| word.start_sample >= (last_start * 16_000.0) as u64)
        .count();
    assert!(
        beyond > 0,
        "the last piece's words sit at the END of the recording, not at its own zero: {:?}",
        words.words.last()
    );
}

#[test]
fn f1_4_s1_the_halving_is_said_by_a_walk() {
    let scene = Scene::new("200.0", &[], QWEN_ASR);
    scene.arm_oom(2);
    let log = walk_scene_armed(&scene, QWEN_ASR, false, 2, false, false, false);
    let tree = scene.tree();
    let cuts = cut_calls(&scene.tools);
    let said = log.join("\n");

    assert!(
        tree.words_json(LANE).exists(),
        "the retry finished the job the first rounds could not: {said}"
    );
    // Failed rounds' scratch is gone with them, so the stub's argv is their only trace.
    assert!(
        cuts.len() >= 8,
        "the halved rounds really cut the recording: {cuts:?}"
    );
    let halved = asr::halve(LANE, asr::chunk_limit(QWEN_ASR))
        .log
        .expect("a halving has a line");
    assert_eq!(
        halved,
        ">>> [lecture] ASR: no room for that much audio -- trying 30 s at a time"
    );
    assert!(
        said.contains("no room for that much audio"),
        "the halving line reaches the run's log: {said}"
    );
}

#[test]
fn f1_4_s4_nothing_heard_is_an_answer_not_a_failure() {
    let scene = Scene::new("140.0", &[], QWEN_ASR);
    scene.arm_no_speech();
    let log = walk_scene_armed(&scene, QWEN_ASR, false, 0, true, false, false);
    let tree = scene.tree();
    let said = log.join("\n");

    for path in [
        tree.transcript_txt(LANE),
        tree.asrchunks_json(LANE),
        tree.words_json(LANE),
    ] {
        assert!(
            path.exists(),
            "an empty transcript still writes {}: {said}",
            path.display()
        );
    }
    assert_eq!(
        requests::read_words(&tree, LANE)
            .expect("words.json reads back")
            .unwrap_or_default()
            .text,
        "",
        "and says so as empty text, not as an error: {said}"
    );
    assert!(
        said.contains(&asr::no_speech_log(LANE)),
        "the empty transcript is said out loud, in `asr`'s own words: {said}"
    );
}
