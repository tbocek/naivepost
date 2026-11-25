//! F1.1 S5 over a socket: the ▶ Prepare preflight dials audio.cpp (`/health`, then `/v1/models`) and refuses
//! with what the loopback fakes said.

use naivepost::layout::Tree;
use naivepost::prepare_run;
use naivepost::project::{Project, Source};
use naivepost::settings::{self, Conf, Paths};

/// Only the ASR model: diarization is the first thing missing, in §S5's order.
const ASR_ONLY: &str = r#"{"data":[{"id":"qwen3-asr","family":"qwen3","task":"asr"}]}"#;

const ALL_SERVED: &str = r#"{"data":[
  {"id":"qwen3-asr","family":"qwen3","task":"asr"},
  {"id":"sortformer-diar","family":"qwen3","task":"diar"},
  {"id":"bs-roformer","family":"bs","task":"sep"}]}"#;

/// ASR and diarization served, separation not.
const ASR_ONLY_DUAL: &str = r#"{"data":[
  {"id":"qwen3-asr","family":"qwen3","task":"asr"},
  {"id":"sortformer-diar","family":"qwen3","task":"diar"}]}"#;

struct Dirs {
    // Keeps each scenario's settings apart; nothing reads it back.
    paths: Paths,
}

impl Dirs {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!("np-f11-s5-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("the temp folder");
        let paths = Paths {
            config_dir: root.join("cfg/naivepost"),
            data_dir: root.join("data/naivepost"),
        };
        Dirs { paths }
    }

    fn point_audio_at(&self, url: &str) {
        let mut conf = Conf::default();
        conf.audio_server = url.to_string();
        settings::save(&self.paths, &conf).expect("the conf is written");
    }
}

/// One footage source: enough for S1 to pass, so a refusal below can only be S5's.
fn project() -> Project {
    Project {
        sources: vec![Source {
            path: "project:sources/lecture.mkv".to_string(),
            footage: true,
            narrator: 1,
            sepvoice: false,
            tracks: vec![],
            sound_off: false,
            sound_from: Vec::new(),
            group: String::new(),
            clip: false,
        }],
        ..Project::default()
    }
}

fn server(models: &'static str) -> String {
    crate::common::Fake::routes(&[("/health", "{}"), ("/v1/models", models)]).url()
}

fn dead_url() -> String {
    "http://127.0.0.1:1".to_string()
}

#[test]
fn f1_1_s5_a_dead_audio_server_refuses_the_press() {
    let dirs = Dirs::new("dead");
    let url = dead_url();
    dirs.point_audio_at(&url);
    let tree: Option<Tree> = None;
    let why = prepare_run::preflight(&dirs.paths, &tree, &project())
        .expect("a server that answers nothing must refuse the run");
    assert_eq!(
        why,
        prepare_run::preflight_error(false, false, false, false, false).expect("the same sentence"),
        "the refusal is `preflight_error`'s wording, not a second sentence invented here"
    );
    assert!(
        why.contains("audio.cpp") && why.contains("not answering"),
        "it names the server that is down: {why}"
    );
    // A healthy server on another port would answer, so the refusal is about the conf's address.
    assert!(
        url.starts_with("http://127.0.0.1:"),
        "the conf's address is the loopback port being asked: {url}"
    );
}

#[test]
fn f1_1_s5_a_server_without_the_diarization_model_is_refused_by_name() {
    let dirs = Dirs::new("no-diar");
    let url = server(ASR_ONLY);
    dirs.point_audio_at(&url);
    let tree: Option<Tree> = None;
    let why = prepare_run::preflight(&dirs.paths, &tree, &project())
        .expect("a server missing a model Prepare needs must refuse");
    assert_eq!(
        why,
        prepare_run::preflight_error(true, true, false, false, false)
            .expect("the diarization sentence"),
        "the refusal is the one §S5's order puts third"
    );
    assert!(
        why.contains("diarization"),
        "and it says which check failed: {why}"
    );
}

#[test]
fn f1_1_s5_a_server_serving_everything_needed_does_not_refuse() {
    let dirs = Dirs::new("served");
    let url = server(ALL_SERVED);
    dirs.point_audio_at(&url);
    let tree: Option<Tree> = None;
    assert_eq!(
        prepare_run::preflight(&dirs.paths, &tree, &project()),
        None,
        "ASR + diarization served and no row asking for separation"
    );
}

#[test]
fn f1_1_s5_separation_is_only_asked_of_a_row_that_ticked_it() {
    let dirs = Dirs::new("sep");
    let url = server(ASR_ONLY_DUAL);
    dirs.point_audio_at(&url);
    let tree: Option<Tree> = None;
    // Same server, same models: the difference is the tick.
    let mut split = project();
    split.sources[0].sepvoice = true;
    assert!(
        prepare_run::separation_asked(&split),
        "a footage row with \u{1f5e3} asks for separation"
    );
    let why = prepare_run::preflight(&dirs.paths, &tree, &split)
        .expect("the row asked for a model this server does not serve");
    assert!(
        why.contains("separation"),
        "the refusal says separation was the missing piece: {why}"
    );
    assert_eq!(
        prepare_run::preflight(&dirs.paths, &tree, &project()),
        None,
        "without the tick the same server passes (§S5: 'separation when asked')"
    );
}
