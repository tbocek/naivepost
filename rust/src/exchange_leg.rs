//! §03-shell §7: turns a chat call's request body and reply into one exchange, files it in the run's page, and
//! hands the app-log lines to whoever is logging.

use serde_json::Value;

use crate::exchanges::{self, Call, Message, Mode, Part, RunLog, ToolCall};
use crate::layout::Tree;
use crate::llm_request;

/// For a reply that is the model's words rather than a server's body.
pub const WORDS_AS_RECEIVED: &str = "text/plain";

pub fn call_of(
    step: &str,
    model: &str,
    request_body: &str,
    reply_body: &str,
    content_type: &str,
    took_secs: u64,
    error: Option<String>,
) -> Call {
    let asked: Value = serde_json::from_str(request_body).unwrap_or(Value::Null);
    // `enable_thinking` may appear twice (top level and `chat_template_kwargs`), always agreeing; none means execute.
    let thinking = asked
        .get("enable_thinking")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let messages = asked
        .get("messages")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(message_of).collect())
        .unwrap_or_default();
    let reply = llm_request::reply_from(content_type, reply_body).ok();
    let mut tool_calls: Vec<ToolCall> = reply.as_ref().map(calls_of).unwrap_or_default();
    if tool_calls.is_empty() {
        tool_calls = asked_tool_results(asked_messages(&asked));
    }
    let answered = match content_type {
        "" => llm_request::Reply::default(),
        // Words a stream already gave up are the answer as they stand (JSON words read as an envelope answer nothing).
        WORDS_AS_RECEIVED => llm_request::Reply {
            content: reply_body.to_string(),
            ..Default::default()
        },
        // A stream whose chunks carried no `finish_reason` still has an answer: the reassembled deltas.
        _ if llm_request::is_event_stream(content_type) => {
            let lines: Vec<&str> = reply_body.lines().collect();
            llm_request::from_events(&lines).reply
        }
        _ => match llm_request::reply_from(content_type, reply_body) {
            Ok(reply) => reply,
            // Not a chat answer (a prose refusal, a proxy's HTML): the server's own words are the reply.
            Err(_) => llm_request::Reply {
                content: reply_body.to_string(),
                ..Default::default()
            },
        },
    };
    let cut_off = answered.cut_off();
    Call {
        step: step.to_string(),
        model: model.to_string(),
        mode: if thinking {
            Mode::Thinking
        } else {
            Mode::Execute
        },
        took_secs,
        // Known only when the server reported it; §8 prints it when known.
        thinking_secs: None,
        messages,
        reply: answered.content.clone(),
        reasoning: (!answered.reasoning.is_empty()).then(|| answered.reasoning.clone()),
        tool_calls,
        cut_off,
        error,
    }
}

/// An `image_url` part keeps the data URL as sent, so the page shows the picture the model saw.
fn message_of(value: &Value) -> Option<Message> {
    let role = value.get("role")?.as_str()?.to_string();
    let parts = match value.get("content")? {
        Value::String(text) => vec![Part::Text(text.clone())],
        Value::Array(list) => list
            .iter()
            .filter_map(|part| match part.get("type").and_then(Value::as_str) {
                Some("text") => part
                    .get("text")
                    .and_then(Value::as_str)
                    .map(|t| Part::Text(t.to_string())),
                Some("image_url") => part
                    .get("image_url")
                    .and_then(|url| url.get("url"))
                    .and_then(Value::as_str)
                    .map(|url| Part::Image(url.to_string())),
                _ => None,
            })
            .collect(),
        Value::Null => Vec::new(),
        _ => return None,
    };
    let calls = value
        .get("tool_calls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|call| {
            let function = call.get("function")?;
            Some(Part::Call {
                name: function.get("name")?.as_str()?.to_string(),
                args: function
                    .get("arguments")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            })
        });
    let parts = parts.into_iter().chain(calls).collect();
    Some(Message { role, parts })
}

fn asked_messages(asked: &Value) -> &[Value] {
    asked
        .get("messages")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// For a reply that named no calls of its own (a retried ask answered as an event stream).
fn asked_tool_results(messages: &[Value]) -> Vec<exchanges::ToolCall> {
    messages
        .iter()
        .filter(|message| message.get("role").and_then(Value::as_str) == Some("tool"))
        .map(|message| exchanges::ToolCall {
            name: message
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            args: String::new(),
            result: message_content(message),
        })
        .collect()
}

fn message_content(message: &Value) -> String {
    match message.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter(|part| part.get("type").and_then(Value::as_str) != Some("image_url"))
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn calls_of(answered: &llm_request::Reply) -> Vec<ToolCall> {
    answered
        .tool_calls
        .iter()
        .map(|asked| ToolCall {
            name: asked.name.clone(),
            args: asked.args.clone(),
            result: String::new(),
        })
        .collect()
}

/// A normal answer reads as [`crate::tool_loop::call_note`] spells it; a refused or empty one says so.
pub fn call_line(call: &ToolCall) -> String {
    match exchanges::result_outcome(&call.result) {
        Some(outcome) => format!("{} — {outcome}", crate::tool_loop::call_note(call)),
        None => crate::tool_loop::call_note(call),
    }
}

pub fn round_of(
    step: &str,
    model: &str,
    messages: &[Message],
    turn: &crate::tool_loop::Turn,
) -> Call {
    Call {
        step: step.to_string(),
        model: model.to_string(),
        mode: Mode::Execute,
        took_secs: 0,
        thinking_secs: None,
        messages: messages.to_vec(),
        reply: turn.content.clone(),
        reasoning: None,
        tool_calls: turn.calls.clone(),
        cut_off: false,
        error: None,
    }
}

/// `MMDD-HHMMSS` plus a side-by-side row's tag.
fn stamp() -> String {
    let tag = PAGE_TAG.with(|tag| tag.borrow().clone());
    format!(
        "{}{tag}",
        page_stamp(
            crate::server_leg::epoch_ms(),
            crate::server_leg::local_offset_secs()
        )
    )
}

/// Local time; the calendar is [`crate::clock::civil_from_days`], the one `requests.tsv` reads too.
pub fn page_stamp(epoch_ms: i64, offset_secs: i32) -> String {
    let local = epoch_ms + i64::from(offset_secs) * 1000;
    let (days, millis) = (local.div_euclid(86_400_000), local.rem_euclid(86_400_000));
    let (_, month, day) = crate::clock::civil_from_days(days);
    let (hours, rest) = (millis / 3_600_000, millis % 3_600_000);
    let (minutes, seconds) = (rest / 60_000, (rest % 60_000) / 1000);
    format!("{month:02}{day:02}-{hours:02}{minutes:02}{seconds:02}")
}

/// The calling thread's run page, open from its first call until the next run starts.
static RUN: std::sync::LazyLock<
    std::sync::Mutex<
        std::collections::HashMap<std::thread::ThreadId, std::sync::Arc<std::sync::Mutex<RunLog>>>,
    >,
> = std::sync::LazyLock::new(Default::default);

/// Locked for one operation at a time, never across a `log(...)`: one run's write must not wait on another's log.
fn page() -> std::sync::Arc<std::sync::Mutex<RunLog>> {
    let me = std::thread::current().id();
    let mut held = match RUN.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    held.entry(me)
        .or_insert_with(|| std::sync::Arc::new(std::sync::Mutex::new(RunLog::new())))
        .clone()
}

/// Poison is taken as-is: a panic can only leave written text, and losing a page is not worth failing the call.
fn write_to(run: &std::sync::Arc<std::sync::Mutex<RunLog>>) -> std::sync::MutexGuard<'_, RunLog> {
    match run.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

pub struct Live {
    tree: Tree,
    step: String,
    model: String,
    body: String,
    /// A clone of the calling thread's holder, so [`Live::hook`] can hand it to §4's reader thread.
    run: std::sync::Arc<std::sync::Mutex<RunLog>>,
    streamed: std::sync::Arc<std::sync::Mutex<String>>,
    /// Set when this attempt ends, so a §4 give-up's abandoned reader stops writing into the next attempt's section.
    closed: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Read at open: a call made outside a run gets a page that ends with itself, as [`record`] does.
    owned_run: std::cell::Cell<bool>,
}

/// Fed every byte received so far, after each read; `Send + Sync` for §4's detached reader thread.
pub type ServerHook = std::sync::Arc<dyn Fn(&[u8]) + Send + Sync>;

/// Read from the JSON going out, so the page cannot claim a call was live when the body says it was not.
fn stream_asked(body: &str) -> bool {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|asked| asked.get("stream").and_then(Value::as_bool))
        .unwrap_or(false)
}

impl Live {
    /// `body` is the exact JSON going out: the page's request half and thinking label are read from it.
    pub fn new(tree: &Tree, step: &str, model: &str, body: &str) -> Self {
        Self {
            tree: tree.clone(),
            step: step.to_string(),
            model: model.to_string(),
            body: body.to_string(),
            run: page(),
            streamed: std::sync::Arc::new(std::sync::Mutex::new(String::new())),
            closed: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            owned_run: std::cell::Cell::new(false),
        }
    }

    /// Only a `"stream": true` body (§9 §1) has chunks to show; a one-shot ask is filed at the end by [`record`].
    pub fn asked_for_live(&self) -> bool {
        stream_asked(&self.body)
    }

    pub fn opened(&self, log: &dyn Fn(&str)) {
        self.owned_run.set(run_open());
        let call = call_of(&self.step, &self.model, &self.body, "", "", 0, None);
        let stamp = stamp();
        let lines = write_to(&self.run).begin(&self.tree, &stamp, &self.step, &call);
        for line in lines {
            log(&line);
        }
    }

    pub fn opened_then_hook(&self, log: &dyn Fn(&str)) -> Option<ServerHook> {
        if !self.asked_for_live() {
            return None;
        }
        self.opened(log);
        self.hook()
    }

    pub fn hook(&self) -> Option<ServerHook> {
        if !self.asked_for_live() {
            return None;
        }
        // One decoder per attempt; its mutex is held only for the decode, never across a write, so an overlapping late
        // read can at worst write a fragment twice, never deadlock.
        let held = std::sync::Arc::new(std::sync::Mutex::new((
            crate::llm_stream_leg::Delta::default(),
            0usize,
        )));
        let run = self.run.clone();
        // Kept for [`Live::finish`]: the closing rewrite prints the answer, not the wire.
        let seen = self.streamed.clone();
        // A §4 give-up leaves the reader thread running (`guarded`); its late words belong to a closed section.
        let closed = self.closed.clone();
        Some(std::sync::Arc::new(move |whole: &[u8]| {
            if closed.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            let fresh = {
                let mut guard = match held.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                let (decoder, read_so_far) = &mut *guard;
                let fresh = decoder.push(&whole[*read_so_far..]);
                *read_so_far = whole.len();
                fresh
            };
            if fresh.is_empty() {
                return;
            }
            if let Ok(mut words) = seen.lock() {
                words.push_str(&fresh);
            }
            let _ = write_to(&run).stream(&fresh);
        }))
    }

    /// Called the moment an attempt returns: a given-up call's reader thread is still alive (`guarded` detaches it).
    pub fn close_attempt(&self) {
        self.closed
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn streamed_words(&self) -> String {
        match self.streamed.lock() {
            Ok(seen) => seen.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// Rewrites the section from the finished answer; every dial ending calls this, unanswered ones included.
    pub fn finish(
        &self,
        reply_body: &str,
        content_type: &str,
        took_secs: u64,
        error: Option<String>,
        log: &dyn Fn(&str),
    ) {
        self.close_attempt();
        let call = call_of(
            &self.step,
            &self.model,
            &self.body,
            reply_body,
            content_type,
            took_secs,
            error,
        );
        let stamp = stamp();
        let lines = {
            let mut run = write_to(&self.run);
            let lines = run.complete(&self.tree, &stamp, &self.step, &call);
            // Outside a run the page ends with itself, so the next run's calls cannot soak into it (as [`record`]).
            if !self.owned_run.get() {
                run.reset();
            }
            lines
        };
        for line in lines {
            log(&line);
        }
    }
}

pub fn record(tree: &Tree, step: &str, call: &Call, log: &dyn Fn(&str)) {
    let stamp = stamp();
    let lines = {
        let run = page();
        let mut run = write_to(&run);
        let open = run_open();
        let lines = run.record(tree, &stamp, step, call);
        if !open {
            run.reset();
        }
        lines
    };
    for line in lines {
        log(&line);
    }
}

pub fn reset_run_for_test() -> Option<String> {
    RUN_OPEN.with(|cell| cell.set(false));
    write_to(&page()).reset()
}

thread_local! {
    static RUN_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Added to a side-by-side row's page name, so two rows starting in one second keep two pages.
    static PAGE_TAG: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// A page takes one open call at a time, so each row running beside others keeps its own; given back on drop.
pub struct RowPage;

impl RowPage {
    pub fn open(tag: &str) -> Self {
        RUN_OPEN.with(|cell| cell.set(true));
        PAGE_TAG.with(|held| *held.borrow_mut() = format!("-{tag}"));
        Self
    }
}

impl Drop for RowPage {
    fn drop(&mut self) {
        RUN_OPEN.with(|cell| cell.set(false));
        PAGE_TAG.with(|held| held.borrow_mut().clear());
        if let Ok(mut held) = RUN.lock() {
            held.remove(&std::thread::current().id());
        }
    }
}

pub fn row_page_to_share() -> Option<(std::sync::Arc<std::sync::Mutex<RunLog>>, String)> {
    let tag = PAGE_TAG.with(|tag| tag.borrow().clone());
    (!tag.is_empty()).then(|| (page(), tag))
}

/// Until the answer is dropped; the row waits for it, so their calls never overlap.
pub fn share_row_page(
    shared: Option<(std::sync::Arc<std::sync::Mutex<RunLog>>, String)>,
) -> Option<RowPage> {
    let (run, tag) = shared?;
    if let Ok(mut held) = RUN.lock() {
        held.insert(std::thread::current().id(), run);
    }
    RUN_OPEN.with(|cell| cell.set(true));
    PAGE_TAG.with(|held| *held.borrow_mut() = tag);
    Some(RowPage)
}

fn run_open() -> bool {
    RUN_OPEN.with(|cell| cell.get())
}

/// §10's `run` column; empty outside a run whose page is open.
pub fn current_page_name() -> String {
    if !run_open() {
        return String::new();
    }
    let held_page = page();
    let held = write_to(&held_page);
    held.page_rel().unwrap_or_default()
}

pub fn note_run_started() -> bool {
    RUN_OPEN.with(|cell| cell.set(true));
    write_to(&page()).reset().is_some()
}

/// So a later stray call does not land on a finished run's page; the page stays on disk.
pub fn note_run_ended() {
    RUN_OPEN.with(|cell| cell.set(false));
}
