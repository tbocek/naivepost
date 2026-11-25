//! F1.5 Forced alignment (§04-prepare §F1.5): what only the ▶ path through `audio_task::transcribe_source` can
//! show. Env and working folder are process-wide, so every walk runs under `ENV`, one at a time.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::common;
use common::temp_dir_tagged;
use naivepost::align;
use naivepost::layout::Tree;
use naivepost::project::{Project, Source};
use naivepost::run::{self, Subprocesses};
use naivepost::run_stages;
use naivepost::services;
use naivepost::settings::{self, Conf, Paths};

/// The stem of the recording's name, which names the decoded audio and every sidecar.
const LANE: &str = "talk";
const RECORDING: &str = "sources/talk.wav";

/// An id of our own rather than `services::ALIGN_PREFERENCE`, so only the role puts it on the wire.
const DECLARED_ALIGNER: &str = "wav2vec-align";
/// Typed into the settings box, and NOT served by the box (§F1.5 S1).
const REFUSED_ALIGNER: &str = "mms-aligner";

static ENV: Mutex<()> = Mutex::new(());
static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// One scene: session and settings folders, and its fake's answer switches (per scene, so tests run in parallel).
struct Scene {
    root: PathBuf,
    /// As the conf holds it: §F1.5 S1's line names the server that refused.
    url: String,
    fake: common::Fake,
    fakes: SceneFakes,
}

/// One scene's answer state, shared with its fake's threads; `align_model` must agree with the settings box.
#[derive(Default, Clone)]
struct SceneFakes {
    align_model: Arc<std::sync::Mutex<String>>,
    /// Answer each aligner window with its word in the first second: what S6 measures as bare.
    words_in_first_second: Arc<std::sync::Mutex<bool>>,
    /// Refuse the first ask to the first-listed aligner of every window (S3's halving line, S1's picker line).
    align_refuses_first: Arc<std::sync::Mutex<bool>>,
    /// Asks that went to the first-listed aligner, so only its first is refused.
    refuser_asks: Arc<AtomicUsize>,
    windows: Arc<AtomicUsize>,
    pieces: Arc<AtomicUsize>,
}

impl Scene {
    /// `duration` is what the ffprobe stub answers, `silences` what silencedetect prints.
    fn new(duration: &str, silences: &[(f64, f64)], align_model: &str) -> Self {
        let root = temp_dir_tagged(&format!(
            "f15-align-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let session = naivepost::startup::session_dir(&root);
        std::fs::create_dir_all(session.join("sources")).expect("the sources folder");
        std::fs::write(session.join(RECORDING), b"wav-bytes").expect("the recording");
        // The conf gets the roots: `settings::paths_from` appends `naivepost`, and `cfg/naivepost` would read
        // a default conf off the real `$HOME`.
        let paths = Paths {
            config_dir: root.join("cfg/naivepost"),
            data_dir: root.join("data/naivepost"),
        };
        let fakes = SceneFakes::default();
        *fakes.align_model.lock().expect("the arms lock") = align_model.to_string();
        let arms = fakes.clone();
        let fake = common::Fake::answering(move |seen| {
            let (code, payload) = route(&arms, &seen.path, &seen.body);
            common::Reply::status(code, payload)
        });
        let (url, port) = (fake.url(), fake.port());
        let tools = stubs(
            &format!("{}-{}", std::process::id(), port),
            duration,
            silences,
        );
        let mut conf = Conf::default();
        conf.audio_server = url.clone();
        conf.ffmpeg = tools.join("ffmpeg").to_string_lossy().into_owned();
        conf.align_model = align_model.to_string();
        settings::save(&paths, &conf).expect("the conf is written");
        Scene {
            root,
            url,
            fake,
            fakes,
        }
    }

    /// The settings box names an aligner its model list does not declare (§F1.5 S1).
    fn new_refusing(align_model: &str) -> Self {
        Scene::new("40.0", SILENCES, align_model)
    }

    fn aligner_places_everything_at_the_start(&self) {
        *self
            .fakes
            .words_in_first_second
            .lock()
            .expect("the arms lock") = true;
    }

    /// Refuse the first-listed aligner's every ask with out-of-memory, so the picker walks on.
    fn aligner_has_no_room_once(&self) {
        *self
            .fakes
            .align_refuses_first
            .lock()
            .expect("the arms lock") = true;
    }

    /// One recording row with speaks only ticked: without it the walk has no speech task.
    fn project(&self) {
        naivepost::project::save(
            &Project {
                sources: vec![Source {
                    path: RECORDING.to_string(),
                    footage: false,
                    narrator: 0,
                    sepvoice: true,
                    tracks: vec![],
                    sound_off: false,
                    sound_from: Vec::new(),
                    group: String::new(),
                    clip: false,
                }],
                ..Project::default()
            },
            &naivepost::startup::session_dir(&self.root),
        )
        .expect("the project file");
    }

    fn tree(&self) -> Tree {
        Tree::new(naivepost::startup::session_dir(&self.root)).expect("the session tree")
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

    /// Write `turns.json` and tick the diarizer's resume marker, so the walk asks only about alignment.
    fn skip_diarization(&self) {
        naivepost::requests::write_turns(
            &self.tree(),
            LANE,
            &[naivepost::requests::Turn {
                start_sample: 8_000,
                end_sample: 120_000,
                speaker_id: 0,
            }],
        )
        .expect("turns.json");
    }

    fn stages(&self) -> Vec<run_stages::Stage> {
        let project = naivepost::project::load(&naivepost::startup::session_dir(&self.root))
            .expect("the project");
        run_stages::plan(run::Step::Prepare, &project)
            .into_iter()
            .filter(|stage| stage.name == "speech")
            .collect()
    }

    /// No expectation about how it ended: `say_outcome` logs the walk's verdict either way.
    fn walk(&self) -> Vec<String> {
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
        log
    }

    fn tasks(&self) -> Vec<common::Seen> {
        self.fake
            .seen()
            .into_iter()
            .filter(|seen| seen.line().contains("/v1/tasks/run"))
            .collect()
    }
}

fn walk(scene: &Scene) -> Vec<String> {
    let _guard = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    scene.enter();
    scene.project();
    scene.skip_diarization();
    let log = scene.walk();
    scene.leave();
    log
}

#[test]
fn f1_5_s1_a_configured_aligner_that_is_not_served_skips_alignment_and_carries_on() {
    // The fake declares only `wav2vec-align`: the refused id is the one not on its list.
    let scene = Scene::new_refusing(REFUSED_ALIGNER);
    let log = walk(&scene);

    let line = log
        .iter()
        .find(|line| line.contains(&format!("does not serve {REFUSED_ALIGNER:?}")))
        .unwrap_or_else(|| panic!("the run never said why alignment was skipped: {log:?}"));
    assert!(
        line.contains(&format!(
            "does not serve {REFUSED_ALIGNER:?} for alignment -- cut points come off the waveform"
        )),
        "{line}"
    );
    assert!(
        line.contains(&scene.url),
        "{line} names no server -- the refusal must say which box"
    );
    assert_eq!(
        line,
        &format!(
            "!!! align: {} does not serve {REFUSED_ALIGNER:?} for alignment -- cut points come off the waveform",
            scene.url
        ),
        "the line is S1's sentence, whole"
    );
    assert!(
        !scene
            .tasks()
            .iter()
            .any(|seen| seen.body.contains(DECLARED_ALIGNER)),
        "a configured id that is not served must not be swapped for one that is: {:?}",
        scene
            .tasks()
            .iter()
            .map(|seen| &seen.body)
            .collect::<Vec<_>>()
    );
    // Not a failure: the ASR's times stand; `Align::None` answers S4's `Quiet`, so no alignment warning.
    assert!(
        !log.iter().any(|line| line.contains("speech failed")),
        "a skipped aligner is a working setup, not a failed stage: {log:?}"
    );
    let tree = scene.tree();
    assert!(
        tree.words_json(LANE).exists(),
        "the ASR's words are on disk: {log:?}"
    );
    assert!(
        !tree.words_aligned_json(LANE).exists(),
        "nothing was aligned, so no marker: {log:?}"
    );
    assert!(
        tree.transcript_txt(LANE).exists(),
        "the segments were still written: {log:?}"
    );
}

/// `align::BARE_WARN` 10 s, `align::BARE_SHARE` 0.08: voiced is 34 s of 40, bound 2.72 s. Each window's word sits at
/// 0.2 s of the ASR's own chunks (0-20, 20-40), so about 33 s of 34 is bare.
#[test]
fn f1_5_s6_the_bare_voiced_seconds_warning_reaches_the_run() {
    let scene = Scene::new("40.0", SILENCES, DECLARED_ALIGNER);
    scene.aligner_places_everything_at_the_start();
    let log = walk(&scene);

    let line = log
        .iter()
        .find(|line| line.contains("has no word over it"))
        .unwrap_or_else(|| panic!("S6's warning never reached the run's log: {log:?}"));
    assert!(line.starts_with("!!! align:"), "{line}");
    assert!(
        line.contains("the times are wrong, and the cut will drop that footage"),
        "{line}"
    );
    let (bare, spoken) = align_bare_and_spoken(line);
    assert!(
        align::bare_warns(bare as f64, spoken as f64),
        "the printed numbers do not pass the bounds they were warned for: {line}"
    );
    assert!(
        scene.tree().words_aligned_json(LANE).exists(),
        "the aligner answered, so the marker is on disk: {log:?}"
    );
}

/// The box names no aligner; the fake declares two and the first by name refuses every window for want of room.
#[test]
fn f1_5_s1_the_pickers_line_reaches_the_run_when_the_first_aligner_refuses() {
    let scene = Scene::new("40.0", SILENCES, "");
    scene.aligner_has_no_room_once();
    let log = walk(&scene);

    let picked = log
        .iter()
        .find(|line| line.contains("answers where"))
        .unwrap_or_else(|| panic!("S1's picker line never reached the run's log: {log:?}"));
    assert_eq!(
        picked,
        &format!(">>> align: {DECLARED_ALIGNER} answers where {FIRST_TRIED_ALIGNER} does not -- using it for the rest of the run"),
        "the line names which one answered and which did not"
    );
    assert!(
        log.iter()
            .any(|line| line.contains(FIRST_TRIED_ALIGNER) && line.contains("align:")),
        "the refusing aligner was not named: {log:?}"
    );
    assert!(
        scene.tree().words_aligned_json(LANE).exists(),
        "the second aligner served: {log:?}"
    );
}

/// The two numbers out of S6's sentence `!!! align: N s of the M s spoken ...`.
fn align_bare_and_spoken(line: &str) -> (u64, u64) {
    let rest = line.split("!!! align: ").nth(1).expect("the prefix");
    let mut parts = rest.split(" s of the ");
    let bare = parts
        .next()
        .expect("N")
        .trim()
        .parse()
        .expect("N is a number");
    let spoken = parts
        .next()
        .expect("M s spoken")
        .split(" s")
        .next()
        .expect("M")
        .trim()
        .parse()
        .expect("M");
    (bare, spoken)
}

/// Answers `CUDA out of memory`; must sort before `DECLARED_ALIGNER` so it is the one `align::aligners` asks first.
const FIRST_TRIED_ALIGNER: &str = "aaa-refuser";

/// `ffprobe` answers `duration`; `ffmpeg` logs its argv, prints the silencedetect pairs on stderr, answers an
/// aligner cut with `silence_end:` at the cut's start, and otherwise creates its last argument.
fn stubs(tag: &str, duration: &str, silences: &[(f64, f64)]) -> PathBuf {
    // A distinct folder per call: the next scene's `remove_dir_all` would delete stubs a conf still names.
    let dir = temp_dir_tagged(&format!("np-f15-tools-{tag}"));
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
    // A real (silent) wav: §F1.11's envelope reader parses `voice16k.wav`, so placeholder bytes would stop the row.
    std::fs::write(
        dir.join("silence.wav"),
        crate::common::silent_wav_bytes(20.0),
    )
    .expect("the stub's silence");
    common::write_script(
        &ffmpeg,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"{dir}/argv.log\"\ncase \"$*\" in\n  *silencedetect*)\n{report}  exit 0\n    ;;\nesac\nlast=''\nfor a in \"$@\"; do last=\"$a\"; done\nfirst=''\nseen=0\npending=0\nfor a in \"$@\"; do\n  if [ \"$a\" = \"-ss\" ]; then echo \"silence_end: $a\" > \"$last\".probe; fi\n  if [ \"$a\" = \"-i\" ]; then pending=1; continue; fi\n  if [ \"$pending\" = 1 ]; then pending=0; seen=$((seen+1)); [ \"$seen\" = 1 ] && first=\"$a\"; fi\ndone\nif [ -f \"{dir}/silence.wav\" ]; then cp \"{dir}/silence.wav\" \"$last\"; elif [ -f \"$first\" ]; then cp \"$first\" \"$last\"; else printf 'STUB-AUDIO' > \"$last\"; fi\n[ -f \"$last\" ]\n",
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

/// Which reply a request gets: the task kind is told by the model id, the only thing on the wire that names the job.
fn route(fakes: &SceneFakes, path: &str, body: &str) -> (u16, String) {
    if path.contains("/v1/models") {
        let aligner = DECLARED_ALIGNER;
        let configured = fakes.align_model.lock().expect("the arms lock").clone();
        let _ = &aligner;
        // Both aligners only when the box named none (neither is `services::ALIGN_PREFERENCE`, which sorts first);
        // a named one alone otherwise, so the other cannot be asked for it.
        let extra = if configured.is_empty() {
            format!(",{{\"id\":\"{FIRST_TRIED_ALIGNER}\",\"task\":\"align\"}}")
        } else {
            String::new()
        };
        return (
            200,
            format!(
                "{{\"data\":[{{\"id\":\"{}\",\"family\":\"qwen3\",\"task\":\"asr\"}},{{\"id\":\"{aligner}\",\"task\":\"align\"}}{extra},{{\"id\":\"{}\",\"task\":\"diarize\"}}]}}",
                services::ASR_MODEL,
                services::DIAR_MODEL
            ),
        );
    }
    if path.contains("/v1/ui/upload") {
        return (200, "{\"path\":\"/uploads/talk.wav\"}".to_string());
    }
    if !path.contains("/v1/tasks/run") {
        return (404, "{\"error\":\"no such thing\"}".to_string());
    }
    if body.contains(services::DIAR_MODEL) {
        // Two voices, both longer than `diarize::ANCHOR_MIN_SECONDS`; `skip_diarization` normally skips this.
        return (200, diar_two_voices());
    }
    if body.contains(DECLARED_ALIGNER) || body.contains(FIRST_TRIED_ALIGNER) {
        // Every window asks about the same clip name, so the counter says which window this is.
        let window = fakes.windows.fetch_add(1, Ordering::SeqCst);
        // Only the first ask is refused: refusing every ask would leave no answer at all.
        if *fakes.align_refuses_first.lock().expect("the arms lock")
            && body.contains(FIRST_TRIED_ALIGNER)
            && fakes.refuser_asks.fetch_add(1, Ordering::SeqCst) == 0
        {
            return (500, "{\"error\":\"CUDA out of memory\"}".to_string());
        }
        return (
            200,
            aligner_words(
                *fakes.words_in_first_second.lock().expect("the arms lock"),
                window,
            ),
        );
    }
    (
        200,
        asr_words(fakes.pieces.fetch_add(1, Ordering::SeqCst) % 2),
    )
}

/// Two words and two seconds per piece; a 40 s take is two pieces (`asr::chunk_limit` gives qwen3 60 s).
fn asr_words(piece: usize) -> String {
    let base = piece * 2;
    format!(
        "{{\"text\":\"word{c} one{c}\",\"words\":[{{\"word\":\"word{c}\",\"start_sample\":{},\"end_sample\":{}}}]}}",
        base * 16000 + 1600,
        base * 16000 + 3200,
        c = piece
    )
}

/// In the window's own seconds: at 0.2-0.4 s when armed `bare`, otherwise spanning the clip (no bare seconds).
fn aligner_words(bare: bool, window: usize) -> String {
    let from = (window % 2) as f64 * 20.0;
    if bare {
        return format!(
            "{{\"words\":[{{\"word\":\"word\",\"start\":{},\"end\":{}}}]}}",
            from + 0.2,
            from + 0.4
        );
    }
    format!(
        "{{\"words\":[{{\"word\":\"word\",\"start\":{},\"end\":{}}}]}}",
        from,
        from + 19.0
    )
}

/// The diarizer's ordinary answer, in case a scene leaves its resume marker out.
fn diar_two_voices() -> String {
    let edges = |from: f64| ((from * 16_000.0) as u64, ((from + 4.9) * 16_000.0) as u64);
    let (a0, a1) = edges(0.5);
    let (b0, b1) = edges(8.0);
    format!(
        "{{\"turns\":[{{\"start_sample\":{a0},\"end_sample\":{a1},\"speaker_id\":0}},\
         {{\"start_sample\":{b0},\"end_sample\":{b1},\"speaker_id\":1}}]}}"
    )
}

/// 34 s of 40 voiced, so `align::BARE_SHARE` 0.08 asks for 2.72 s.
const SILENCES: &[(f64, f64)] = &[(34.0, 40.0)];
