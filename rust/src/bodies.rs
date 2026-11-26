//! The request bodies §5 confirms, and the sd.cpp waits.

use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::services::Kind;

/// A path on the audio.cpp server, only ever from an upload: the server's filesystem is not this machine's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerPath(String);

impl ServerPath {
    /// Only an absolute answer is a path; a relative one would turn a protocol disagreement into "file not found".
    pub fn from_upload(reply: &str) -> Option<Self> {
        let path = reply.trim();
        if path.is_empty() || !path.starts_with('/') {
            return None;
        }
        Some(Self(path.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// `POST /v1/tasks/run` for speech-to-text: `{"audio","language"}` inside the server's `{"model","request"}`.
pub fn asr_body(model: &str, audio: &ServerPath, language: &str) -> Value {
    json!({
        "model": model,
        "request": { "audio": audio.as_str(), "language": language },
    })
}

/// Diarization: `{"audio"}` only (a speaker label has no language).
pub fn diar_body(model: &str, audio: &ServerPath) -> Value {
    json!({ "model": model, "request": { "audio": audio.as_str() } })
}

/// Forced alignment: `{"audio","text","language"}`.
pub fn align_body(model: &str, audio: &ServerPath, text: &str, language: &str) -> Value {
    json!({
        "model": model,
        "request": { "audio": audio.as_str(), "text": text, "language": language },
    })
}

/// `POST /v1/audio/speech`'s one envelope; `options` is the caller's (F4.4), as unknown top-level keys are dropped.
pub fn speech_request(
    model: &str,
    text: &str,
    voice_ref: &ServerPath,
    language: &str,
    options: Value,
) -> Value {
    json!({
        "model": model,
        "input": text,
        "voice_ref": voice_ref.as_str(),
        "language": language,
        "options": options,
    })
}

/// `POST /sdcpp/v1/img_gen`. Empty optional keys are omitted (sd.cpp reads "" as an instruction); `seed` always goes.
/// References go as `ref_images` (conditioning), never `init_image` ("redraw this").
#[allow(clippy::too_many_arguments)]
pub fn img_gen_body(
    prompt: &str,
    negative_prompt: Option<&str>,
    width: Option<u32>,
    height: Option<u32>,
    seed: i64,
    ref_image_data_urls: &[String],
    output_format: Option<&str>,
) -> Value {
    let mut body = Map::new();
    body.insert("prompt".into(), json!(prompt));
    if let Some(negative) = negative_prompt {
        body.insert("negative_prompt".into(), json!(negative));
    }
    if let Some(width) = width {
        body.insert("width".into(), json!(width));
    }
    if let Some(height) = height {
        body.insert("height".into(), json!(height));
    }
    // Always: 0 and -1 are seeds like any other, so "no seed" has no representation here.
    body.insert("seed".into(), json!(seed));
    if !ref_image_data_urls.is_empty() {
        body.insert("ref_images".into(), json!(ref_image_data_urls));
    }
    body.insert("auto_resize_ref_image".into(), json!(true));
    if let Some(format) = output_format {
        body.insert("output_format".into(), json!(format));
    }
    Value::Object(body)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SdWait {
    pub timeout: Duration,
    pub interval: Option<Duration>,
}

/// §5's sd.cpp waits; audio task calls have no client timeout ([`crate::services::timeout_for`]).
pub fn sd_waits(kind: Kind) -> Option<SdWait> {
    let wait = |seconds: u64, interval: Option<Duration>| {
        Some(SdWait {
            timeout: Duration::from_secs(seconds),
            interval,
        })
    };
    match kind {
        // The slowest a healthy server takes to describe itself; longer means starting up or not sd.cpp.
        Kind::Capabilities => wait(15, None),
        // Submit only queues; a minute-long submit is the model loading.
        Kind::SubmitImage => wait(60, None),
        // Polling faster buys nothing; slower shows a finished thumbnail late.
        Kind::PollImage => wait(30, Some(Duration::from_secs(1))),
        // Best effort: cancel hands the card back either way.
        Kind::CancelImage => wait(10, None),
        _ => None,
    }
}
