//! §02-services#1 / 09 §10: each web search and page read is timed and appended to `requests.tsv`.

use crate::layout::Tree;
use crate::request_timing::{self, Timer};
use crate::requests::{self, Outcome, Request, Service};

pub const KIND_SEARCH: &str = "search";

pub const KIND_READ: &str = "read";

pub fn session_tree() -> Option<Tree> {
    Tree::new(crate::startup::open_dir()).ok()
}

pub fn base_row(step: &str, kind: &str, asked: &str, answer: &str) -> Request {
    Request {
        started: requests::format_started(
            crate::server_leg::epoch_ms(),
            crate::server_leg::local_offset_secs(),
        ),
        step: step.to_string(),
        job: step.to_string(),
        service: Service::Web,
        kind: kind.to_string(),
        // What came back is the text handed to the model: the size the conversation grew by.
        sent_bytes: Some(asked.len() as i64),
        received_bytes: Some(answer.len() as i64),
        ..Default::default()
    }
}

pub fn record(
    step: &str,
    kind: &str,
    asked: &str,
    answer: &str,
    started_ms: i64,
    ended_ms: i64,
    outcome: Outcome,
) -> Option<Request> {
    let tree = session_tree()?;
    let base = base_row(step, kind, asked, answer);
    let mut timer = Timer::sent(started_ms);
    timer.first_byte(ended_ms);
    timer.finished(ended_ms);
    let mut row =
        request_timing::finish_row(&base, &timer, outcome, request_timing::next_attempt(None));
    request_timing::stamp_run(&mut row);
    // Written and ignored on failure: a cache-less, log-less step is still a correct step.
    requests::record(&tree, &row).ok()?;
    Some(row)
}

/// The refusal's sentence for the outcome column; `None` when the answer was content.
pub fn refusal_reason(answer: &str) -> Option<String> {
    if let Some(reason) = serde_json::from_str::<serde_json::Value>(answer)
        .ok()
        .and_then(|value| {
            value
                .get("error")
                .and_then(|why| why.as_str())
                .map(str::to_string)
        })
        .filter(|why| !why.is_empty())
    {
        return Some(reason);
    }
    ["web_search failed: ", "web_read failed: "]
        .iter()
        .find(|prefix| answer.starts_with(**prefix))
        .map(|prefix| answer[prefix.len()..].trim().to_string())
        .filter(|why| !why.is_empty())
}
