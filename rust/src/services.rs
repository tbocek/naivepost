//! The four servers, spec/02-services.md §1.

use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

use crate::settings::{self, Conf, Paths};

pub const LLM_PORT: u16 = 8731;

pub const AUDIO_PORT: u16 = 8765;

pub const SD_PORT: u16 = 1234;

/// The compiled-in audio model ids: what an empty box means.
pub const ASR_MODEL: &str = "qwen3-asr";
pub const DIAR_MODEL: &str = "sortformer-diar";
pub const TTS_MODEL: &str = "index-tts2";
pub const SEP_MODEL: &str = "bs-roformer";

/// A preference, not a demand: the server's models declared for `align` decide ([`pick_aligner`]).
pub const ALIGN_PREFERENCE: &str = "qwen3-aligner";

/// The packages the shipped defaults install from (§1's hint); only these exist.
pub const DIAR_PACKAGE: &str = "sortformer_diar_4spk_v1_q8_0";
pub const SEP_PACKAGE: &str = "bs_roformer_q8_0";

pub const UNLOAD_TIMEOUT: Duration = Duration::from_secs(20);

/// Loopback defaults: `http`, since this is the machine talking to itself.
pub fn llm_default() -> String {
    format!("http://127.0.0.1:{LLM_PORT}")
}

pub fn audio_default() -> String {
    format!("http://127.0.0.1:{AUDIO_PORT}")
}

pub fn image_default() -> String {
    format!("http://127.0.0.1:{SD_PORT}")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub url: String,
    /// Already trimmed; empty means the server wants no key.
    pub key: String,
}

/// `None` when the box is empty and the loopback default applies (§1).
pub fn server_url(raw: &str) -> Option<String> {
    let url = raw.trim().trim_end_matches('/');
    if url.is_empty() {
        return None;
    }
    Some(if url.contains("://") {
        url.to_string()
    } else {
        format!("https://{url}")
    })
}

/// `None` when there is no key: an empty Bearer reads as a bad request to some servers (§1).
pub fn authorization(key: &str) -> Option<String> {
    let key = key.trim();
    (!key.is_empty()).then(|| format!("Bearer {key}"))
}

/// Which server a request is aimed at; ffmpeg and ffprobe are not a server ([`ffprobe_for`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Server {
    Llm,
    Audio,
    Image,
}

/// No environment override (§1): a stale export must not outrank what the box says.
pub fn llm_endpoint(conf: &Conf) -> Endpoint {
    Endpoint {
        url: server_url(&conf.server).unwrap_or_else(llm_default),
        key: conf.key.clone(),
    }
}

/// A server that refuses uploads at all (§03-shell §8).
pub fn upload_refused(status: u16, body: &str) -> Option<String> {
    if !matches!(status, 401 | 403 | 405) {
        return None;
    }
    let mut fix =
        "the audio.cpp server refuses uploads -- start it with --ui-management".to_string();
    if let Some(folder) = named_path(body) {
        fix.push_str(&format!(
            ", and mount {folder} into the container so it can read what is uploaded"
        ));
    }
    Some(fix)
}

/// The first absolute path in a server's message: the part of audio.cpp's sentence worth quoting back.
fn named_path(body: &str) -> Option<&str> {
    body.split_whitespace()
        .map(|word| {
            word.trim_matches(|c: char| {
                !c.is_ascii_alphanumeric() && !matches!(c, '/' | '.' | '_' | '-')
            })
        })
        .find(|word| word.starts_with('/') && word.len() > 1)
}

pub fn upload_path(reply: &serde_json::Value) -> Result<String, String> {
    match reply.get("path").and_then(|value| value.as_str()) {
        Some(path) if !path.is_empty() => Ok(path.to_string()),
        _ => Err(format!(
            "the audio.cpp server accepted the upload without naming where it put it: {reply}"
        )),
    }
}

pub fn audio_endpoint(conf: &Conf, env: impl Fn(&str) -> Option<String>) -> Endpoint {
    let url = server_url(&conf.audio_server)
        .or_else(|| server_url(&env("NAIVEPOST_TTS_URL").unwrap_or_default()))
        .or_else(|| server_url(&env("AUDIOCPP_SERVER").unwrap_or_default()))
        .unwrap_or_else(audio_default);
    Endpoint {
        url,
        key: conf.audio_key.clone(),
    }
}

/// sd.cpp's server: the settings box, then `SD_SERVER`, then the loopback.
pub fn image_endpoint(conf: &Conf, env: impl Fn(&str) -> Option<String>) -> Endpoint {
    let url = server_url(&conf.sd_server)
        .or_else(|| server_url(&env("SD_SERVER").unwrap_or_default()))
        .unwrap_or_else(image_default);
    Endpoint {
        url,
        key: conf.sd_key.clone(),
    }
}

pub fn endpoint_for(
    paths: &Paths,
    which: Server,
    env: impl Fn(&str) -> Option<String>,
) -> Endpoint {
    let conf = settings::read(paths).unwrap_or_default();
    match which {
        Server::Llm => llm_endpoint(&conf),
        Server::Audio => audio_endpoint(&conf, &env),
        Server::Image => image_endpoint(&conf, env),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Chat,
    ListModels,
    Health,
    Upload,
    RunTask,
    Speech,
    UnloadAll,
    Capabilities,
    SubmitImage,
    PollImage,
    CancelImage,
}

impl Kind {
    pub fn method(self) -> &'static str {
        match self {
            Self::Chat
            | Self::Upload
            | Self::RunTask
            | Self::Speech
            | Self::UnloadAll
            | Self::SubmitImage
            | Self::CancelImage => "POST",
            Self::ListModels | Self::Health | Self::Capabilities | Self::PollImage => "GET",
        }
    }

    /// `job` is the sd.cpp job id the two job kinds need.
    pub fn path(self, job: Option<&str>) -> String {
        match self {
            Self::Chat => "/v1/chat/completions".into(),
            Self::ListModels => "/v1/models".into(),
            Self::Health => "/health".into(),
            Self::Upload => "/v1/ui/upload".into(),
            Self::RunTask => "/v1/tasks/run".into(),
            Self::Speech => "/v1/audio/speech".into(),
            Self::UnloadAll => "/v1/tasks/unload_all_models".into(),
            Self::Capabilities => "/sdcpp/v1/capabilities".into(),
            Self::SubmitImage => "/sdcpp/v1/img_gen".into(),
            // No id is a caller bug; an empty id would ask for `/jobs/`, which reads like a vanished job.
            Self::PollImage => format!("/sdcpp/v1/jobs/{}", job.unwrap_or("<no job id>")),
            Self::CancelImage => {
                format!("/sdcpp/v1/jobs/{}/cancel", job.unwrap_or("<no job id>"))
            }
        }
    }
}

/// `None` means no client timeout at all.
pub fn timeout_for(kind: Kind) -> Option<Duration> {
    match kind {
        Kind::UnloadAll => Some(UNLOAD_TIMEOUT),
        _ => None,
    }
}

pub fn rides_cancel_context(kind: Kind) -> bool {
    // A per-kind table the spec could change; today every row says yes (§1).
    let _ = kind;
    true
}

pub fn asr_model(conf: &Conf) -> &str {
    pick(&conf.asr_model, ASR_MODEL)
}

pub fn diar_model(conf: &Conf) -> &str {
    pick(&conf.diar_model, DIAR_MODEL)
}

pub fn tts_model(conf: &Conf) -> &str {
    pick(&conf.tts_model, TTS_MODEL)
}

pub fn sep_model(conf: &Conf) -> &str {
    pick(&conf.sep_model, SEP_MODEL)
}

fn pick<'a>(value: &'a str, default: &'a str) -> &'a str {
    if value.trim().is_empty() {
        default
    } else {
        value
    }
}

/// One model a server declares; `task` is what §1's aligner rule keys off.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct AudioModel {
    pub id: String,
    #[serde(default)]
    pub family: String,
    #[serde(default)]
    pub task: String,
}

/// A body that does not parse is an empty list: the missing model's own message reports it later.
pub fn parse_models(body: &str) -> Vec<AudioModel> {
    #[derive(Deserialize)]
    struct Catalog {
        #[serde(default)]
        data: Vec<AudioModel>,
    }
    serde_json::from_str::<Catalog>(body)
        .map(|c| c.data)
        .unwrap_or_default()
}

pub fn pick_aligner(configured: &str, models: &[AudioModel]) -> Option<String> {
    let declared = |id: &str| models.iter().any(|m| m.task == "align" && m.id == id);
    let wanted = configured.trim();
    if !wanted.is_empty() {
        // A hand-picked id the server does not serve stays a miss: no guessing another.
        return declared(wanted).then(|| wanted.to_string());
    }
    let mut ids: Vec<&str> = models
        .iter()
        .filter(|m| m.task == "align")
        .map(|m| m.id.as_str())
        .collect();
    ids.sort_by_key(|id| (*id != ALIGN_PREFERENCE, *id));
    ids.first().map(|id| id.to_string())
}

/// `None` for any id this build does not ship with.
pub fn install_package(id: &str) -> Option<&'static str> {
    match id {
        DIAR_MODEL => Some(DIAR_PACKAGE),
        SEP_MODEL => Some(SEP_PACKAGE),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Need<'a> {
    pub task: &'a str,
    pub step: &'a str,
}

pub fn missing_model(
    url: &str,
    models: &[AudioModel],
    wanted_id: &str,
    needed: Need<'_>,
) -> String {
    let Need {
        task: wanted_task,
        step,
    } = needed;
    if let Some(model) = models.iter().find(|m| m.id == wanted_id) {
        // Present but declared for another task: usually a catalog entry copied with its task unchanged.
        return format!(
            "{wanted_id:?} on {url} is declared task {:?}, but {step} needs {wanted_task:?} there",
            model.task
        );
    }
    let mut ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
    ids.sort();
    let how = match install_package(wanted_id) {
        Some(package) => format!(
            " (the weights install with: docker compose exec audio python3 tools/model_manager_v2.py install {package} --models-root models)"
        ),
        None => String::new(),
    };
    format!(
        "the audio.cpp server at {url} serves {}, but not {wanted_id:?} -- add it on that \
         server's own model page in the browser, or in the config-audiocpp.json it reads at \
         startup followed by docker compose up -d --force-recreate audio{how}",
        ids.join(", ")
    )
}

pub fn ffprobe_for(configured_ffmpeg: &str, on_path: &str) -> String {
    let ffmpeg = configured_ffmpeg.trim();
    if ffmpeg.is_empty() {
        return on_path.to_string();
    }
    match Path::new(ffmpeg).file_name().and_then(|n| n.to_str()) {
        Some(name) if name.starts_with("ffmpeg") => {
            let dir = Path::new(ffmpeg).parent().unwrap_or(Path::new(""));
            dir.join(name.replacen("ffmpeg", "ffprobe", 1))
                .display()
                .to_string()
        }
        // Not an ffmpeg binary: look for ffprobe in its directory.
        _ => Path::new(ffmpeg)
            .parent()
            .unwrap_or(Path::new(""))
            .join("ffprobe")
            .display()
            .to_string(),
    }
}
