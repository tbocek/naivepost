//! The model round the speed and decoration passes share: one offered tool, a cached answer, and one repair.

use crate::exchanges::{Message, Part};
use crate::layout::Tree;
use crate::llm_cache;
use crate::llm_request;
use crate::requests::{Request, Service};
use crate::roles::Job;
use crate::services;
use crate::settings::{self, Conf, Paths};
use crate::tools::clips::Clips;
use crate::tools::Tool;
use std::path::PathBuf;

pub struct Pass<'a, C> {
    pub step: &'a str,
    pub tool: Tool,
    pub tools: Vec<Tool>,
    pub model: &'a str,
    pub system: &'a str,
    pub user: &'a str,
    pub attempt: u32,
    pub batch: Clips,
    pub parse: &'a dyn Fn(&str) -> Vec<C>,
    pub call_of_args: &'a dyn Fn(&serde_json::Value) -> Option<C>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Asked<C> {
    pub calls: Vec<C>,
    pub failed: bool,
    pub reason: String,
}

impl<C> Asked<C> {
    pub fn answered(calls: Vec<C>) -> Self {
        Self {
            calls,
            failed: false,
            reason: String::new(),
        }
    }

    pub fn failed(reason: String) -> Self {
        Self {
            calls: Vec::new(),
            failed: true,
            reason,
        }
    }
}

pub fn run<C: PartialEq>(
    tree: &Tree,
    conf: &Conf,
    cancel: &dyn Fn() -> bool,
    pass: &Pass<C>,
) -> Asked<C> {
    let (model, system, user) = (pass.model, pass.system, pass.user);
    let parts = cache_parts(system, user, model, pass.attempt);
    if let Some(cached) = llm_cache::read(tree, pass.step, &parts) {
        // §09 §10: a cached answer writes its own `cache` row, the record that this ask cost nothing.
        crate::request_timing::record_cached(tree, base_row(pass.step, model));
        return Asked::answered((pass.parse)(&cached));
    }
    let base = base_row(pass.step, model);
    let endpoint = services::llm_endpoint(conf);
    let offered = pass.tools.clone();
    let build = |offer: Option<&[Tool]>| {
        conversation_body(pass.step, model, &two_messages(system, user), offer)
    };
    let chat = |body: &str| {
        crate::llm_retry_leg::chat(
            pass.step,
            tree,
            &base,
            &endpoint,
            body,
            cancel,
            &crate::ui::window::log_line,
        )
    };
    let calls_of = |reply: &llm_request::Reply| -> Vec<C> {
        reply
            .tool_calls
            .iter()
            .filter(|call| call.name == pass.tool.name())
            .filter_map(|call| {
                let args = serde_json::from_str::<serde_json::Value>(&call.args).ok()?;
                (pass.call_of_args)(&args)
            })
            .collect()
    };
    // §6: the answering round's envelope is kept, so an unchanged batch costs no socket next time.
    let keep = |reply: &llm_request::Reply| {
        if crate::clip_rules_tools_leg::asks_for_anything(reply) {
            llm_cache::store(
                tree,
                pass.step,
                &parts,
                &crate::clip_rules_tools_leg::answering_envelope(reply).to_string(),
            );
        }
    };
    // One live ask is one request; a refusal of the `tools` field resends without it, once (§2 S5).
    let sent = match crate::llm_tool_refusal_leg::dial_honouring_refusal(
        pass.step,
        &endpoint.url,
        Some(&offered),
        &build,
        &chat,
        &crate::ui::window::log_line,
    ) {
        Ok(sent) => sent,
        // A wire failure spends none of §F3.11's two rounds, which count rejected answers.
        Err(reason) => return Asked::failed(asked_of(pass.step, model, &reason)),
    };
    let reply = match llm_request::reply_from(&sent.content_type, &sent.body) {
        Ok(reply) => reply,
        Err(_) => {
            // Neither JSON nor a stream: "the model proposed nothing" (§F3.11 does not fail a cut over it).
            return Asked::answered(Vec::new());
        }
    };
    if reply.tool_calls.is_empty() {
        if crate::llm_tools_offer::tools_for(&endpoint.url, &offered).is_none() {
            let text = reply.answer().to_string();
            if !text.trim().is_empty() {
                llm_cache::store(tree, pass.step, &parts, &text);
            }
            return Asked::answered((pass.parse)(&text));
        }
        // §3: with tools on the wire, a JSON document instead of a call is no answer; ask once more, corrected.
        let dial = |body: &str| chat(body).map(|sent| (sent.content_type, sent.body));
        let second = match crate::clip_rules_tools_leg::ask_again_for_calls(
            pass.step,
            pass.tool.name(),
            two_messages(system, user),
            &reply,
            &crate::ui::window::log_line,
            &|conversation| conversation_body(pass.step, model, conversation, Some(&offered)),
            &dial,
        ) {
            Ok(second) => second,
            Err(reason) => return Asked::failed(reason),
        };
        keep(&second);
        return Asked::answered(calls_of(&second));
    }
    // §2's loop: each call runs against the batch, so a refusal comes back as the tool's own sentence.
    let mut batch = pass.batch.clone();
    let mut placed: Vec<C> = Vec::new();
    for call in calls_of(&reply) {
        if !placed.contains(&call) {
            placed.push(call);
        }
    }
    let finished = reply
        .tool_calls
        .iter()
        .any(|call| call.name == Tool::Finish.name());
    if placed.is_empty() && !finished {
        // Only reads: answer them and ask on until the model places its work or calls `finish`.
        let first = crate::tool_loop::Turn {
            content: reply.content.clone(),
            calls: reply.tool_calls.clone(),
            finish: false,
        };
        let mut collected: Vec<C> = Vec::new();
        // The write calls as they came, so the cache keeps an answer a replay reads the same way.
        let mut answered: Vec<crate::exchanges::ToolCall> = Vec::new();
        let looped = crate::clip_rules_tools_leg::run_over_batch_from(
            pass.step,
            &first,
            two_messages(system, user),
            &offered,
            &mut batch,
            &mut |conversation, tools| {
                let body = conversation_body(pass.step, model, conversation, Some(tools))?;
                let sent = chat(&body).map_err(|why| asked_of(pass.step, model, &why))?;
                let round = llm_request::reply_from(&sent.content_type, &sent.body)
                    .map_err(|reason| format!("{}: {reason}", pass.step))?;
                for (call, raw) in round
                    .tool_calls
                    .iter()
                    .filter(|call| call.name == pass.tool.name())
                    .filter_map(|raw| {
                        let args = serde_json::from_str::<serde_json::Value>(&raw.args).ok()?;
                        Some(((pass.call_of_args)(&args)?, raw))
                    })
                {
                    if !collected.contains(&call) {
                        collected.push(call);
                        answered.push(raw.clone());
                    }
                }
                Ok(crate::tool_loop::Turn {
                    content: round.content.clone(),
                    calls: round.tool_calls.clone(),
                    finish: round
                        .tool_calls
                        .iter()
                        .any(|call| call.name == Tool::Finish.name()),
                })
            },
        );
        // §09 §2 S8: a round with no answer is the server's failure; the batch places and caches nothing.
        if let crate::tool_loop::Outcome::Failed(why) = &looped.run.outcome {
            return Asked::failed(why.clone());
        }
        if looped.run.outcome == crate::tool_loop::Outcome::Exhausted {
            // Out of rounds: what was placed stands, said once; nothing placed is the loop's own §2 S4 line.
            crate::ui::window::log_line(&if collected.is_empty() {
                crate::tool_loop::exhausted(pass.step)
            } else {
                crate::clip_rules_tools_leg::out_of_rounds_log(pass.step, collected.len())
            });
        }
        keep(&llm_request::Reply {
            tool_calls: answered,
            ..Default::default()
        });
        return Asked::answered(collected);
    }
    for line in crate::clip_rules_tools_leg::refused_calls(pass.step, &reply.tool_calls, &mut batch)
    {
        crate::ui::window::log_line(&line);
    }
    keep(&reply);
    // A call this pass can answer ends the ask: no second request goes out (§F3.11 counts them).
    Asked::answered(placed)
}

pub fn asked_of(step: &str, model: &str, why: &str) -> String {
    format!("{step} call to {model}: {why}")
}

/// The house rules cut to the job's section, its wording, and the precedence rule only with a User Context.
pub fn system(step: &str, context: &str) -> String {
    let paths = settings::from_environment();
    crate::prompt_assembly::system_message(
        &wording(paths.as_ref(), "system"),
        step,
        &wording(paths.as_ref(), step),
        context,
        false,
        false,
    )
}

/// Through the settings read path so an edit wins (§04-prepare#6); no settings folder means the shipped wording.
pub(crate) fn wording(paths: Option<&Paths>, key: &str) -> String {
    let fallback = crate::prompts::shipped_text(key).unwrap_or_default();
    match paths {
        Some(paths) => settings::prompt_text(paths, key, &fallback).unwrap_or(fallback),
        None => fallback,
    }
}

/// Re-read per request (§02-services#1); an unreadable file is reported like a down server.
pub fn settings_now() -> Result<Conf, String> {
    match settings::from_environment().as_ref().map(settings::read) {
        Some(Ok(conf)) => Ok(conf),
        Some(Err(reason)) => Err(format!("settings could not be read: {reason}")),
        None => Ok(Conf::default()),
    }
}

/// [`settings_now`], refusing a missing LLM address by name rather than blaming the model.
pub fn settings_with_address() -> Result<Conf, String> {
    let conf = settings_now()?;
    if services::server_url(&conf.server).is_none() {
        return Err("no LLM address is set \u{2014} nothing was asked".to_string());
    }
    Ok(conf)
}

/// §3.7's offer: the pass's write, `finish` and `get_frames`, nothing it cannot place (§2 S4).
pub fn offered_with(write: Tool) -> Vec<Tool> {
    crate::tools::offered(Job::ClipRules)
        .into_iter()
        .filter(|tool| *tool == write || matches!(tool, Tool::Finish | Tool::GetFrames))
        .collect()
}

/// One round's chat body; `None` is no `tools` key. Thinking mode comes from §4's table.
pub fn conversation_body(
    step: &str,
    model: &str,
    conversation: &[Message],
    tools: Option<&[Tool]>,
) -> Result<String, String> {
    Ok(llm_request::body(
        step,
        model,
        conversation,
        crate::prompts::mode_of(step),
        tools,
        true,
    )?
    .to_string())
}

pub fn footage_line(seconds: f64, clips: usize) -> String {
    format!(
        "{} {seconds:.0} seconds over {clips} clip(s).",
        crate::cut_speed_pass::FOOTAGE_HEADER
    )
}

/// Tool calls and a `{document: [...]}` answer mean the same; unreadable entries are skipped, and an unreadable
/// reply is no calls.
pub fn parse<C>(
    reply: &str,
    tool: Tool,
    document: &str,
    call_of: &dyn Fn(&serde_json::Value) -> Option<C>,
) -> Vec<C> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(reply.trim()) else {
        return Vec::new();
    };
    // The wire carries a whole envelope; the cache a bare document, or one under `content` (§6).
    let answer = match value.get("choices") {
        Some(_) => llm_request::parse_reply(&value),
        None => llm_request::Reply {
            content: value
                .get("content")
                .and_then(|content| content.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| reply.trim().to_string()),
            ..Default::default()
        },
    };
    let calls: Vec<C> = answer
        .tool_calls
        .iter()
        .filter(|call| call.name == tool.name())
        .filter_map(|call| {
            // A slot written by `answering_envelope` carries each call's arguments as a STRING.
            let args = serde_json::from_str::<serde_json::Value>(&call.args).ok()?;
            call_of(&args)
        })
        .collect();
    if !calls.is_empty() {
        return calls;
    }
    let Ok(content) = serde_json::from_str::<serde_json::Value>(answer.content.trim()) else {
        return Vec::new();
    };
    content
        .get(document)
        .and_then(|entries| entries.as_array())
        .map(|entries| entries.iter().filter_map(call_of).collect())
        .unwrap_or_default()
}

pub fn number(value: &serde_json::Value, key: &str) -> Option<f64> {
    value
        .get(key)
        .and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_str().and_then(|t| t.trim().parse::<f64>().ok()))
        })
        .filter(|n| n.is_finite())
}

pub fn clip_number(value: &serde_json::Value) -> Option<u32> {
    number(value, "clip")
        .filter(|n| *n >= 1.0)
        .map(|n| n as u32)
}

pub fn cache_file(
    tree: &Tree,
    step: &str,
    system: &str,
    user: &str,
    model: &str,
    attempt: u32,
) -> PathBuf {
    let key = llm_cache::key(&cache_parts(system, user, model, attempt)).unwrap_or_default();
    tree.cache_llm(step, &key)
}

/// The User Context ahead of a pass's brief, which the system message's precedence rule points at.
pub fn with_context(context: &str, user: &str) -> String {
    if context.trim().is_empty() {
        return user.to_string();
    }
    format!("{}\n\n{user}", context.trim())
}

pub fn two_messages(system: &str, user: &str) -> Vec<Message> {
    vec![
        Message {
            role: "system".to_string(),
            parts: vec![Part::Text(system.to_string())],
        },
        Message {
            role: "user".to_string(),
            parts: vec![Part::Text(user.to_string())],
        },
    ]
}

/// A retry has its own slot, or it would be served the reply just rejected (§6).
pub fn cache_parts(system: &str, user: &str, model: &str, attempt: u32) -> Vec<serde_json::Value> {
    let state = if attempt <= 1 {
        system.to_string()
    } else {
        format!("{system}\u{21bb}{attempt}")
    };
    llm_cache::parts(&llm_cache::Request {
        system,
        user,
        state: &state,
        speech: "",
        context: "",
        images: Vec::new(),
        run_index: None,
        model,
        thinking: false,
    })
}

pub fn base_row(step: &str, model: &str) -> Request {
    Request {
        started: String::new(),
        run: String::new(),
        step: "cut".to_string(),
        job: step.to_string(),
        service: Service::Llm,
        model: model.to_string(),
        kind: "chat".to_string(),
        ..Default::default()
    }
}
