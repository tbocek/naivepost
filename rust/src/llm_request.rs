//! §09-llm-and-tools#1-request-contract — what is sent to a chat server and what comes back.

use serde_json::{json, Value};

use crate::checks;
use crate::exchanges::{Message, Mode, Part, ToolCall};
use crate::llm_budget;
use crate::tools::Tool;

pub const NO_MODEL: &str = "no LLM model configured -- use the gear button";

pub fn model_required(model: &str) -> Result<&str, String> {
    let model = model.trim();
    if model.is_empty() {
        return Err(NO_MODEL.to_string());
    }
    Ok(model)
}

/// Compared by prefix: a server may append `; charset=utf-8`.
pub const EVENT_STREAM: &str = "text/event-stream";

// The sampling four are sent whatever the mode: they describe how the model samples, not how much it thinks (§1).
pub const TOP_P: f64 = 0.95;
pub const TOP_K: u32 = 20;
/// No floor under a token's probability, so a rare-but-right word survives.
pub const MIN_P: f64 = 0.0;
/// Nothing is discouraged from repeating: structured answers legitimately repeat field names.
pub const PRESENCE_PENALTY: f64 = 0.0;

/// Full temperature: reasoning that has to reach a surprising connection is hurt by a greedy sample.
pub const THINKING_TEMPERATURE: f64 = 1.0;
pub const THINKING_MAX_TOKENS: u32 = 65536;
pub const EXECUTE_TEMPERATURE: f64 = 0.6;
pub const EXECUTE_MAX_TOKENS: u32 = 8192;

pub fn thinking_switch(mode: Mode) -> Value {
    let thinking = matches!(mode, Mode::Thinking);
    json!({
        "enable_thinking": thinking,
        "preserve_thinking": true,
        "chat_template_kwargs": { "enable_thinking": thinking, "preserve_thinking": true },
    })
}

/// A data URL, so the exchange page shows exactly what the model saw without a second copy of the frame.
pub fn data_url(bytes: &[u8], mime: &str) -> String {
    format!("data:{mime};base64,{}", checks::base64(bytes))
}

pub fn message_parts(parts: &[Part]) -> Vec<Value> {
    parts
        .iter()
        .filter_map(|part| match part {
            Part::Text(text) => Some(json!({ "type": "text", "text": text })),
            Part::Image(url) => Some(json!({ "type": "image_url", "image_url": { "url": url } })),
            Part::Call { .. } => None,
        })
        .collect()
}

/// An assistant turn's [`Part::Call`]s go out as `tool_calls` with ids; each later `tool` message carries the next id.
pub fn wire_messages(messages: &[Message]) -> Vec<Value> {
    let mut waiting: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    messages
        .iter()
        .enumerate()
        .map(|(index, message)| {
            let mut out = json!({
                "role": message.role,
                "content": message_parts(&message.parts),
            });
            let calls: Vec<Value> = message
                .parts
                .iter()
                .filter_map(|part| match part {
                    Part::Call { name, args } => Some((name, args)),
                    _ => None,
                })
                .enumerate()
                .map(|(k, (name, args))| {
                    let id = format!("call_{index}_{k}");
                    waiting.push_back(id.clone());
                    json!({
                        "id": id,
                        "type": "function",
                        "function": { "name": name, "arguments": args },
                    })
                })
                .collect();
            if !calls.is_empty() {
                out["tool_calls"] = json!(calls);
                let said = message
                    .parts
                    .iter()
                    .any(|part| matches!(part, Part::Text(text) if !text.trim().is_empty()));
                if !said {
                    out["content"] = json!("");
                }
            }
            if message.role == "tool" {
                if let Some(id) = waiting.pop_front() {
                    out["tool_call_id"] = json!(id);
                }
            }
            out
        })
        .collect()
}

pub fn body(
    step: &str,
    model: &str,
    messages: &[Message],
    mode: Mode,
    tools: Option<&[Tool]>,
    streaming: bool,
) -> Result<Value, String> {
    let model = model_required(model)?;
    // §09 §5: the cap is checked where every chat request is built.
    llm_budget::check(step, llm_budget::chars(messages))?;
    let (temperature, max_tokens) = match mode {
        Mode::Thinking => (THINKING_TEMPERATURE, THINKING_MAX_TOKENS),
        Mode::Execute => (EXECUTE_TEMPERATURE, EXECUTE_MAX_TOKENS),
    };
    let mut body = json!({
        "model": model,
        "messages": wire_messages(messages),
        "top_p": TOP_P,
        "top_k": TOP_K,
        "min_p": MIN_P,
        "presence_penalty": PRESENCE_PENALTY,
        "temperature": temperature,
        "max_tokens": max_tokens,
    });
    // Merged in, not nested: the switch's two copies sit at the top level and inside `chat_template_kwargs`.
    let switch = thinking_switch(mode);
    for (key, value) in switch
        .as_object()
        .expect("thinking_switch builds an object")
    {
        body[key] = value.clone();
    }
    if let Some(tools) = tools.filter(|offered| !offered.is_empty()) {
        // With arguments (else llama.cpp's grammar allows only `{}`); the description says when to reach for each tool.
        body["tools"] = json!(crate::web_tools::schemas(tools));
    }
    if streaming {
        body["stream"] = json!(true);
    }
    Ok(body)
}

#[derive(Debug, Clone, Default)]
pub struct Reply {
    pub content: String,
    pub reasoning: String,
    pub tool_calls: Vec<ToolCall>,
    pub finish_reason: String,
}

impl Reply {
    pub fn answer(&self) -> &str {
        &self.content
    }

    pub fn cut_off(&self) -> bool {
        crate::degraded::cut_off(&self.finish_reason)
    }
}

/// Absent, `null` or the wrong type reads as text, never a panic.
fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn finish(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(reason)) if !reason.is_empty() => Some(reason.clone()),
        _ => None,
    }
}

pub fn parse_reply(reply: &Value) -> Reply {
    let choice = reply.get("choices").and_then(|c| c.get(0));
    let message = choice.and_then(|c| c.get("message"));
    Reply {
        content: message
            .and_then(|m| m.get("content"))
            .map(text)
            .unwrap_or_default(),
        reasoning: message
            .and_then(|m| m.get("reasoning_content"))
            .map(text)
            .unwrap_or_default(),
        tool_calls: tool_calls(message.and_then(|m| m.get("tool_calls"))),
        finish_reason: finish(choice.and_then(|c| c.get("finish_reason")))
            .or_else(|| finish(reply.get("finish_reason")))
            .unwrap_or_default(),
    }
}

fn tool_calls(value: Option<&Value>) -> Vec<ToolCall> {
    let Some(list) = value.and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    list.iter()
        .map(|call| {
            let function = call.get("function");
            ToolCall {
                name: function
                    .and_then(|f| f.get("name"))
                    .map(text)
                    .unwrap_or_default(),
                args: function
                    .and_then(|f| f.get("arguments"))
                    .map(text)
                    .unwrap_or_default(),
                result: String::new(),
            }
        })
        .collect()
}

/// A call's list argument, also when the model wrote the list as a JSON string inside the call: 3 of 8 asks of one
/// batch of subtitle lines came so (2026-12-02), and read as no list the whole batch was lost.
pub fn list_argument(args: &Value, name: &str) -> Vec<Value> {
    match args.get(name) {
        Some(Value::Array(list)) => list.clone(),
        Some(Value::String(text)) => match serde_json::from_str(text) {
            Ok(Value::Array(list)) => list,
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

pub fn is_event_stream(content_type: &str) -> bool {
    content_type
        .trim()
        .to_ascii_lowercase()
        .starts_with(EVENT_STREAM)
}

/// §1's response contract: every chat route reads its reply here, as the `content-type` says (stream or JSON).
pub fn reply_from(content_type: &str, body: &str) -> Result<Reply, String> {
    if is_event_stream(content_type) {
        let lines: Vec<&str> = body.lines().collect();
        return Ok(from_events(&lines).reply);
    }
    let parsed: Value =
        serde_json::from_str(body).map_err(|_| "the server's answer is not JSON".to_string())?;
    Ok(parse_reply(&parsed))
}

#[derive(Debug, Clone)]
pub struct Streamed {
    pub reply: Reply,
}

pub fn from_events(lines: &[&str]) -> Streamed {
    let mut content = String::new();
    let mut reasoning = String::new();
    // Index order, not arrival order: a chunk may repeat an index after another index has appeared.
    let mut calls: Vec<(usize, ToolCall)> = Vec::new();
    for line in lines {
        let Some(payload) = line.trim().strip_prefix("data:") else {
            continue;
        };
        let payload = payload.trim();
        if payload == DONE {
            return Streamed {
                reply: assemble(content, reasoning, calls),
            };
        }
        let Ok(chunk) = serde_json::from_str::<Value>(payload) else {
            continue;
        };
        let choice = chunk.get("choices").and_then(|c| c.get(0));
        // Before the delta: a last chunk often carries the final text and its finish_reason together.
        let reason = finish(choice.and_then(|c| c.get("finish_reason")));
        let delta = choice.and_then(|c| c.get("delta"));
        let Some(delta) = delta else { continue };
        if let Some(piece) = delta.get("content").and_then(|c| c.as_str()) {
            content.push_str(piece);
        }
        if let Some(piece) = delta.get("reasoning_content").and_then(|c| c.as_str()) {
            reasoning.push_str(piece);
        }
        for call in delta
            .get("tool_calls")
            .and_then(|t| t.as_array())
            .map(|v| v.iter())
            .unwrap_or_default()
        {
            let index = call
                .get("index")
                .and_then(Value::as_u64)
                .unwrap_or(calls.len() as u64) as usize;
            let slot = match calls.iter_mut().find(|(at, _)| *at == index) {
                Some((_, call)) => call,
                None => {
                    calls.push((
                        index,
                        ToolCall {
                            name: String::new(),
                            args: String::new(),
                            result: String::new(),
                        },
                    ));
                    &mut calls.last_mut().expect("just pushed").1
                }
            };
            let function = call.get("function");
            if let Some(name) = function
                .and_then(|f| f.get("name"))
                .and_then(|n| n.as_str())
            {
                if !name.is_empty() {
                    slot.name = name.to_string();
                }
            }
            if let Some(piece) = function
                .and_then(|f| f.get("arguments"))
                .and_then(|a| a.as_str())
            {
                slot.args.push_str(piece);
            }
        }
        if let Some(reason) = reason {
            let mut reply = assemble(content, reasoning, calls.clone());
            reply.finish_reason = reason;
            return Streamed { reply };
        }
    }
    Streamed {
        reply: assemble(content, reasoning, calls),
    }
}

pub const DONE: &str = "[DONE]";

/// §4's heartbeat counts: one event line's text pieces, each with whether it is reasoning (tool arguments are text).
pub fn delta_text(line: &str) -> Vec<(String, bool)> {
    let Some(payload) = line.trim().strip_prefix("data:") else {
        return Vec::new();
    };
    let Ok(chunk) = serde_json::from_str::<Value>(payload.trim()) else {
        return Vec::new();
    };
    let Some(delta) = chunk
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("delta"))
    else {
        return Vec::new();
    };
    let mut pieces = Vec::new();
    for (key, reasoning) in [
        ("reasoning_content", true),
        ("reasoning", true),
        ("content", false),
    ] {
        if let Some(piece) = delta.get(key).and_then(Value::as_str) {
            if !piece.is_empty() {
                pieces.push((piece.to_string(), reasoning));
            }
        }
    }
    for call in delta
        .get("tool_calls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(piece) = call
            .get("function")
            .and_then(|f| f.get("arguments"))
            .and_then(Value::as_str)
        {
            if !piece.is_empty() {
                pieces.push((piece.to_string(), false));
            }
        }
    }
    pieces
}

fn assemble(content: String, reasoning: String, mut calls: Vec<(usize, ToolCall)>) -> Reply {
    // Back in index order: the wire may interleave two calls.
    calls.sort_by_key(|(index, _)| *index);
    Reply {
        content,
        reasoning,
        tool_calls: calls.drain(..).map(|(_, call)| call).collect(),
        finish_reason: String::new(),
    }
}
