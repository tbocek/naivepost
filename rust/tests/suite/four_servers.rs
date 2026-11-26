//! §02-services §1 the servers: where each lives, its key, a call's path and timeout, the aligner and ffprobe.
//! Nothing here opens a socket.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::common;
use common::temp_dir_tagged as temp_dir;
use naivepost::layout::Tree;
use naivepost::requests::{self, Outcome, Request, Service};
use naivepost::services as svc;
use naivepost::settings::{self, Conf, Paths};

/// An empty settings tree, as on a fresh install.
fn paths(root: &Path) -> Paths {
    let text = |path: PathBuf| path.to_str().expect("utf-8 temp path").to_string();
    settings::paths_from(
        Some(&text(root.join("config"))),
        Some(&text(root.join("home"))),
        Some(&text(root.join("data"))),
        Some(&text(root.join("xdg-data"))),
    )
    .expect("absolute temp paths are a machine")
}

fn write_conf_lines(paths: &Paths, lines: &[&str]) -> Result<(), String> {
    let body = lines
        .iter()
        .map(|line| format!("{line}\n"))
        .collect::<String>();
    // Parse it first: keys this build cannot read would make the test assert nothing.
    let conf = settings::parse(&body).expect("the test's own keys parse");
    settings::save(paths, &conf).map(|_| ())
}

fn update(paths: &Paths, change: impl FnOnce(&mut Conf)) -> Result<(), String> {
    let mut conf = settings::read(paths)?;
    change(&mut conf);
    settings::save(paths, &conf).map(|_| ())
}

#[test]
fn sec_02_services_1_the_four_servers_s1_empty_boxes_mean_loopback() {
    assert_eq!(svc::llm_default(), "http://127.0.0.1:8731");
    assert_eq!(svc::audio_default(), "http://127.0.0.1:8765");
    assert_eq!(svc::image_default(), "http://127.0.0.1:1234");

    let conf = Conf::default();
    fn none(_: &str) -> Option<String> {
        None
    }
    assert_eq!(
        svc::llm_endpoint(&conf),
        svc::Endpoint {
            url: "http://127.0.0.1:8731".into(),
            key: String::new()
        }
    );
    assert_eq!(
        svc::audio_endpoint(&conf, none).url,
        "http://127.0.0.1:8765"
    );
    assert_eq!(
        svc::image_endpoint(&conf, none).url,
        "http://127.0.0.1:1234"
    );

    // http, not https: this is the machine talking to itself.
    for url in [
        svc::llm_default(),
        svc::audio_default(),
        svc::image_default(),
    ] {
        assert!(url.starts_with("http://"), "{url}");
    }
}

#[test]
fn sec_02_services_1_the_four_servers_s2_bare_host_is_https_and_llm_has_no_env_override() {
    assert_eq!(
        svc::server_url("llm.example.com").as_deref(),
        Some("https://llm.example.com")
    );
    assert_eq!(
        svc::server_url(" http://gpu:8765/ ").as_deref(),
        Some("http://gpu:8765")
    );
    assert_eq!(svc::server_url("   "), None);

    // `llm_endpoint` takes no way to read an env var at all.
    let mut conf = Conf::default();
    conf.server = "gpu.example.com".into();
    assert_eq!(svc::llm_endpoint(&conf).url, "https://gpu.example.com");
    conf.server.clear();
    assert_eq!(svc::llm_endpoint(&conf).url, svc::llm_default());
}

/// audio.cpp's server: box, then `NAIVEPOST_TTS_URL`, then `AUDIOCPP_SERVER`, then the loopback.
#[test]
fn sec_02_services_1_the_four_servers_s3_audio_server_precedence() {
    let env = |pairs: &[(&str, &str)]| {
        let map: BTreeMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |name: &str| map.get(name).cloned()
    };

    // The box wins over both variables: it is the one a user can see and clear.
    let mut conf = Conf::default();
    conf.audio_server = "box.example.com".into();
    assert_eq!(
        svc::audio_endpoint(
            &conf,
            env(&[
                ("NAIVEPOST_TTS_URL", "http://tts-var:1"),
                ("AUDIOCPP_SERVER", "http://cpp-var:2"),
            ])
        )
        .url,
        "https://box.example.com"
    );

    let conf = Conf::default();
    assert_eq!(
        svc::audio_endpoint(
            &conf,
            env(&[
                ("NAIVEPOST_TTS_URL", "http://tts-var:1"),
                ("AUDIOCPP_SERVER", "http://cpp-var:2"),
            ])
        )
        .url,
        "http://tts-var:1"
    );

    assert_eq!(
        svc::audio_endpoint(&conf, env(&[("AUDIOCPP_SERVER", "http://cpp-var:2")])).url,
        "http://cpp-var:2"
    );

    // A variable set to empty is not a setting.
    assert_eq!(
        svc::audio_endpoint(
            &conf,
            env(&[("AUDIOCPP_SERVER", ""), ("NAIVEPOST_TTS_URL", "  ")])
        )
        .url,
        svc::audio_default()
    );

    let mut conf = Conf::default();
    conf.sd_server = "gpu:1234".into();
    assert_eq!(
        svc::image_endpoint(&conf, env(&[("SD_SERVER", "http://var")])).url,
        "https://gpu:1234"
    );
    let conf = Conf::default();
    assert_eq!(
        svc::image_endpoint(&conf, env(&[("SD_SERVER", "http://var")])).url,
        "http://var"
    );
    assert_eq!(
        svc::image_endpoint(&conf, env(&[])).url,
        svc::image_default()
    );
}

#[test]
fn sec_02_services_1_the_four_servers_s4_keys_are_bearer_only_when_non_empty() {
    assert_eq!(
        svc::authorization("sk-abc").as_deref(),
        Some("Bearer sk-abc")
    );
    // Trimmed, so a key pasted with a newline still authenticates.
    assert_eq!(
        svc::authorization("  sk-abc \n").as_deref(),
        Some("Bearer sk-abc")
    );
    assert_eq!(svc::authorization(""), None);
    assert_eq!(svc::authorization("   "), None);

    let mut conf = Conf::default();
    conf.key = "  llm-key ".into();
    conf.sd_key = "sd-key".into();
    fn none(_: &str) -> Option<String> {
        None
    }
    assert_eq!(svc::llm_endpoint(&conf).key, "  llm-key ");
    assert_eq!(
        svc::authorization(&svc::llm_endpoint(&conf).key).as_deref(),
        Some("Bearer llm-key")
    );
    assert_eq!(svc::audio_endpoint(&conf, none).key, "");
    assert_eq!(svc::audio_endpoint(&conf, none).key.trim(), "");
    assert_eq!(svc::image_endpoint(&conf, none).key, "sd-key");
}

#[test]
fn sec_02_services_1_the_four_servers_s5_api_table_paths_and_methods() {
    let cases = [
        (svc::Kind::Chat, "POST", "/v1/chat/completions"),
        (svc::Kind::ListModels, "GET", "/v1/models"),
        (svc::Kind::Health, "GET", "/health"),
        (svc::Kind::Upload, "POST", "/v1/ui/upload"),
        (svc::Kind::RunTask, "POST", "/v1/tasks/run"),
        (svc::Kind::Speech, "POST", "/v1/audio/speech"),
        (svc::Kind::UnloadAll, "POST", "/v1/tasks/unload_all_models"),
        (svc::Kind::Capabilities, "GET", "/sdcpp/v1/capabilities"),
        (svc::Kind::SubmitImage, "POST", "/sdcpp/v1/img_gen"),
    ];
    for (kind, method, path) in cases {
        assert_eq!(kind.method(), method, "{kind:?}");
        assert_eq!(kind.path(None), path, "{kind:?}");
    }

    assert_eq!(
        svc::Kind::PollImage.path(Some("job-7")).as_str(),
        "/sdcpp/v1/jobs/job-7"
    );
    assert_eq!(
        svc::Kind::CancelImage.path(Some("job-7")).as_str(),
        "/sdcpp/v1/jobs/job-7/cancel"
    );
}

/// No timeout for the work, twenty seconds for housekeeping.
#[test]
fn sec_02_services_1_the_four_servers_s6_timeouts_and_cancel_context() {
    let untimed = [
        svc::Kind::Chat,
        svc::Kind::ListModels,
        svc::Kind::Health,
        svc::Kind::Upload,
        svc::Kind::RunTask,
        svc::Kind::Speech,
        svc::Kind::Capabilities,
        svc::Kind::SubmitImage,
        svc::Kind::PollImage,
        svc::Kind::CancelImage,
    ];
    for kind in untimed {
        assert_eq!(svc::timeout_for(kind), None, "{kind:?}");
    }
    // Housekeeping is best-effort: its failure never fails a run.
    assert_eq!(
        svc::timeout_for(svc::Kind::UnloadAll),
        Some(Duration::from_secs(20))
    );
    assert_eq!(svc::UNLOAD_TIMEOUT, Duration::from_secs(20));

    // Every kind rides the cancel context, so a ⏹ during a long call does not leave the app waiting.
    for kind in [
        svc::Kind::Chat,
        svc::Kind::ListModels,
        svc::Kind::Health,
        svc::Kind::Upload,
        svc::Kind::RunTask,
        svc::Kind::Speech,
        svc::Kind::UnloadAll,
        svc::Kind::Capabilities,
        svc::Kind::SubmitImage,
        svc::Kind::PollImage,
        svc::Kind::CancelImage,
    ] {
        assert!(svc::rides_cancel_context(kind), "{kind:?}");
    }
}

#[test]
fn sec_02_services_1_the_four_servers_s7_settings_are_reread_per_request() {
    let root = temp_dir("per-request");
    let paths = paths(&root);
    update(&paths, |conf| {
        conf.audio_server = "http://first:8765".into()
    })
    .expect("write first server url");

    fn none(_: &str) -> Option<String> {
        None
    }
    assert_eq!(
        svc::endpoint_for(&paths, svc::Server::Audio, none).url,
        "http://first:8765"
    );

    update(&paths, |conf| {
        conf.audio_server = "http://second:8765".into()
    })
    .expect("write second server url");
    assert_eq!(
        svc::endpoint_for(&paths, svc::Server::Audio, none).url,
        "http://second:8765"
    );

    update(&paths, |conf| conf.asr_model = "whisper-large".into()).expect("write asr model");
    let conf = settings::read(&paths).expect("read back");
    assert_eq!(svc::asr_model(&conf), "whisper-large");

    // An unreadable file resolves to the default rather than failing the request.
    std::fs::remove_file(paths.conf_path()).expect("remove conf");
    assert_eq!(
        svc::endpoint_for(&paths, svc::Server::Llm, none).url,
        svc::llm_default()
    );
}

#[test]
fn sec_02_services_1_the_four_servers_s8_model_ids_default_then_override() {
    assert_eq!(svc::ASR_MODEL, "qwen3-asr");
    assert_eq!(svc::DIAR_MODEL, "sortformer-diar");
    assert_eq!(svc::TTS_MODEL, "index-tts2");
    assert_eq!(svc::SEP_MODEL, "bs-roformer");

    let conf = Conf::default();
    assert_eq!(svc::asr_model(&conf), "qwen3-asr");
    assert_eq!(svc::diar_model(&conf), "sortformer-diar");
    assert_eq!(svc::tts_model(&conf), "index-tts2");
    assert_eq!(svc::sep_model(&conf), "bs-roformer");

    let mut conf = Conf::default();
    conf.asr_model = "whisper-large-v3".into();
    conf.diar_model = "   ".into();
    conf.tts_model = "my-voice-model".into();
    assert_eq!(svc::asr_model(&conf), "whisper-large-v3");
    assert_eq!(svc::diar_model(&conf), "sortformer-diar");
    assert_eq!(svc::tts_model(&conf), "my-voice-model");
    assert_eq!(svc::sep_model(&conf), "bs-roformer");
}

#[test]
fn sec_02_services_1_the_four_servers_s9_aligner_is_picked_by_task() {
    let model = |id: &str, task: &str| svc::AudioModel {
        id: id.into(),
        family: "qwen3".into(),
        task: task.into(),
    };
    // Sorted plainly, the weaker aligner would come first by name; the preference prevents that.
    let models = vec![
        model("aab-alignment-ctc", "align"),
        model(svc::ALIGN_PREFERENCE, "align"),
        model("qwen3-asr", "asr"),
    ];

    assert_eq!(svc::ALIGN_PREFERENCE, "qwen3-aligner");
    // Empty box: declared aligners only, preference first; the asr model is never offered.
    assert_eq!(
        svc::pick_aligner("", &models).as_deref(),
        Some("qwen3-aligner")
    );
    let only_weak = vec![
        model("aab-alignment-ctc", "align"),
        model("qwen3-asr", "asr"),
    ];
    assert_eq!(
        svc::pick_aligner("", &only_weak).as_deref(),
        Some("aab-alignment-ctc")
    );

    let three = vec![
        model("aab-alignment-ctc", "align"),
        model("qwen3-aligner", "align"),
        model("other-aligner", "align"),
    ];
    assert_eq!(
        svc::pick_aligner("aab-alignment-ctc", &three).as_deref(),
        Some("aab-alignment-ctc")
    );

    // An undeclared name is a miss with no substitute: a guess would align through a model nobody chose.
    assert_eq!(svc::pick_aligner("not-here", &three), None);
    assert_eq!(svc::pick_aligner("qwen3-asr", &models), None);
    assert_eq!(svc::pick_aligner("", &[model("qwen3-asr", "asr")]), None);
    assert_eq!(svc::pick_aligner("", &[]), None);

    let body = r#"{"object":"list","data":[
        {"id":"qwen3-asr","object":"model","owned_by":"audio.cpp","family":"nemotron","task":"asr"},
        {"id":"qwen3-aligner","object":"model","owned_by":"audio.cpp","family":"qwen3","task":"align"}
    ]}"#;
    let parsed = svc::parse_models(body);
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[1].id, "qwen3-aligner");
    assert_eq!(parsed[1].task, "align");
    assert_eq!(svc::parse_models("not json"), Vec::<svc::AudioModel>::new());
}

/// Only a shipped default's message names an install command.
#[test]
fn sec_02_services_1_the_four_servers_s10_missing_model_names_the_server_and_its_models() {
    let model = |id: &str, task: &str| svc::AudioModel {
        id: id.into(),
        family: String::new(),
        task: task.into(),
    };
    let models = vec![model("sortformer-diar", "diar"), model("qwen3-asr", "asr")];
    let url = "http://127.0.0.1:8765";

    let msg = svc::missing_model(
        url,
        &models,
        svc::SEP_MODEL,
        svc::Need {
            task: "sep",
            step: "Prepare",
        },
    );
    assert!(msg.contains(url), "{msg}");
    assert!(msg.contains("qwen3-asr"), "{msg}");
    assert!(msg.contains("sortformer-diar"), "{msg}");
    // Sorted, so the same server answers the same way twice.
    assert!(
        msg.find("qwen3-asr").unwrap() < msg.find("sortformer-diar").unwrap(),
        "{msg}"
    );
    assert!(
        msg.contains(
            "docker compose exec audio python3 tools/model_manager_v2.py install bs_roformer_q8_0 --models-root models"
        ),
        "{msg}"
    );

    // A hand-picked id gets the same message with no command: its weights would be a guess.
    let msg = svc::missing_model(
        url,
        &models,
        "my-separation-model",
        svc::Need {
            task: "sep",
            step: "Prepare",
        },
    );
    assert!(msg.contains("my-separation-model"), "{msg}");
    assert!(!msg.contains("model_manager_v2.py"), "{msg}");

    let msg = svc::missing_model(
        url,
        &models,
        "qwen3-asr",
        svc::Need {
            task: "sep",
            step: "Prepare",
        },
    );
    assert!(msg.contains("task"), "{msg}");
    assert!(msg.contains("\"asr\""), "{msg}");
    assert!(msg.contains("\"sep\""), "{msg}");

    assert_eq!(svc::install_package(svc::ASR_MODEL), None);
    assert_eq!(
        svc::install_package(svc::DIAR_MODEL),
        Some("sortformer_diar_4spk_v1_q8_0")
    );
    assert_eq!(
        svc::install_package(svc::SEP_MODEL),
        Some("bs_roformer_q8_0")
    );
    assert_eq!(svc::install_package(svc::TTS_MODEL), None);
    assert_eq!(svc::install_package("whisper-large-v3"), None);
}

/// So one build runs frames, waveforms, cuts and encodes.
#[test]
fn sec_02_services_1_the_four_servers_s11_ffprobe_comes_from_ffmpegs_folder() {
    assert_eq!(svc::ffprobe_for("", "/usr/bin/ffprobe"), "/usr/bin/ffprobe");

    assert_eq!(
        svc::ffprobe_for("/opt/ffmpeg-7/bin/ffmpeg", "ffprobe"),
        "/opt/ffmpeg-7/bin/ffprobe"
    );
    assert_eq!(
        svc::ffprobe_for("/opt/ffmpeg-7/bin/ffmpeg-7.1", "ffprobe"),
        "/opt/ffmpeg-7/bin/ffprobe-7.1"
    );
    assert_eq!(svc::ffprobe_for("ffmpeg", "ffprobe"), "ffprobe");

    let probe = svc::ffprobe_for("/srv/tools/ffmpeg", "ffprobe");
    let probe = Path::new(&probe);
    assert_eq!(probe.parent(), Some(Path::new("/srv/tools")));
    assert_eq!(probe.file_name().unwrap().to_str().unwrap(), "ffprobe");
}

/// One request at a time per server (§1): slot keys like `LLM_SLOTS` still read, and the next save drops them.
#[test]
fn sec_02_services_1_the_four_servers_s12_old_slot_counts_are_read_and_dropped() {
    let root = temp_dir("slots");
    let paths = paths(&root);
    write_conf_lines(
        &paths,
        &[
            "AUDIOCPP_SERVER=http://127.0.0.1:8765",
            "AUDIOCPP_ASR_SLOTS=2",
            "LLM_SLOTS=3",
        ],
    )
    .expect("write an older build's conf");
    let conf = settings::read(&paths).expect("a conf with old slot counts still reads");
    assert_eq!(conf.audio_server, "http://127.0.0.1:8765");
    settings::save(&paths, &conf).expect("save it back");
    let written = std::fs::read_to_string(paths.conf_path()).expect("the conf");
    for key in settings::RETIRED_SLOT_KEYS {
        assert!(
            !written.contains(key),
            "{key} is dropped on save:\n{written}"
        );
    }
}

#[test]
fn sec_02_services_1_the_four_servers_s13_every_kind_is_recorded_with_its_cost() {
    let root = temp_dir("log");
    let tree = Tree::new(root.join("demo.naivepost")).expect("a project folder");

    let row = |kind: svc::Kind, service: Service, job: Option<&str>, outcome: Outcome| Request {
        started: "2026-09-19 12:00:00.000".into(),
        run: "2026-09-19T12-00-00Z".into(),
        step: "narrate".into(),
        job: job.unwrap_or_default().to_string(),
        service,
        model: svc::ASR_MODEL.into(),
        kind: match kind {
            svc::Kind::Chat => "chat",
            svc::Kind::ListModels => "models",
            svc::Kind::Upload => "upload",
            svc::Kind::RunTask => "asr",
            svc::Kind::Speech => "tts",
            svc::Kind::SubmitImage | svc::Kind::PollImage => "image",
            _ => "health",
        }
        .into(),
        sent_bytes: Some(4096),
        received_bytes: Some(512),
        first_byte_s: Some(0.012),
        on_wire_s: Some(1.234),
        outcome,
        attempt: 1,
        ..Default::default()
    };

    let calls = [
        (svc::Kind::Chat, Service::Llm, None, Outcome::Ok),
        (svc::Kind::ListModels, Service::Llm, None, Outcome::Ok),
        (svc::Kind::Health, Service::Audio, None, Outcome::Ok),
        (svc::Kind::Upload, Service::Audio, None, Outcome::Ok),
        (svc::Kind::RunTask, Service::Audio, None, Outcome::Ok),
        (svc::Kind::Speech, Service::Audio, None, Outcome::Ok),
        (svc::Kind::UnloadAll, Service::Audio, None, Outcome::Ok),
        (svc::Kind::Capabilities, Service::Image, None, Outcome::Ok),
        (svc::Kind::SubmitImage, Service::Image, None, Outcome::Ok),
        (
            svc::Kind::PollImage,
            Service::Image,
            Some("job-7"),
            Outcome::Ok,
        ),
        (svc::Kind::Speech, Service::Audio, None, Outcome::Cancelled),
    ];
    let count = calls.len();
    for (kind, service, job, outcome) in calls.into_iter() {
        requests::record(&tree, &row(kind, service, job, outcome)).expect("record a request");
    }

    let rows = requests::read(&tree).expect("read the log");
    assert_eq!(rows.len(), count);
    for row in &rows {
        assert_eq!(row.on_wire_s, Some(1.23));
        assert_eq!(row.sent_bytes, Some(4096));
        assert_eq!(row.received_bytes, Some(512));
        assert_eq!(row.model, "qwen3-asr");
    }
    let cancelled = rows
        .iter()
        .find(|r| r.outcome == Outcome::Cancelled)
        .expect("a cancelled row");
    assert_eq!(cancelled.kind, "tts");
    assert_eq!(cancelled.service, Service::Audio);

    let paths_of = |kind: svc::Kind, job: Option<&str>| {
        format!(
            "{}{}",
            match kind {
                svc::Kind::Chat | svc::Kind::ListModels => svc::llm_default(),
                svc::Kind::Capabilities | svc::Kind::SubmitImage | svc::Kind::PollImage =>
                    svc::image_default(),
                _ => svc::audio_default(),
            },
            kind.path(job)
        )
    };
    assert_eq!(
        paths_of(svc::Kind::Chat, None),
        "http://127.0.0.1:8731/v1/chat/completions"
    );
    assert_eq!(
        paths_of(svc::Kind::UnloadAll, None),
        "http://127.0.0.1:8765/v1/tasks/unload_all_models"
    );
    assert_eq!(
        paths_of(svc::Kind::PollImage, Some("job-7")).as_str(),
        "http://127.0.0.1:1234/sdcpp/v1/jobs/job-7"
    );
}

#[test]
fn sec_02_services_1_the_four_servers_s14_model_choice_survives_the_settings_file() {
    let root = temp_dir("model-round-trip");
    let paths = paths(&root);

    update(&paths, |conf| {
        conf.audio_server = "gpu:8765".into();
        conf.audio_key = "audio-key".into();
        conf.asr_model = "whisper-large-v3".into();
        conf.align_model = "aab-alignment-ctc".into();
    })
    .expect("write model choice");

    let raw = std::fs::read_to_string(paths.conf_path()).expect("read the file");
    for line in [
        "AUDIOCPP_SERVER=\"gpu:8765\"",
        "AUDIOCPP_API_KEY=\"audio-key\"",
        "AUDIOCPP_ASR_MODEL=\"whisper-large-v3\"",
        "AUDIOCPP_ALIGN_MODEL=\"aab-alignment-ctc\"",
    ] {
        assert!(raw.contains(line), "{raw}");
    }

    let conf = settings::read(&paths).expect("read back");
    fn none(_: &str) -> Option<String> {
        None
    }
    let endpoint = svc::audio_endpoint(&conf, none);
    assert_eq!(endpoint.url, "https://gpu:8765");
    assert_eq!(
        svc::authorization(&endpoint.key).as_deref(),
        Some("Bearer audio-key")
    );
    assert_eq!(svc::asr_model(&conf), "whisper-large-v3");
    let models = vec![
        svc::AudioModel {
            id: "aab-alignment-ctc".into(),
            family: String::new(),
            task: "align".into(),
        },
        svc::AudioModel {
            id: "qwen3-aligner".into(),
            family: String::new(),
            task: "align".into(),
        },
    ];
    assert_eq!(
        svc::pick_aligner(&conf.align_model, &models).as_deref(),
        Some("aab-alignment-ctc")
    );

    update(&paths, |conf| {
        conf.asr_model.clear();
        conf.align_model.clear();
    })
    .expect("clear model choice");
    let conf = settings::read(&paths).expect("read back again");
    assert_eq!(svc::asr_model(&conf), "qwen3-asr");
    assert_eq!(
        svc::pick_aligner(&conf.align_model, &models).as_deref(),
        Some("qwen3-aligner")
    );
}
