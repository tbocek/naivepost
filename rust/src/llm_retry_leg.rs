//! F6.2 §3's live half: the patience every chat ask rides, put on the wire through [`chat`]. A 4xx/5xx comes back
//! from `server_leg` as `Ok(Sent)` and is classified here; a 2xx is an answer whatever its content.

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::cancel_leg;
use crate::exchange_leg;
use crate::layout::Tree;
use crate::llm_retry::{self};
use crate::requests::Request;
use crate::server_leg::{self, Sent};
use crate::services::{Endpoint, Kind};

const STOPPED_WAITING: &str = "cancelled while waiting for the server to come back";

/// Per slice; 50 ms is plenty against a five-second floor.
const NAP_POLL: Duration = Duration::from_millis(50);

/// Wait `seconds`, giving up the moment ⏹ lands: false means the run was stopped.
pub fn nap(seconds: u64) -> bool {
    let left = nap_duration(seconds);
    let started = Instant::now();
    while started.elapsed() < left {
        if cancel_leg::cancelled() {
            return false;
        }
        std::thread::sleep(NAP_POLL.min(left - started.elapsed()));
    }
    // A stop in the last slice still counts: no server problem for a run the user ended.
    !cancel_leg::cancelled()
}

/// `NAIVEPOST_RETRY_SCALE` divides it so a live test sits through the ladder in seconds; the log keeps §3's numbers.
fn nap_duration(seconds: u64) -> Duration {
    let scale = std::env::var("NAIVEPOST_RETRY_SCALE")
        .ok()
        .and_then(|text| text.trim().parse::<u64>().ok())
        .filter(|factor| *factor > 0)
        .unwrap_or(1);
    Duration::from_millis(seconds * 1000 / scale)
}

/// Either leg's failure; the status and body ride along so §3's device rule reads the real status.
enum Failure {
    Gone(String),
    Status {
        status: u16,
        body: String,
    },
    /// ⏹ landed before the dial or on the wire (F0.3 S3): no server problem, no patience. Carries the call's words.
    Stopped(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Gone(why) => out.write_str(why),
            Failure::Stopped(why) => out.write_str(why),
            Failure::Status { status, body } => write!(out, "answered {status}: {}", body.trim()),
        }
    }
}

impl Failure {
    /// §3: a 5xx naming a device, or a socket death on an endpoint that answered before, walks the ladder.
    fn went_away(&self, endpoint: &str) -> bool {
        match self {
            Failure::Gone(why) => llm_retry::transport_death(why) && has_answered(endpoint),
            Failure::Stopped(_) => false,
            Failure::Status { status, body } => llm_retry::device_failure(Some(*status), body),
        }
    }
}

/// Endpoints that answered since the app started. A refused endpoint with no history takes the short patience and
/// reports the server down (§02-services#1) instead of holding a run eight minutes over a box nobody started.
fn answered_once() -> &'static Mutex<std::collections::HashSet<String>> {
    static ANSWERED: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();
    ANSWERED.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
}

/// A poisoned lock only means a check panicked mid-call; the table is still ours.
fn has_answered(endpoint: &str) -> bool {
    answered_once()
        .lock()
        .map(|seen| seen.contains(endpoint))
        .unwrap_or(false)
}

/// So a later death of this endpoint counts as mid-call.
pub fn note_answer(endpoint: &str) {
    if let Ok(mut seen) = answered_once().lock() {
        seen.insert(endpoint.to_string());
    }
}

pub fn forget_answer_for_test(endpoint: &str) {
    if let Ok(mut seen) = answered_once().lock() {
        seen.remove(endpoint);
    }
}

/// Ask the LLM for one chat turn and keep asking until it answers, the patience runs out, or ⏹. Writes a timed row
/// per dial (§09 §10), logs each wait as §3 spells it, and returns the `Sent` unchanged.
pub fn chat(
    step: &str,
    tree: &Tree,
    base: &Request,
    endpoint: &Endpoint,
    body: &str,
    cancelled: &dyn Fn() -> bool,
    log: &dyn Fn(&str),
) -> Result<Sent, String> {
    chat_on(step, tree, base, endpoint, body, cancelled, log, &nap)
}

/// A holder that is not this step, compared without the per-ask `#N` (`slot_gate::hold`); only the first is named.
pub fn other_holder(step: &str, holders: &[String]) -> Option<String> {
    holders
        .iter()
        .map(|holder| holder.split('#').next().unwrap_or(holder.as_str()))
        .find(|holder| *holder != step)
        .map(str::to_string)
}

/// [`chat`] with the wait supplied. Every request is filed in the run's exchange page by [`dial`] (§7).
#[allow(clippy::too_many_arguments)]
pub fn chat_on(
    step: &str,
    tree: &Tree,
    base: &Request,
    endpoint: &Endpoint,
    body: &str,
    cancelled: &dyn Fn() -> bool,
    log: &dyn Fn(&str),
    sleep: &dyn Fn(u64) -> bool,
) -> Result<Sent, String> {
    dial(step, tree, base, endpoint, body, cancelled, log, sleep).answer
}

/// File one dialled call in the run's exchange page (§7), answered, refused or never answered, and log its lines.
#[allow(clippy::too_many_arguments)]
fn record_dial(
    step: &str,
    tree: &Tree,
    model: &str,
    body: &str,
    reply: Result<&Sent, &str>,
    started: Instant,
    log: &dyn Fn(&str),
    live: &exchange_leg::Live,
) {
    // Decided by the request, not by what arrived: the page's live section was opened (or not) when it went out.
    let streamed = live.asked_for_live();
    let took = started.elapsed().as_secs();
    let (reply_body, content_type, failure) = match reply {
        Ok(sent) => (
            sent.body.as_str(),
            sent.content_type.as_str(),
            sent.ok()
                .then(String::new)
                .unwrap_or_else(|| format!("answered {}: {}", sent.status, sent.body.trim())),
        ),
        Err(why) => ("", "", why.to_string()),
    };
    let problem = (!failure.is_empty()).then_some(failure);
    // A whole stream reads back through `call_of`'s parser; a cut-off one shows the hook's words or the raw body.
    let streamed_words = live.streamed_words();
    let partial = streamed
        && !streamed_words.is_empty()
        && !crate::llm_request::is_event_stream(content_type);
    let shown_reply = if partial {
        streamed_words.as_str()
    } else {
        reply_body
    };
    let shown_type = if partial {
        exchange_leg::WORDS_AS_RECEIVED
    } else {
        content_type
    };
    let call = exchange_leg::call_of(
        step,
        model,
        body,
        shown_reply,
        shown_type,
        took,
        problem.clone(),
    );
    // A streamed call is closed via `live.finish` (§7's other ending); anything else files the whole exchange.
    if streamed {
        live.finish(shown_reply, shown_type, took, problem, log);
    } else {
        exchange_leg::record(tree, step, &call, log);
    }
}

/// Plus how often the wire was touched, so "asked once and refused" differs from "waited through the ladder".
pub struct Dialled {
    pub answer: Result<Sent, String>,
}

/// [`chat_on`] itself. A 4xx refusing `tools` comes back after one dial (F6.1 resends without it), and a socket death
/// walks the ladder only when this endpoint answered before ([`has_answered`]).
#[allow(clippy::too_many_arguments)]
pub fn dial(
    step: &str,
    tree: &Tree,
    base: &Request,
    endpoint: &Endpoint,
    body: &str,
    cancelled: &dyn Fn() -> bool,
    log: &dyn Fn(&str),
    sleep: &dyn Fn(u64) -> bool,
) -> Dialled {
    let mut attempts = 0u32;
    // One dial, its answer untouched, so a caller with its own next move (F6.1's resend) sees it as it came.
    let mut one = || -> Result<Sent, Failure> {
        attempts += 1;
        let started = Instant::now();
        // ⏹ between rungs: nothing goes out and no other wait is spent.
        if cancelled() {
            return Err(Failure::Stopped(STOPPED_WAITING.to_string()));
        }
        // §02 §1: one request at a time per server; the wait goes in the row's wait column (§09 §10).
        let (slot, waited) = match crate::slot_gate::hold(&endpoint.url, step, cancelled) {
            Ok(got) => got,
            Err(crate::slot_gate::Wait::Cancelled) => {
                return Err(Failure::Stopped(STOPPED_WAITING.to_string()))
            }
        };
        if waited > 0.0 {
            if let Some(other) = other_holder(step, &crate::slot_gate::holders(&endpoint.url)) {
                log(&crate::slot_gate::waited_log(step, &other));
            }
        }
        // §7's live half: the page fills while you wait; the recorder reads the body to decide whether to stream.
        let live = exchange_leg::Live::new(tree, step, &base.model, body);
        let hook = live.opened_then_hook(log);
        let (_row, reply) = server_leg::call_dialed(
            tree,
            base,
            &server_leg::Dial {
                server: crate::services::Server::Llm,
                endpoint,
                kind: Kind::Chat,
                job: None,
                body: Some(body.as_bytes()),
                filename: None,
                cancelled,
                // §4: every chat call is streamed, so the stall rule holds for all.
                liveness: Some(crate::llm_watch_leg::Liveness::streamed(step)),
                waited_ms: (waited * 1000.0).round() as i64,
                delta: hook,
                budget: None,
                // §10: a retry is a line of its own, with its attempt number.
                attempt: attempts,
            },
        );
        // A §4 give-up leaves the reader alive: its late words must not land in the next attempt's section.
        live.close_attempt();
        // Given back before the reply is read (§4 holds it across the HTTP call only).
        drop(slot);
        match reply {
            Ok(sent) if sent.ok() => {
                note_answer(&endpoint.url);
                record_dial(
                    step,
                    tree,
                    &base.model,
                    body,
                    Ok(&sent),
                    started,
                    log,
                    &live,
                );
                Ok(sent)
            }
            Ok(sent) => {
                record_dial(
                    step,
                    tree,
                    &base.model,
                    body,
                    Ok(&sent),
                    started,
                    log,
                    &live,
                );
                Err(Failure::Status {
                    status: sent.status,
                    body: sent.body,
                })
            }
            Err(why) => {
                record_dial(
                    step,
                    tree,
                    &base.model,
                    body,
                    Err(why.as_str()),
                    started,
                    log,
                    &live,
                );
                if llm_retry::stopped_call(&why) {
                    return Err(Failure::Stopped(why));
                }
                Err(Failure::Gone(why))
            }
        }
    };
    let first = one();
    // A stop is the run's ending: no wait and no retry line (§3's patience is for a server that failed).
    if let Err(Failure::Stopped(why)) = &first {
        return Dialled {
            answer: Err(why.clone()),
        };
    }
    let refused_field = match &first {
        Err(Failure::Status { status, body }) => crate::degraded::refused_answer(*status, body),
        _ => false,
    };
    if refused_field {
        // Not transient, and the resend is a different request: hand it back after one dial.
        let why = match &first {
            Err(Failure::Status { status, body }) => crate::degraded::refused_reason(*status, body),
            _ => unreachable!("only a refused answer reaches here"),
        };
        return Dialled { answer: Err(why) };
    }
    // The loop's first call classifies the dial above and must not dial again (`attempts` already counts it).
    let mut first_attempt = Some(first);
    let mut attempt = || match first_attempt.take() {
        Some(carried) => carried,
        None => one(),
    };
    let outcome = llm_retry::run_saying(
        step,
        &mut attempt,
        sleep,
        // The run's own switch, not the process-wide one: another run's ⏹ must not stop this one.
        cancelled,
        &|problem: &Failure| problem.went_away(&endpoint.url),
        log,
    );
    // The last failure's own text comes back (§Failure-is-specific); a stop never reads as a server failure.
    let last_reason = match &outcome.last {
        Some(Failure::Gone(why)) => why.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
    };
    let answer = match outcome.answer {
        Some(sent) => Ok(sent),
        // A refused status comes back in the server's own words; anything else names the patience that ran out.
        None => Err(match (outcome.stopped, outcome.last) {
            // ⏹ on the wire of a later attempt reads as stopped too.
            (_, Some(Failure::Stopped(why))) => why,
            (false, Some(Failure::Status { status, body })) => {
                format!("at {} answered {}: {}", endpoint.url, status, body.trim())
            }
            (true, _) => STOPPED_WAITING.to_string(),
            _ => format!(
                "{last_reason} -- no answer after {} failed attempt(s)",
                outcome.failures
            ),
        }),
    };
    Dialled { answer }
}
