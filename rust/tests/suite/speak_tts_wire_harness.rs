//! F4.4's live half over a socket, the harness the one-scenario-per-binary tests share: `speak_leg` dials the
//! audio.cpp address the Settings file names. The env is process-wide, so each scenario is its own binary.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::common::Fake;
use naivepost::layout::Tree;
use naivepost::narration::Entry;
use naivepost::settings::{self, Conf, Paths};

pub use crate::common::{Reply, Seen};

/// Per-path answers in order: the first ask for a path spends its entry, later asks reuse the last one.
#[derive(Clone, Default)]
pub struct Script {
    health: Vec<Reply>,
    models: Vec<Reply>,
    upload: Vec<Reply>,
    speech: Vec<Reply>,
}

impl Script {
    pub fn healthy() -> Script {
        Script {
            health: vec![Reply::ok(r#"{"status":"ok"}"#)],
            models: vec![Reply::ok(
                r#"{"data":[{"id":"index-tts2","family":"index_tts2","task":"clon"}]}"#,
            )],
            upload: vec![Reply::ok(r#"{"path":"/tmp/uploaded/voice_ref.wav"}"#)],
            speech: vec![Reply::ok(wav_bytes(2400))],
        }
    }

    pub fn models_with(mut self, replies: Vec<Reply>) -> Script {
        self.models = replies;
        self
    }

    pub fn speech_with(mut self, replies: Vec<Reply>) -> Script {
        self.speech = replies;
        self
    }
}

pub fn fake_audio(script: Script) -> Fake {
    let asked: [AtomicUsize; 4] = Default::default();
    Fake::answering(move |seen| {
        let (list, index) = match seen.path.as_str() {
            "/health" => (&script.health, &asked[0]),
            "/v1/models" => (&script.models, &asked[1]),
            "/v1/ui/upload" => (&script.upload, &asked[2]),
            "/v1/audio/speech" => (&script.speech, &asked[3]),
            _ => return Reply::status(404, "no such endpoint on this fake"),
        };
        let step = index.fetch_add(1, Ordering::SeqCst);
        list.get(step.min(list.len().saturating_sub(1)))
            .cloned()
            .unwrap_or_else(|| Reply::status(500, "nothing scripted for this endpoint"))
    })
}

pub struct Fixture {
    pub root: PathBuf,
    pub tree: Tree,
}

static FIXTURES: AtomicUsize = AtomicUsize::new(0);

/// Points settings, data, cwd and project at one temp root; one scenario per test binary.
pub fn fixture(tag: &str) -> Fixture {
    if FIXTURES.fetch_add(1, Ordering::SeqCst) > 0 {
        panic!("two fixtures in one test binary: the process-wide env races -- one scenario per binary");
    }
    // The pid rides the name: test binaries run in parallel, and a tag alone would share one folder between them.
    let root = std::env::temp_dir().join(format!("naivepost-f44wire-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let config = root.join("config");
    let data = root.join("data");
    let session = root.join("session.naivepost");
    std::fs::create_dir_all(&session).expect("session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario root");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", &config);
        std::env::set_var("XDG_DATA_HOME", &data);
    }
    // No address here: `save` replaces the whole file, so each scenario calls `point_at` after building.
    let paths = settings::from_environment().expect("settings folder from the pinned env");
    let conf = Conf::default();
    settings::save(&paths, &conf).expect("settings written");
    let tree = Tree::new(&session).expect("a .naivepost folder is a project");
    Fixture { root, tree }
}

/// The next leg dials what the file says now (§02-services §1 re-reads per request).
pub fn point_at(url: &str) {
    let paths = settings_folder();
    let mut conf = settings::read(&paths).expect("settings read back");
    conf.audio_server = url.to_string();
    settings::save(&paths, &conf).expect("audio address written");
}

pub fn point_model_at(id: &str) {
    let paths = settings_folder();
    let mut conf = settings::read(&paths).expect("settings read back");
    conf.tts_model = id.to_string();
    settings::save(&paths, &conf).expect("tts model written");
}

pub fn settings_folder() -> Paths {
    settings::from_environment().expect("settings folder")
}

pub fn write_reference(fixture: &Fixture, bytes: &[u8]) -> PathBuf {
    let file = fixture.tree.voice_ref_wav();
    std::fs::create_dir_all(file.parent().expect("narrate/ has a parent")).expect("narrate/ made");
    std::fs::write(&file, bytes).expect("reference written");
    file
}

pub fn line(emotion: &str) -> Entry {
    Entry {
        s: 0.0,
        e: 10.0,
        at: 1.0,
        text: "The chain moved to proof of stake.".into(),
        emotion: emotion.into(),
        pos: String::new(),
        roll: 0,
    }
}

/// Through the program's own `speak_leg::speak`; `tag` varies the words so two lines get different takes.
pub fn speak_tagged(
    fixture: &Fixture,
    emotion: &str,
    language: &str,
    tag: &str,
) -> naivepost::narrate_tts::Outcome {
    let entry = Entry {
        text: format!("The chain moved to proof of stake. ({tag})"),
        ..line(emotion)
    };
    let key = naivepost::narration::tts_key(&entry, Some("narrator1"), None);
    let seed = naivepost::narration::tts_seed(&key);
    naivepost::speak_leg::speak(
        &fixture.tree,
        &entry.text,
        &entry.emotion,
        seed,
        &key,
        language,
    )
}

pub fn speak(fixture: &Fixture, emotion: &str, language: &str) -> naivepost::narrate_tts::Outcome {
    speak_tagged(fixture, emotion, language, "one")
}

pub fn expected_take(fixture: &Fixture, emotion: &str) -> PathBuf {
    let entry = line(emotion);
    let key = naivepost::narration::tts_key(&entry, Some("narrator1"), None);
    naivepost::narrate_tts::take_path(&fixture.tree, &key)
}

/// The size is what S5 checks, not the contents.
pub fn wav_bytes(len: usize) -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    while bytes.len() < len {
        bytes.push(b'w');
    }
    bytes.truncate(len);
    bytes
}

pub fn rows(fixture: &Fixture) -> Vec<String> {
    let path = fixture.tree.requests_tsv();
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.to_string())
        .collect()
}

pub fn audio_rows(fixture: &Fixture) -> Vec<String> {
    rows(fixture)
        .into_iter()
        .filter(|row| row.split('\t').nth(4) == Some("audio"))
        .collect()
}
