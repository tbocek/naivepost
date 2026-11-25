//! The model list and the Settings probes (`spec/09-llm-and-tools.md` §9; wording in 03-shell F0.13).

use crate::checks;
use serde_json::Value;

pub const LIST_MODELS_SECONDS: u64 = 15;

pub const ENDPOINT: &str = "/v1/models";

pub fn request() -> (&'static str, &'static str, u64) {
    ("GET", ENDPOINT, LIST_MODELS_SECONDS)
}

pub fn parse_ids(body: &Value) -> Vec<String> {
    let Some(entries) = body.get("data").and_then(Value::as_array) else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| entry.get("id").and_then(Value::as_str))
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect()
}

/// §9: a refusal (401 without the key, 404 on a server that lists nothing there) is said with its status and the
/// server's own words, not as an empty list.
pub fn reply_answer(status: u16, body: &str) -> Result<String, String> {
    if (200..300).contains(&status) {
        return Ok(body.to_string());
    }
    let said: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let said: String = said.chars().take(160).collect();
    let why = match status {
        401 | 403 => " -- check the API key",
        404 => " -- this server lists no models there",
        _ => "",
    };
    if said.is_empty() {
        Err(format!("{ENDPOINT} answered {status}{why}"))
    } else {
        Err(format!("{ENDPOINT} answered {status}{why}: {said}"))
    }
}

pub fn list_verdict(ids: &[String]) -> Result<String, String> {
    if ids.is_empty() {
        return Err(format!(
            "{ENDPOINT} answered with no models -- nothing to pick"
        ));
    }
    Ok(format!("{} model(s) served", ids.len()))
}

pub fn use_choice(ids: &[String], chosen: &str) -> Result<String, String> {
    let chosen = chosen.trim();
    if chosen.is_empty() {
        return Err("no model picked -- choose one from the list".to_string());
    }
    if ids.iter().any(|id| id == chosen) {
        return Ok(chosen.to_string());
    }
    Err(format!(
        "{chosen:?} is not one of the models {ENDPOINT} listed"
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    pub name: &'static str,
    /// Before the probe is called a failure.
    pub seconds: u64,
    pub max_tokens: Option<u32>,
    /// `false` is the plain completion.
    pub vision: bool,
}

/// One completion, then one red-square vision probe.
pub fn probes() -> [Probe; 2] {
    [
        Probe {
            name: "LLM",
            seconds: checks::LLM_TEST_SECONDS,
            max_tokens: Some(checks::LLM_TEST_MAX_TOKENS),
            vision: false,
        },
        Probe {
            name: "LLM vision",
            seconds: checks::VISION_TEST_SECONDS,
            max_tokens: None,
            vision: true,
        },
    ]
}

pub fn probe_passes(probe: &Probe, reply: &str) -> Result<String, String> {
    if probe.vision {
        return checks::vision_verdict(reply);
    }
    if reply.trim().is_empty() {
        return Err("the model answered nothing at all".to_string());
    }
    Ok(format!("answered {:?}", reply.trim()))
}
