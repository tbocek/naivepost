//! F4.4's live half over a socket: the harness the one-scenario-per-binary tests share.
//!
//! `tests/suite/narrate_speak_tts.rs` proves S1–S6 with both network steps handed in as closures. This
//! proves the WIRE: `speak_leg` reads the audio.cpp address out of the Settings file, dials it,
//! uploads the reference, posts `/v1/audio/speech`, and files the bytes that really crossed the
//! socket at `narrate/tts/‹hash›.wav`. The seam is the address itself — the same box a person types
//! into Settings — so no canned reply stands where the program would telephone.
//!
//! `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and the working directory are process-wide, so each scenario
//! gets its own test BINARY (the sibling files), sharing this harness by `#[path]` include.
//!
//! Declared once in `suite/mod.rs` and `use`d by each test file; `just test` runs every file in a process of its own,
//! so the one-fixture guard holds one scenario per process.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::common::Fake;
use naivepost::layout::Tree;
use naivepost::narration::Entry;
use naivepost::settings::{self, Conf, Paths};

pub use crate::common::{Reply, Seen};

/// Per-path answers, in order per path: the first ask for a path spends its entry, later asks reuse
/// the last one (which is what a retry or a second line wants to see).
#[derive(Clone, Default)]
pub struct Script {
    health: Vec<Reply>,
    models: Vec<Reply>,
    upload: Vec<Reply>,
    speech: Vec<Reply>,
}

impl Script {
    /// A healthy server serving one model that can clone a voice.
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

/// The fake audio.cpp: four endpoints answered from `script`, every request recorded.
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

// --- the session this scenario runs in --------------------------------------------------------

/// The scenario's folder, its settings, and the session tree the speak writes into.
pub struct Fixture {
    pub root: PathBuf,
    pub tree: Tree,
}

static FIXTURES: AtomicUsize = AtomicUsize::new(0);

/// Build the scenario under one temp root and point everything at it: settings, data, cwd, project.
/// ONE scenario per test binary — the env is process-wide.
pub fn fixture(tag: &str) -> Fixture {
    if FIXTURES.fetch_add(1, Ordering::SeqCst) > 0 {
        panic!("two fixtures in one test binary: the process-wide env races -- one scenario per binary");
    }
    // The pid rides the name: `cargo test` runs test BINARIES in parallel, and a tag alone is not unique across
    // them -- two processes asking for one tag each pick the SAME folder, both wipe it out from under the other,
    // and both append their timed rows to one `requests.tsv`. That is how `f4_4_s7_every_call_its_own_timed_row`
    // failed in one suite run and passed in the next: six audio rows where four were promised, the extra pair
    // being another process's upload+speech. Same rule as `join_live_harness::fixture`.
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
    // The address is deliberately NOT written here: `save` replaces the whole file, so an address set
    // before this call would be wiped. Every scenario sets it with `point_at` after building.
    let paths = settings::from_environment().expect("settings folder from the pinned env");
    let conf = Conf::default();
    settings::save(&paths, &conf).expect("settings written");
    let tree = Tree::new(&session).expect("a .naivepost folder is a project");
    Fixture { root, tree }
}

/// Rewrite the audio.cpp address in the settings file. This is the seam: the next leg dials what the
/// file says NOW (§02-services#1's re-read-per-request rule).
pub fn point_at(url: &str) {
    let paths = settings_folder();
    let mut conf = settings::read(&paths).expect("settings read back");
    conf.audio_server = url.to_string();
    settings::save(&paths, &conf).expect("audio address written");
}

/// The TTS model id the settings name, so a row can assert which voice was dialled.
pub fn point_model_at(id: &str) {
    let paths = settings_folder();
    let mut conf = settings::read(&paths).expect("settings read back");
    conf.tts_model = id.to_string();
    settings::save(&paths, &conf).expect("tts model written");
}

pub fn settings_folder() -> Paths {
    settings::from_environment().expect("settings folder")
}

/// Put the F4.6 reference where the page and the leg both look for it, and hand back its bytes.
pub fn write_reference(fixture: &Fixture, bytes: &[u8]) -> PathBuf {
    let file = fixture.tree.voice_ref_wav();
    std::fs::create_dir_all(file.parent().expect("narrate/ has a parent")).expect("narrate/ made");
    std::fs::write(&file, bytes).expect("reference written");
    file
}

/// A line to speak: one clip, words, and the emotion tag under test.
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

/// Speak one line through the program's OWN legs (`speak_leg::speak`): health asked, reference
/// uploaded, speech posted, take filed. Nothing injected. `tag` varies the words so two lines of the
/// same emotion get different keys and land on different takes.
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

/// Speak one line with no tag suffix — the plain form every single-line scenario uses.
pub fn speak(fixture: &Fixture, emotion: &str, language: &str) -> naivepost::narrate_tts::Outcome {
    speak_tagged(fixture, emotion, language, "one")
}

/// Where that line's take belongs, computed the way the leg computes it.
pub fn expected_take(fixture: &Fixture, emotion: &str) -> PathBuf {
    let entry = line(emotion);
    let key = naivepost::narration::tts_key(&entry, Some("narrator1"), None);
    naivepost::narrate_tts::take_path(&fixture.tree, &key)
}

/// Bytes big enough to pass for a wav: the size is what S5 checks, not the contents.
pub fn wav_bytes(len: usize) -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    while bytes.len() < len {
        bytes.push(b'w');
    }
    bytes.truncate(len);
    bytes
}

/// The timed rows this scenario's `requests.tsv` holds, header off.
pub fn rows(fixture: &Fixture) -> Vec<String> {
    let path = fixture.tree.requests_tsv();
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.to_string())
        .collect()
}

/// Rows whose service column is `audio`.
pub fn audio_rows(fixture: &Fixture) -> Vec<String> {
    rows(fixture)
        .into_iter()
        .filter(|row| row.split('\t').nth(4) == Some("audio"))
        .collect()
}
