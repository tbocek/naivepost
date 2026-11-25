//! F4.2's live half: the narration call over real HTTP.

use crate::cut::Seg;
use crate::cut_captions::is_ok as answer_is_ok;
use crate::exchanges::{Message, Mode, Part};
use crate::layout::Tree;
use crate::llm_request;
use crate::narrate_call::Request;
use crate::narrate_pass;
use crate::requests::{Request as TimedRow, Service};
use crate::services;
use crate::settings::{self, Conf};
use crate::tool_loop::{self, Turn};
use crate::tools::Tool;
use serde_json::json;

/// What `requests.tsv` and the run's per-service summary call this job (§09 §10).
pub const STEP: &str = "narrate";

#[derive(Debug, Clone, PartialEq)]
pub struct Round {
    /// The entries document itself, or the entries built from the tool calls.
    pub answer: String,
    pub picks: Vec<Picked>,
    pub used_tools: bool,
    /// More than one means the writer asked for tools and the conversation kept going.
    pub requests: u32,
}

fn assistant_content(reply: &llm_request::Reply) -> String {
    reply.answer().to_string()
}

/// Shared by the ordinary leg and S5's resend-without-tools leg, so both answers are read the same way.
fn turn_of(sent: &crate::server_leg::Sent, last_answer: &mut String) -> Result<Turn, String> {
    let reply = llm_request::reply_from(&sent.content_type, &sent.body)
        .map_err(|why| format!("{STEP}: {why}"))?;
    // `tool_loop` reads `finish` off the turn: detected by name, not run, so the closing round counts as no line.
    let finishing = reply
        .tool_calls
        .iter()
        .any(|call| call.name == Tool::Finish.name());
    let answer = assistant_content(&reply);
    if !answer.is_empty() {
        *last_answer = answer.clone();
    }
    Ok(Turn {
        content: answer,
        calls: reply.tool_calls,
        finish: finishing,
    })
}

/// `thinking` is what `narrate_call::drive` decided for this attempt (§F4.2); `attempt` rides into the log.
#[allow(clippy::too_many_arguments)]
pub fn ask_round(
    tree: &Tree,
    request: &Request,
    clips: &[Seg],
    transcript: &[crate::textfmt::SessionLine],
    narrator: &str,
    attempt: u32,
    thinking: bool,
    cancelled: &dyn Fn() -> bool,
) -> Result<Round, String> {
    let conf = match settings::from_environment().as_ref().map(settings::read) {
        Some(Ok(conf)) => conf,
        Some(Err(reason)) => {
            // Unreadable settings are reported like a down server, rather than dialling a guessed address.
            return Err(format!("settings could not be read: {reason}"));
        }
        None => Conf::default(),
    };
    let model = conf.model.clone();
    let endpoint = services::llm_endpoint(&conf);
    // §2: the web offer is said once with its reason; with no browser the two web tools are dropped.
    let offered = crate::llm_web_offer::offer(STEP, &conf.firefox, &offered_tools());
    let (offered, line) = offered;
    if let Some(line) = line {
        crate::ui::window::log_line(&line);
    }

    let messages = vec![
        Message {
            role: "system".into(),
            parts: vec![Part::Text(request.system.clone())],
        },
        Message {
            role: "user".into(),
            parts: vec![Part::Text(request.user.clone())],
        },
    ];

    let mut requests = 0u32;
    let mut last_answer = String::new();
    let mut ask = |conversation: &[Message], tools: &[Tool]| -> Result<Turn, String> {
        requests += 1;
        let mode = if thinking {
            Mode::Thinking
        } else {
            Mode::Execute
        };
        // S5: a server that already refused the `tools` field is asked without it.
        let offered = crate::llm_tools_offer::tools_for(&endpoint.url, tools);
        // §4: every chat call is streamed; `reply_from` reads by content type, so a plain-JSON fake still answers.
        let mut body =
            llm_request::body(STEP, &model, conversation, mode, offered.as_deref(), true)?;
        with_clip_on_get_lines(&mut body);
        let body = body.to_string();
        let base = base_row(&model, attempt);
        let reply = crate::llm_retry_leg::dial(
            STEP,
            tree,
            &base,
            &endpoint,
            &body,
            cancelled,
            &crate::ui::window::log_line,
            &crate::llm_retry_leg::nap,
        );
        let sent = match reply.answer {
            Ok(sent) => sent,
            Err(why) => {
                // S5: a non-stop error on the first round reads as refusing `tools`: resend without them.
                if offered.is_some()
                    && requests == 1
                    && crate::llm_tools_offer::honour_refusal(&endpoint.url, &why, 1)
                {
                    crate::ui::window::log_line(&tool_loop::refused_log(STEP, &why));
                    requests += 1;
                    let bare = llm_request::body(STEP, &model, conversation, mode, None, true)?
                        .to_string();
                    let bare_reply = crate::llm_retry_leg::dial(
                        STEP,
                        tree,
                        &base,
                        &endpoint,
                        &bare,
                        cancelled,
                        &crate::ui::window::log_line,
                        &crate::llm_retry_leg::nap,
                    );
                    return bare_reply
                        .answer
                        .map(|sent| turn_of(&sent, &mut last_answer))
                        .map_err(|again| format!("{STEP} call to {model}: {again}"))?;
                }
                return Err(format!("{STEP} call to {model}: {why}"));
            }
        };
        if !sent.ok() {
            // The body beside the status decides whether this refuses the `tools` field (§3's wording).
            let why = format!(
                "{STEP} call to {model} at {} answered {status}: {}",
                endpoint.url,
                sent.body.trim(),
                status = sent.status
            );
            if offered.is_some()
                && requests == 1
                && crate::llm_tools_offer::honour_refusal(&endpoint.url, &why, 1)
            {
                crate::ui::window::log_line(&tool_loop::refused_log(STEP, &why));
                requests += 1;
                let bare =
                    llm_request::body(STEP, &model, conversation, mode, None, true)?.to_string();
                let bare_reply = crate::llm_retry_leg::dial(
                    STEP,
                    tree,
                    &base,
                    &endpoint,
                    &bare,
                    cancelled,
                    &crate::ui::window::log_line,
                    &crate::llm_retry_leg::nap,
                );
                return bare_reply
                    .answer
                    .map(|sent| turn_of(&sent, &mut last_answer))
                    .map_err(|again| format!("{STEP} call to {model}: {again}"))?;
            }
            return Err(why);
        }
        turn_of(&sent, &mut last_answer)
    };

    // Tools that already answer these (§3.8); written lines are kept to build the entries document at the end.
    let mut collected: Vec<Picked> = Vec::new();
    let mut used_tools = false;
    let mut run_tool = |asked: &crate::exchanges::ToolCall| -> String {
        used_tools = true;
        match asked.name.as_str() {
            "get_context" | "get_events" | "get_frames" => {
                if let Some(answer) = crate::tool_reads::dispatch(
                    &crate::tool_reads::Context {
                        // The User Context lives in the window's session (§10 §2), which this leg does not carry.
                        user_context: "",
                        job: crate::roles::Job::Narrate,
                        policy: &[],
                        lines: &[],
                        events: &[],
                        frames: &[],
                    },
                    asked,
                ) {
                    return answer;
                }
            }
            _ => {}
        }
        if let Some(answer) = crate::web_browser::dispatch(STEP, &conf.firefox, asked) {
            return answer;
        }
        run_narrate_tool(asked, clips, transcript, narrator, &mut collected)
    };

    // §2 S2/S4: each round's line reaches the log as it goes, so a reader sees why a step answered nothing.
    let run = tool_loop::run_saying(
        STEP,
        messages,
        &offered,
        &mut ask,
        &mut run_tool,
        &mut |line| crate::ui::window::log_line(line),
    );
    // §09 §2 S8: an ask with no answer ends with the server's sentence, not an empty answer for `drive` to retry.
    if let tool_loop::Outcome::Failed(why) = run.outcome {
        return Err(why);
    }

    if !used_tools {
        return Ok(Round {
            answer: last_answer,
            picks: Vec::new(),
            used_tools: false,
            requests,
        });
    }
    if collected.is_empty() {
        // Tools were called but none wrote a line or said silent: that is no answer, not an empty document.
        return Err(format!(
            "{STEP}: the reply used tools but wrote no line and left no clip silent"
        ));
    }
    Ok(Round {
        answer: entries_of(&collected, clips)?,
        picks: collected.clone(),
        used_tools: true,
        requests,
    })
}

/// §3.8: the narration's `get_lines(clip, from, to)` reads around a clip. The offer must say so: a llama.cpp
/// grammar allows only the schema's arguments, and a call without `clip` is refused.
pub fn with_clip_on_get_lines(body: &mut serde_json::Value) {
    let Some(tools) = body.get_mut("tools").and_then(|tools| tools.as_array_mut()) else {
        return;
    };
    for tool in tools {
        if tool["function"]["name"] == Tool::GetLines.name() {
            tool["function"]["parameters"] = serde_json::json!({
                "type": "object",
                "properties": {
                    "clip": {"type": "integer"},
                    "from": {"type": "number"},
                    "to": {"type": "number"},
                },
                "required": ["clip", "from", "to"],
            });
        }
    }
}

pub fn offered_tools() -> Vec<Tool> {
    vec![
        Tool::WriteLine,
        Tool::LeaveSilent,
        Tool::ListEmotions,
        Tool::GetLines,
        Tool::DescribeInsert,
        Tool::Finish,
        Tool::WebSearch,
        Tool::WebRead,
    ]
}

#[derive(Debug, Clone, PartialEq)]
pub struct Picked {
    pub clip: u32,
    pub at: f64,
    pub text: String,
    pub emotion: String,
}

/// A missing field takes the tool's own default rather than failing the round; each default is a rule the pass states.
fn run_narrate_tool(
    asked: &crate::exchanges::ToolCall,
    clips: &[Seg],
    transcript: &[crate::textfmt::SessionLine],
    narrator: &str,
    collected: &mut Vec<Picked>,
) -> String {
    let args: serde_json::Value = serde_json::from_str(&asked.args).unwrap_or_else(|_| json!({}));
    let number = |key: &str, fallback: f64| -> f64 {
        args.get(key)
            .and_then(|v| {
                v.as_f64()
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
            })
            .unwrap_or(fallback)
    };
    let text = |key: &str| -> String {
        args.get(key)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string()
    };

    match asked.name.as_str() {
        "write_line" => {
            let clip = number("clip", 0.0) as u32;
            let at = number("at", 0.0);
            let line = text("text");
            let emotion = text("emotion");
            let pos = text("pos");
            // §12 #23: `write_line` tells the writer now whether this line will be squeezed.
            let answer = narrate_pass::write_line(clips, clip, at, &line, &emotion, &pos);
            // A rejected line is not a line: only an accepted answer is collected.
            if answer_is_ok(&answer) {
                collected.push(Picked {
                    clip,
                    at: placed_at(&answer, at),
                    text: line,
                    emotion,
                });
            }
            answer
        }
        "leave_silent" => {
            let clip = number("clip", 0.0) as u32;
            let answer = narrate_pass::leave_silent(clip);
            if answer_is_ok(&answer) {
                collected.push(Picked {
                    clip,
                    at: 0.0,
                    text: String::new(),
                    emotion: String::new(),
                });
            }
            answer
        }
        "list_emotions" => narrate_pass::list_emotions(),
        "get_lines" => {
            // `from`/`to` are relative to the clip: with no clip named there is no anchor, so no guess of 0.
            let Some(index) = (number("clip", 0.0) as usize).checked_sub(1) else {
                return crate::tools::error(
                    "get_lines needs the clip whose surroundings you want -- say \"clip\"",
                );
            };
            let Some(seg) = clips.get(index) else {
                return crate::tools::error(
                    "get_lines needs the clip whose surroundings you want -- say \"clip\"",
                );
            };
            let from = seg.s + number("from", -10.0);
            let to = seg.s + number("to", 10.0);
            narrate_pass::get_lines(transcript, seg.s, from, to, narrator)
        }
        "describe_insert" => {
            let clip = number("clip", 0.0) as u32;
            narrate_pass::describe_insert(clips, clip)
        }
        "finish" => {
            // No render to measure fit against here: nothing is claimed unfitted, `finish` answers on completeness.
            let answered: Vec<u32> = collected.iter().map(|p| p.clip).collect();
            narrate_pass::finish(&answered, &[])
        }
        other => crate::tools::error(&format!("{other} is not a tool of this call")),
    }
}

/// The clamped offset the tool answered with, not the one asked, so the record holds what the tool said would play.
fn placed_at(answer: &str, asked_at: f64) -> f64 {
    serde_json::from_str::<serde_json::Value>(answer)
        .ok()
        .and_then(|body| body.get("at").and_then(|v| v.as_f64()))
        .unwrap_or(asked_at)
}

fn entries_of(picked: &[Picked], clips: &[Seg]) -> Result<String, String> {
    let mut ordered: Vec<&Picked> = picked.iter().collect();
    ordered.sort_by(|a, b| a.clip.cmp(&b.clip).then(a.at.total_cmp(&b.at)));
    let entries: Vec<serde_json::Value> = ordered
        .iter()
        .map(|p| {
            let index = (p.clip as usize)
                .checked_sub(1)
                .ok_or_else(|| format!("clip {} is not one of this edit's clips", p.clip))?;
            let seg = clips
                .get(index)
                .ok_or_else(|| format!("clip {} is not one of this edit's clips", p.clip))?;
            Ok(json!({
                "start": seg.s,
                "end": seg.e,
                "at": p.at,
                "text": p.text,
                "emotion": p.emotion,
            }))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(json!({ "entries": entries }).to_string())
}

/// `attempt` says which of the three this was; the timings are filled by `server_leg`.
fn base_row(model: &str, attempt: u32) -> TimedRow {
    TimedRow {
        started: String::new(),
        run: String::new(),
        step: STEP.to_string(),
        job: STEP.to_string(),
        service: Service::Llm,
        model: model.to_string(),
        kind: "chat".to_string(),
        attempt,
        ..Default::default()
    }
}
