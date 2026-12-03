//! F5.4 S3's live half: the translation ask through [`crate::server_leg`], thinking off (`Mode::Execute`),
//! offering only `translate_lines`; `Err` names the model when the wire fails.

use std::collections::BTreeMap;

use crate::clip_pass_ask::wording;
use crate::exchanges::{Message, Part};
use crate::layout::Tree;
use crate::llm_cache;
use crate::llm_request;
use crate::produce_subtitles as subs;
use crate::produce_translate::Ask;
use crate::requests::{Request, Service};
use crate::services;
use crate::settings::{self, Conf, Paths};
use crate::tools::Tool;

/// Keys `cache/llm/translate/<key>` on the exact request (§00-principles).
pub const STEP: &str = "translate";

/// `translate_lines` and its arguments, as the model reads them (§3.10).
pub const TRANSLATE_LINES_SAYS: &str = "Write every line's translation.";
pub const LINES_SAY: &str = "One entry for every line, in order.";
pub const NUMBER_SAYS: &str = "The line's number, as given.";
pub const TEXT_SAYS: &str = "That line translated, and only that line.";

/// No User Context: §3.10's request is numbered lines and nothing else.
pub fn system(paths: Option<&Paths>) -> String {
    crate::prompt_assembly::system_message(
        &wording(paths, "system"),
        "translate",
        &wording(paths, "translate"),
        "",
        false,
        false,
    )
}

/// Thinking off and only the two tools §3.10 lists; `llm_request::body` writes the switch and token cap.
pub fn body(model: &str, system: &str, user: &str) -> Result<String, String> {
    body_offering(model, system, user, Some(&translate_tools()))
}

/// In the catalogue's order.
pub fn translate_tools() -> Vec<Tool> {
    crate::tools::offered(crate::roles::Job::Subtitles)
}

/// [`body`] with the tools a server still takes: `None` once it refused the field (§2 S5).
fn body_offering(
    model: &str,
    system: &str,
    user: &str,
    tools: Option<&[Tool]>,
) -> Result<String, String> {
    let messages = vec![
        Message {
            role: "system".to_string(),
            parts: vec![Part::Text(system.to_string())],
        },
        Message {
            role: "user".to_string(),
            parts: vec![Part::Text(user.to_string())],
        },
    ];
    // §4: every chat call is streamed; the answer is read by content type, so a plain-JSON fake still works.
    let mut body = llm_request::body(
        STEP,
        model,
        &messages,
        crate::prompts::mode_of(STEP),
        tools,
        true,
    )?;
    // Asked for outright (the translation does not think): left to the model, 10 of 12 batches came as text.
    if tools.is_some() {
        body["tool_choice"] = serde_json::json!("required");
    }
    Ok(body.to_string())
}

/// The numbers ride in the key because the re-ask sends the same wording over a different set.
fn cache_parts(system: &str, user: &str, model: &str, numbers: &[usize]) -> Vec<serde_json::Value> {
    let asked = numbers
        .iter()
        .map(|number| number.to_string())
        .collect::<Vec<String>>()
        .join(",");
    let request = llm_cache::Request {
        system,
        user,
        state: &asked,
        speech: "",
        context: "",
        images: Vec::new(),
        run_index: None,
        model,
        thinking: false,
    };
    llm_cache::parts(&request)
}

fn base_row(model: &str) -> Request {
    Request {
        started: String::new(),
        run: String::new(),
        step: "produce".to_string(),
        job: STEP.to_string(),
        service: Service::Llm,
        model: model.to_string(),
        kind: "chat".to_string(),
        ..Default::default()
    }
}

/// The `translate_lines` call (§3.10), or `n<TAB>text` lines from a server that ignores the tools.
/// A number outside this batch, or an empty text, is refused and stays missing (§3.10), triggering the re-ask.
pub fn parse_answer(content_type: &str, reply: &str, numbers: &[usize]) -> BTreeMap<usize, String> {
    let model_reply = match llm_request::reply_from(content_type, reply) {
        Ok(reply) => reply,
        // Not a chat envelope: the whole body is the numbered answer.
        Err(_) => return parse_numbered(reply, numbers),
    };
    let mut got: BTreeMap<usize, String> = BTreeMap::new();
    let whole = Tool::TranslateLines.name();
    // The one call's entries; a `translate_line` call a line, as a reply cached before 2026-12-02 holds, reads alike.
    let entries = model_reply.tool_calls.iter().flat_map(|call| {
        let args: serde_json::Value = serde_json::from_str(&call.args).unwrap_or_default();
        if call.name == whole {
            llm_request::list_argument(&args, "lines")
        } else {
            vec![args]
        }
    });
    for args in entries {
        let number = args
            .get("n")
            .and_then(|n| n.as_u64())
            .or_else(|| {
                args.get("n")
                    .and_then(|n| n.as_str())
                    .and_then(|s| s.trim().parse().ok())
            })
            .map(|n| n as usize);
        let text = args
            .get("text")
            .and_then(|t| t.as_str())
            .unwrap_or_default();
        if let Some(number) = number {
            if numbers.contains(&number) && !text.trim().is_empty() {
                got.insert(number, text.to_string());
            }
        }
    }
    if got.is_empty() {
        return parse_numbered(model_reply.answer(), numbers);
    }
    got
}

/// A line whose number was not asked for, whose text is empty, or that has no number is dropped.
pub fn parse_numbered(answer: &str, numbers: &[usize]) -> BTreeMap<usize, String> {
    let mut got: BTreeMap<usize, String> = BTreeMap::new();
    for line in answer.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        let split = line.find('\t').or_else(|| line.find(' '));
        let (head, text) = match split {
            Some(at) => (&line[..at], line[at + 1..].trim()),
            None => continue,
        };
        let number: usize = match head.trim().trim_end_matches('.').parse() {
            Ok(number) => number,
            Err(_) => continue,
        };
        if numbers.contains(&number) && !text.is_empty() {
            got.insert(number, subs::keep_breaks(text).to_string());
        }
    }
    got
}

/// Settings read and cache honoured per batch; `Err` ships the language as the original with a warning (§F5.4 S3).
pub fn ask(tree: &Tree, cancelled: &std::rc::Rc<dyn Fn() -> bool>) -> Box<Ask> {
    let tree = tree.clone();
    let cancelled = std::rc::Rc::clone(cancelled);
    Box::new(move |message: &str, numbers: &[usize]| {
        let conf = match settings::from_environment().as_ref().map(settings::read) {
            Some(Ok(conf)) => conf,
            // Reported like a down server: the track keeps the original and says why.
            Some(Err(reason)) => return Err(format!("settings could not be read: {reason}")),
            None => Conf::default(),
        };
        ask_at(&tree, &conf, message, numbers, cancelled.as_ref())
    })
}

/// Answers `asks` side by side up to the server's slots into the cache the walk reads; one ask or slot does nothing.
pub fn warm(tree: &Tree, asks: &[(String, Vec<usize>)], log: &mut dyn FnMut(&str)) {
    if asks.len() < 2 {
        return;
    }
    let Some(at_once) = crate::rows_at_once::llm_slots().filter(|slots| *slots > 1) else {
        return;
    };
    let Some(conf) = settings::from_environment()
        .as_ref()
        .and_then(|paths| settings::read(paths).ok())
    else {
        return;
    };
    let endpoint = services::llm_endpoint(&conf);
    let _opened = crate::slot_gate::open_to(&endpoint.url, at_once);
    log(&format!(
        ">>> subtitles: {} batch(es), {at_once} at once -- the LLM server has the slots",
        asks.len()
    ));
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..(at_once as usize).min(asks.len()) {
            scope.spawn(|| loop {
                let at = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let Some((message, numbers)) = asks.get(at) else {
                    return;
                };
                let cancelled = crate::cancel_leg::cancel_check_now();
                if cancelled() {
                    return;
                }
                let _page = crate::exchange_leg::RowPage::open(&format!("b{}", at + 1));
                let _ = ask_at(tree, &conf, message, numbers, &cancelled);
            });
        }
    });
}

pub fn ask_at(
    tree: &Tree,
    conf: &Conf,
    message: &str,
    numbers: &[usize],
    cancelled: &dyn Fn() -> bool,
) -> Result<BTreeMap<usize, String>, String> {
    let model = conf.model.clone();
    let system = system(settings::from_environment().as_ref());
    let parts = cache_parts(&system, message, &model, numbers);
    if let Some(cached) = llm_cache::read(tree, STEP, &parts) {
        // §09 §10: a cached answer writes its own `cache` line, with no time on the wire.
        crate::request_timing::record_cached(tree, base_row(&model));
        return Ok(parse_answer("application/json", &cached, numbers));
    }
    // No model configured is §02-services' own refusal, named.
    body(&model, &system, message)?;
    let endpoint = services::llm_endpoint(conf);
    // §2 S5: a server that refused the `tools` field is asked without it, and the numbered answer is read.
    let reply = crate::llm_tool_refusal_leg::dial_honouring_refusal(
        STEP,
        &endpoint.url,
        Some(&translate_tools()),
        &|offer| body_offering(&model, &system, message, offer),
        &|body: &str| {
            crate::llm_retry_leg::chat(
                STEP,
                tree,
                &base_row(&model),
                &endpoint,
                body,
                cancelled,
                &crate::ui::window::log_line,
            )
        },
        &crate::ui::window::log_line,
    );
    match reply {
        Ok(sent) => {
            let text = sent.body.clone();
            let got = parse_answer(&sent.content_type, &text, numbers);
            // S3: cached only when complete; a stored partial answer would throw away the re-ask's chance.
            if subs::cached(got.len() == numbers.len() && !numbers.is_empty()) {
                // §6: the file holds the reconstructed numbered text; a repair (second call) never earns a cache slot.
                let second_call = subs::is_repair_request(message);
                if llm_cache::gap_fill_caches(second_call) {
                    let reconstructed: Vec<String> = numbers
                        .iter()
                        .filter_map(|number| {
                            got.get(number)
                                .map(|text| subs::numbered_one(*number, text))
                        })
                        .collect();
                    let stored = llm_cache::translate_store_value(&reconstructed.join("\n"), &text);
                    llm_cache::store(tree, STEP, &parts, &stored);
                }
            }
            Ok(got)
        }
        Err(reason) => Err(format!(
            "the translation model {model:?} did not answer: {reason}"
        )),
    }
}
