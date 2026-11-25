//! F6.2 — `spec/09-llm-and-tools.md` §3, retries.

use std::fmt::Display;

use crate::exchanges::{Message, Part};

pub const BACKOFF_SECONDS: [u64; 5] = [5, 20, 60, 120, 240];

/// The one short retry for a 4xx/5xx or an unusable answer, first failure only (§3): it covers a local stumble.
pub const RETRY_SECONDS: u64 = 2;

const DEATH_WORDS: [&str; 7] = [
    "eof",
    "connection reset",
    "connection refused",
    "broken pipe",
    "server closed",
    "no such host",
    "transport is closing",
];

pub const GONE_REPLY: &str = "is not answering";

/// How a leg says the user ended the call (before sending, on the wire, while waiting), not the server dying.
const CANCELLED_CASES: [&str; 3] = [
    "cancelled before sending",
    "cancelled mid-reply",
    "cancelled while waiting",
];

/// ⏹ ended the call, not the server: the retry leg spends no patience on it and the step reads it as stopped.
pub fn stopped_call(error: &str) -> bool {
    let lower = error.to_lowercase();
    CANCELLED_CASES.iter().any(|case| lower.contains(case))
}

/// Whether a `server_leg` failure string is a death rather than a stop dressed in the same words.
fn leg_says_gone(lower: &str) -> bool {
    lower.contains(GONE_REPLY) && !CANCELLED_CASES.iter().any(|case| lower.contains(case))
}

/// §3's condition words. `reset` and `refused` count only as `connection reset`/`refused`, so "the model refused" is
/// no death.
const DEATH_CONDITIONS: [(&str, bool); 3] =
    [("reset", true), ("refused", true), ("unreachable", false)];

pub const DEVICE_FAILURE_PHRASES: [&str; 8] = [
    "out of memory",
    "oom",
    "cannot allocate",
    "allocate",
    "alloc",
    "cuda",
    "vram",
    "gpu",
];

pub fn transport_death(error: &str) -> bool {
    if status_of(error).is_some() {
        return false;
    }
    let lower = error.to_lowercase();
    leg_says_gone(&lower)
        || DEATH_WORDS.iter().any(|word| contains_word(&lower, word))
        || DEATH_CONDITIONS.iter().any(|(word, needs_noun)| {
            contains_word(&lower, word) && (!needs_noun || contains_word(&lower, "connection"))
        })
}

/// A 5xx naming a device or memory failure. A 4xx never qualifies: no wait changes what the request got wrong.
pub fn device_failure(status: Option<u16>, body: &str) -> bool {
    if !matches!(status, Some(500..=599)) {
        return false;
    }
    let lower = body.to_lowercase();
    DEVICE_FAILURE_PHRASES
        .iter()
        .any(|phrase| contains_word(&lower, phrase))
}

pub fn status_of(text: &str) -> Option<u16> {
    const LABELS: [&str; 5] = ["status", "http", "http/", "code", "response"];
    let lower = without_urls(text);
    if !LABELS.iter().any(|label| lower.contains(label)) {
        return None;
    }
    // Padded so a run at either end has the same non-digit neighbour as one in the middle.
    let padded = format!(" {lower} ");
    let digits = |char: char| char.is_ascii_digit();
    let mut at = 0;
    while let Some(offset) = padded[at..].find(digits) {
        let start = at + offset;
        let end = start
            + padded[start..]
                .find(|char: char| !digits(char))
                .unwrap_or(padded.len() - start);
        // Exactly three digits between non-digits: a port or a byte count is not a status.
        if end - start == 3 {
            return padded[start..end].parse().ok();
        }
        at = end + 1;
    }
    None
}

fn without_urls(text: &str) -> String {
    text.to_lowercase()
        .split_whitespace()
        .map(|word| if word.contains("://") { " " } else { word })
        .collect::<Vec<&str>>()
        .join(" ")
}

fn contains_word(lower: &str, word: &str) -> bool {
    let haystack = format!(" {lower} ");
    let needle = format!(" {word}");
    let mut from = 0;
    while let Some(offset) = haystack[from..].find(&needle) {
        let end = from + offset + needle.len();
        // The word must end at a boundary too: "reset" must not match inside "resettable".
        if haystack[end..].starts_with(|next: char| !(next.is_alphanumeric() || next == '_')) {
            return true;
        }
        from = from + offset + 1;
    }
    false
}

/// How long to wait before asking again, given what failed and how many failures came before; `None`: the step fails.
pub fn wait_seconds(died: bool, failure: u32) -> Option<u64> {
    if died {
        return BACKOFF_SECONDS.get(failure as usize).copied();
    }
    (failure == 0).then_some(RETRY_SECONDS)
}

pub fn wait_spelling(seconds: u64) -> String {
    if seconds >= 60 && seconds.is_multiple_of(60) {
        let minutes = seconds / 60;
        return format!("{minutes} min");
    }
    format!("{seconds} s")
}

/// §3's line, byte for byte. `attempt` counts from zero; the log shows it one-based, out of the ladder's length.
pub fn gone_log(step: &str, reason: &str, seconds: u64, attempt: u32) -> String {
    format!(
        ">>> {step}: the server went away mid-call ({reason}) -- waiting {} and asking again ({} of {})",
        wait_spelling(seconds),
        attempt + 1,
        BACKOFF_SECONDS.len()
    )
}

/// The short retry's line: §3 gives none, but an unseen retry looks like a call that hung for two seconds.
pub fn waited_log(step: &str, reason: &str) -> String {
    format!(
        ">>> {step}: asked again after {} ({reason})",
        wait_spelling(RETRY_SECONDS)
    )
}

/// `answer` is `None` when the step fails; `stopped` (⏹ ended it) must not be reported as a server problem.
#[derive(Debug, Clone)]
pub struct Run<T, E> {
    pub answer: Option<T>,
    pub logs: Vec<String>,
    pub failures: u32,
    pub stopped: bool,
    /// So a caller can act on its kind, e.g. hand a declined refusal back in the server's own words.
    pub last: Option<E>,
}

impl<T, E> Run<T, E> {}

/// [`run`], each line also said through `say` as it happens; a ⏹ already landed says no wait at all.
pub fn run_saying<T, E: Display>(
    step: &str,
    call: &mut dyn FnMut() -> Result<T, E>,
    sleep: &dyn Fn(u64) -> bool,
    stopped: &dyn Fn() -> bool,
    died: &dyn Fn(&E) -> bool,
    say: &dyn Fn(&str),
) -> Run<T, E> {
    let mut out = Run {
        answer: None,
        logs: Vec::new(),
        failures: 0,
        stopped: false,
        last: None,
    };
    loop {
        match call() {
            Ok(answer) => {
                out.answer = Some(answer);
                return out;
            }
            Err(problem) => {
                let attempt = out.failures;
                out.failures += 1;
                let died = died(&problem);
                let reason = problem.to_string();
                out.last = Some(problem);
                let Some(wait) = wait_seconds(died, attempt) else {
                    return out;
                };
                if stopped() {
                    out.stopped = true;
                    return out;
                }
                let line = if died {
                    gone_log(step, &reason, wait, attempt)
                } else {
                    waited_log(step, &reason)
                };
                say(&line);
                out.logs.push(line);
                if !sleep(wait) || stopped() {
                    out.stopped = true;
                    return out;
                }
            }
        }
    }
}

pub const NO_ANSWER: &str = "you returned no answer at all -- the whole reply was reasoning. \
                             Think briefly, then write the complete JSON: every segment and every effect, \
                             not a sample";

/// The text after the last `</think>`, or the whole reply when there is none.
fn answer_of(reply: &str) -> &str {
    match reply.rfind("</think>") {
        Some(end) => &reply[end + "</think>".len()..],
        None => reply,
    }
}

/// Empty and all-reasoning are the same failure: there is nothing to parse.
pub fn no_answer(reply: &str) -> Option<&'static str> {
    if answer_of(reply).trim().is_empty() {
        return Some(NO_ANSWER);
    }
    None
}

pub fn think_again(thinking: bool, reply: &str) -> bool {
    thinking && no_answer(reply).is_none()
}

/// Put a rejected answer and its correction back into the conversation so the next attempt sees what it got wrong.
pub fn retry_turn(
    messages: Vec<Message>,
    reply: &str,
    problem: &str,
    tools_active: bool,
) -> Vec<Message> {
    let mut messages = messages;
    if !reply.trim().is_empty() {
        messages.push(Message {
            role: "assistant".to_string(),
            parts: vec![Part::Text(reply.to_string())],
        });
    }
    let correction =
        format!("Your answer failed validation: {problem}. Return corrected strict JSON only.");
    let role = if tools_active { "tool" } else { "user" };
    messages.push(Message {
        role: role.to_string(),
        parts: vec![Part::Text(correction)],
    });
    messages
}
