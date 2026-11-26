//! F3.9 S1–S6's live half: the captions ask itself.

use crate::cut_captions::{self, Call};
use crate::exchanges::{self, Message, Part};
use crate::layout::Tree;
use crate::llm_cache;
use crate::llm_request;
use crate::roles::Job;
use crate::services;
use crate::settings::Conf;
use crate::tools::Tool;

/// The cache and timed-row step, apart from `"effects"` so a caption answer is not read as a decoration one.
pub const STEP: &str = "captions";

#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    /// Every caption asked for, unplaced: [`cut_captions::place`] alone applies membership, floor and wordless check.
    pub calls: Vec<Call>,
    /// The ask failed or was unreadable, unlike `{clips:[]}`, which is a whole answer.
    pub failed: bool,
    pub reason: String,
}

#[allow(clippy::too_many_arguments)]
pub fn ask(
    tree: &Tree,
    user_context: &str,
    clips: &[(u32, f64)],
    words: &[(u32, f64, String)],
    attempt: u32,
    cancelled: &dyn Fn() -> bool,
) -> Asked {
    let conf = match crate::clip_pass_ask::settings_now() {
        Ok(conf) => conf,
        Err(reason) => return failed(reason),
    };
    ask_at(tree, &conf, user_context, clips, words, attempt, cancelled)
}

#[allow(clippy::too_many_arguments)]
pub fn ask_at(
    tree: &Tree,
    conf: &Conf,
    user_context: &str,
    clips: &[(u32, f64)],
    words: &[(u32, f64, String)],
    attempt: u32,
    cancelled: &dyn Fn() -> bool,
) -> Asked {
    let model = conf.model.clone();
    let system = captions_system(user_context);
    let shown: Vec<(u32, f64, &str)> = words
        .iter()
        .map(|(clip, offset, text)| (*clip, *offset, text.as_str()))
        .collect();
    let user = cut_captions::message(user_context, clips, &shown);
    let parts = cache_parts(&system, &user, &model, attempt);
    if let Some(cached) = llm_cache::read(tree, STEP, &parts) {
        // §09 §10: a cached reply writes its own `cache` row, so the file shows what a re-run saved.
        crate::request_timing::record_cached(tree, crate::clip_pass_ask::base_row(STEP, &model));
        return match read_back(&cached) {
            Ok(calls) => Asked {
                calls,
                failed: false,
                reason: String::new(),
            },
            Err(reason) => failed(reason),
        };
    }
    let base = crate::clip_pass_ask::base_row(STEP, &model);
    let endpoint = services::llm_endpoint(conf);
    // Only this pass's tools (`add_caption`, `finish`); the same list goes into the body and the loop.
    let offered: Vec<Tool> = crate::tools::offered(Job::ClipRules)
        .into_iter()
        .filter(|tool| matches!(tool, Tool::AddCaption | Tool::Finish))
        .collect();
    // `None` is no `tools` key, what §2 S5 resends to a server that refused the field.
    let build = |offer: Option<&[Tool]>| {
        let messages = vec![
            Message {
                role: "system".to_string(),
                parts: vec![Part::Text(system.clone())],
            },
            Message {
                role: "user".to_string(),
                parts: vec![Part::Text(user.clone())],
            },
        ];
        Ok(llm_request::body(
            STEP,
            &model,
            &messages,
            crate::prompts::mode_of(STEP),
            offer,
            true,
        )?
        .to_string())
    };
    // One live ask is one request; a refusal of the `tools` field resends without it, once (§2 S5).
    let sent = match crate::llm_tool_refusal_leg::dial_honouring_refusal(
        STEP,
        &endpoint.url,
        Some(&offered),
        &build,
        &|body: &str| {
            crate::llm_retry_leg::chat(
                STEP,
                tree,
                &base,
                &endpoint,
                body,
                cancelled,
                &crate::ui::window::log_line,
            )
        },
        &crate::ui::window::log_line,
    ) {
        Ok(sent) => sent,
        // A wire failure spends none of `cut_captions::retries`, which count refused answers.
        Err(reason) => return failed(crate::clip_pass_ask::asked_of(STEP, &model, &reason)),
    };
    let reply = match llm_request::reply_from(&sent.content_type, &sent.body) {
        Ok(reply) => reply,
        Err(reason) => return failed(format!("{STEP}: {reason}")),
    };
    if reply.tool_calls.is_empty() {
        if crate::llm_tools_offer::tools_for(&endpoint.url, &offered).is_none() {
            return match parse_captions(reply.answer()) {
                Ok(calls) => Asked {
                    calls,
                    failed: false,
                    reason: String::new(),
                },
                Err(problem) => failed(problem),
            };
        }
        let dial = |body: &str| {
            crate::llm_retry_leg::chat(
                STEP,
                tree,
                &base,
                &endpoint,
                body,
                cancelled,
                &crate::ui::window::log_line,
            )
            .map(|sent| (sent.content_type, sent.body))
        };
        let second = match crate::clip_rules_tools_leg::ask_again_for_calls(
            STEP,
            Tool::AddCaption.name(),
            crate::clip_pass_ask::two_messages(&system, &user),
            &reply,
            &crate::ui::window::log_line,
            &|conversation| {
                crate::clip_pass_ask::conversation_body(STEP, &model, conversation, Some(&offered))
            },
            &dial,
        ) {
            Ok(second) => second,
            Err(reason) => return failed(reason),
        };
        let calls: Vec<Call> = second
            .tool_calls
            .iter()
            .filter_map(|call| {
                let args = serde_json::from_str::<serde_json::Value>(&call.args).ok()?;
                call_of_args(&args)
            })
            .collect();
        // The retry's `add_caption` calls are the answer; they are cached re-spelled as the envelope `read_back` reads.
        if asks_for_anything(&second) {
            llm_cache::store(
                tree,
                STEP,
                &parts,
                &crate::clip_rules_tools_leg::answering_envelope(&second).to_string(),
            );
        }
        return Asked {
            calls,
            failed: false,
            reason: String::new(),
        };
    }
    let mut batch = crate::clip_rules_tools_leg::batch_of(clips);
    // Frames are only this far apart; a default 1 s spread would name pictures never extracted.
    let messages = vec![
        Message {
            role: "system".to_string(),
            parts: vec![Part::Text(system.clone())],
        },
        Message {
            role: "user".to_string(),
            parts: vec![Part::Text(user.clone())],
        },
    ];
    let mut calls_out: Vec<Call> = reply
        .tool_calls
        .iter()
        .filter_map(|call| {
            let args = serde_json::from_str::<serde_json::Value>(&call.args).ok()?;
            call_of_args(&args)
        })
        .collect();
    // The reply above is the loop's first round, so a call answer stays one request.
    let first = crate::tool_loop::Turn {
        content: reply.content.clone(),
        calls: reply.tool_calls.clone(),
        finish: reply
            .tool_calls
            .iter()
            .any(|call| call.name == Tool::Finish.name()),
    };
    let looped = crate::clip_rules_tools_leg::run_over_batch_from(
        STEP,
        &first,
        messages,
        &offered,
        &mut batch,
        &mut |conversation, tools| {
            let body =
                crate::clip_pass_ask::conversation_body(STEP, &model, conversation, Some(tools))?;
            let sent = crate::llm_retry_leg::chat(
                STEP,
                tree,
                &base,
                &endpoint,
                &body,
                cancelled,
                &crate::ui::window::log_line,
            )
            .map_err(|why| crate::clip_pass_ask::asked_of(STEP, &model, &why))?;
            let round = llm_request::reply_from(&sent.content_type, &sent.body)
                .map_err(|reason| format!("{STEP}: {reason}"))?;
            calls_out.extend(round.tool_calls.iter().filter_map(|call| {
                let args = serde_json::from_str::<serde_json::Value>(&call.args).ok()?;
                call_of_args(&args)
            }));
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
    // §7: one section per request, filed by the loop, since `call_of` cannot see the tools' answers.
    if !looped.rounds.is_empty() {
        for round in looped.rounds.iter().skip(1) {
            if round.turn.calls.is_empty() {
                // A round that asked nothing was filed when it went out.
                continue;
            }
            let filed = page_round(STEP, &model, round);
            crate::exchange_leg::record(tree, STEP, &filed, &crate::ui::window::log_line);
        }
    }
    // §09 §2 S8: a round with no answer is the server's failure; the batch places and caches nothing.
    if let crate::tool_loop::Outcome::Failed(why) = &looped.run.outcome {
        return failed(why.clone());
    }
    if looped.run.outcome == crate::tool_loop::Outcome::Exhausted {
        // Out of rounds: placed captions stand; with none it is §2 S4's no answer, said once by the caller.
        if !calls_out.is_empty() {
            crate::ui::window::log_line(&crate::clip_rules_tools_leg::out_of_rounds_log(
                STEP,
                calls_out.len(),
            ));
            return Asked {
                calls: calls_out,
                failed: false,
                reason: String::new(),
            };
        }
        return failed(format!(
            "still calling tools after {} rounds -- no answer from it",
            crate::roles::TOOL_ROUNDS
        ));
    }
    // The answer is the call list; prose beside it is talk, and an empty list means nothing was asked for.
    if asks_for_anything(&reply) {
        llm_cache::store(
            tree,
            STEP,
            &parts,
            &crate::clip_rules_tools_leg::answering_envelope(&reply).to_string(),
        );
    }
    Asked {
        calls: calls_out,
        failed: false,
        reason: String::new(),
    }
}

fn page_round(
    step: &str,
    model: &str,
    round: &crate::clip_rules_tools_leg::Round,
) -> exchanges::Call {
    crate::exchange_leg::round_of(step, model, &round.messages, &round.turn)
}

/// Word lines as clip offsets: a word in kept run `k` (from 1, as the message numbers clips) is `(k, offset, word)`.
pub fn offsets_in_clips(
    runs: &[(f64, f64)],
    words: &[String],
    times: &[(f64, f64)],
) -> Vec<(u32, f64, String)> {
    let mut out: Vec<(u32, f64, String)> = Vec::new();
    for (index, (word, (start, _))) in words.iter().zip(times.iter()).enumerate() {
        if let Some((clip, run_start)) = clip_holding(runs, *start) {
            let _ = index;
            out.push((clip, start - run_start, word.clone()));
        }
    }
    out
}

/// The kept run covering second `t` and its start; runs are sorted and disjoint, so the first match is it.
fn clip_holding(runs: &[(f64, f64)], t: f64) -> Option<(u32, f64)> {
    runs.iter()
        .enumerate()
        .find(|(_, (start, end))| t >= *start && t < *end)
        .map(|(index, (start, _))| (index as u32 + 1, *start))
}

fn captions_system(context: &str) -> String {
    crate::clip_pass_ask::system(STEP, context)
}

pub fn call_of_args(args: &serde_json::Value) -> Option<Call> {
    let text = args.get("text").and_then(|text| text.as_str())?.to_string();
    let number = |key: &str| {
        args.get(key).and_then(|value| {
            value
                .as_f64()
                .or_else(|| value.as_str().and_then(|t| t.trim().parse::<f64>().ok()))
        })
    };
    Some(Call {
        clip: number("clip")?.max(1.0) as u32,
        start: number("start")?,
        end: number("end")?,
        text,
    })
}

/// The exact request, so an unchanged batch costs nothing and an edited prompt misses (§09 §10).
fn cache_parts(system: &str, user: &str, model: &str, attempt: u32) -> Vec<serde_json::Value> {
    vec![
        serde_json::Value::String(system.to_string()),
        serde_json::Value::String(user.to_string()),
        serde_json::Value::String(model.to_string()),
        serde_json::Value::from(attempt),
    ]
}

fn failed(reason: String) -> Asked {
    Asked {
        calls: Vec::new(),
        failed: true,
        reason,
    }
}

/// A cached answer: a tool answer's envelope, or the bare document an older slot holds.
pub fn read_back(cached: &str) -> Result<Vec<Call>, String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(cached.trim()) else {
        return parse_captions(cached);
    };
    if value.get("choices").is_some() {
        let answer = llm_request::parse_reply(&value);
        let calls: Vec<Call> = answer
            .tool_calls
            .iter()
            .filter_map(|call| {
                let args = serde_json::from_str::<serde_json::Value>(&call.args).ok()?;
                call_of_args(&args)
            })
            .collect();
        if !calls.is_empty() {
            return Ok(calls);
        }
        return parse_captions(answer.answer());
    }
    parse_captions(cached)
}

fn asks_for_anything(reply: &llm_request::Reply) -> bool {
    reply
        .tool_calls
        .iter()
        .any(|call| call.name != Tool::Finish.name())
}

pub fn parse_captions(answer: &str) -> Result<Vec<Call>, String> {
    let value: serde_json::Value = serde_json::from_str(answer.trim())
        .map_err(|_| "the captions answer is not JSON".to_string())?;
    let clips = value
        .get("clips")
        .and_then(|clips| clips.as_array())
        .ok_or_else(|| "the captions answer has no \"clips\" list".to_string())?;
    // `{"clips":[]}` is a whole no-caption answer; any other shape is unreadable (§F3.9).
    let mut calls: Vec<Call> = Vec::new();
    for entry in clips {
        let clip = entry
            .get("i")
            .and_then(|number| number.as_u64())
            .map(|number| number as u32)
            .ok_or_else(|| {
                "a clip entry in the captions answer has no clip number \"i\"".to_string()
            })?;
        let fx = entry
            .get("fx")
            .and_then(|fx| fx.as_array())
            .ok_or_else(|| format!("clip {clip}'s answer has no \"fx\" list"))?;
        for caption in fx {
            let start = number(caption, "start")
                .ok_or_else(|| format!("clip {clip}: a caption has no \"start\""))?;
            let end = number(caption, "end")
                .ok_or_else(|| format!("clip {clip}: a caption has no \"end\""))?;
            let text = caption
                .get("text")
                .and_then(|text| text.as_str())
                .ok_or_else(|| format!("clip {clip}: a caption has no \"text\""))?;
            calls.push(Call {
                clip,
                start,
                end,
                text: text.to_string(),
            });
        }
    }
    Ok(calls)
}

/// A JSON number; a quoted one is accepted, as servers have been seen to quote them.
fn number(value: &serde_json::Value, key: &str) -> Option<f64> {
    let field = value.get(key)?;
    match field {
        serde_json::Value::Number(number) => number.as_f64(),
        serde_json::Value::String(text) => text.trim().parse::<f64>().ok(),
        _ => None,
    }
}
