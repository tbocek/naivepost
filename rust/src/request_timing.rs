//! Timing every request that leaves the machine — `spec/09-llm-and-tools.md` §10.

use crate::requests::{Outcome, Request, Service};

pub const OUTSIDE_SERVICES: [Service; 4] =
    [Service::Llm, Service::Audio, Service::Image, Service::Web];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timer {
    /// Zero means never queued.
    wait_ms: i64,
    sent_ms: i64,
    first_byte_ms: Option<i64>,
    end_ms: Option<i64>,
    thinking_ms: Option<i64>,
}

impl Timer {
    pub fn queued(waited_ms: i64, sent_ms: i64) -> Timer {
        Timer {
            wait_ms: waited_ms.max(0),
            sent_ms,
            first_byte_ms: None,
            end_ms: None,
            thinking_ms: None,
        }
    }

    pub fn sent(sent_ms: i64) -> Timer {
        Timer::queued(0, sent_ms)
    }

    /// Recorded once; a later call is ignored.
    pub fn first_byte(&mut self, at_ms: i64) {
        if self.first_byte_ms.is_none() {
            self.first_byte_ms = Some(at_ms);
        }
    }

    pub fn finished(&mut self, at_ms: i64) {
        self.end_ms = Some(at_ms);
    }

    pub fn thought(&mut self, ms: i64) {
        self.thinking_ms = Some(ms.max(0));
    }

    pub fn wait_ms(&self) -> i64 {
        self.wait_ms
    }

    /// `None` if nothing came back: a refused connection has no first byte, and `0.00` would claim one.
    pub fn first_byte_ms(&self) -> Option<i64> {
        self.first_byte_ms.map(|at| (at - self.sent_ms).max(0))
    }

    pub fn on_wire_ms(&self) -> Option<i64> {
        self.end_ms.map(|end| (end - self.sent_ms).max(0))
    }

    pub fn thinking_ms(&self) -> Option<i64> {
        self.thinking_ms
    }
}

/// No rounding here: `requests::write_line` formats two decimals, and rounding twice breaks the sums.
pub fn secs(ms: i64) -> f64 {
    ms as f64 / 1000.0
}

pub fn finish_row(base: &Request, timer: &Timer, outcome: Outcome, attempt: u32) -> Request {
    Request {
        started: base.started.clone(),
        run: base.run.clone(),
        step: base.step.clone(),
        job: base.job.clone(),
        service: base.service,
        model: base.model.clone(),
        kind: base.kind.clone(),
        sent_bytes: base.sent_bytes,
        images: base.images,
        received_bytes: base.received_bytes,
        tokens_in: base.tokens_in,
        tokens_out: base.tokens_out,
        wait_s: Some(secs(timer.wait_ms())),
        first_byte_s: timer.first_byte_ms().map(secs),
        on_wire_s: timer.on_wire_ms().map(secs),
        thinking_s: timer.thinking_ms().map(secs),
        outcome,
        attempt,
    }
}

/// §10's `run` column: the run's `llm/` page name, empty outside a run.
pub fn stamp_run(row: &mut crate::requests::Request) {
    if row.run.is_empty() {
        row.run = crate::exchange_leg::current_page_name();
    }
}

pub fn usage_of(body: &str) -> (Option<i64>, Option<i64>) {
    let Ok(asked) = serde_json::from_str::<serde_json::Value>(body) else {
        return stream_usage(body);
    };
    match usage_pair(asked.get("usage")) {
        Some(said) => said,
        // A plain answer with no `usage` is the server not saying: an empty pair.
        None => stream_usage(body),
    }
}

/// The last `data:` chunk carrying `usage` is the finished count (vLLM and llama.cpp repeat running totals).
fn stream_usage(body: &str) -> (Option<i64>, Option<i64>) {
    let mut latest: Option<(Option<i64>, Option<i64>)> = None;
    for line in body.lines() {
        let Some(payload) = line.trim().strip_prefix("data:") else {
            continue;
        };
        let Ok(chunk) = serde_json::from_str::<serde_json::Value>(payload.trim()) else {
            continue;
        };
        if let Some(said) = usage_pair(chunk.get("usage")) {
            latest = Some(said);
        }
    }
    latest.unwrap_or((None, None))
}

/// `None` when the key is missing or carries neither count: saying nothing is not a zero.
fn usage_pair(usage: Option<&serde_json::Value>) -> Option<(Option<i64>, Option<i64>)> {
    let usage = usage?;
    let taken = usage
        .get("prompt_tokens")
        .and_then(serde_json::Value::as_i64);
    let made = usage
        .get("completion_tokens")
        .and_then(serde_json::Value::as_i64);
    (taken.is_some() || made.is_some()).then_some((taken, made))
}

pub fn cached_row(base: &Request, attempt: u32) -> Request {
    Request {
        started: base.started.clone(),
        run: base.run.clone(),
        step: base.step.clone(),
        job: base.job.clone(),
        service: base.service,
        model: base.model.clone(),
        kind: base.kind.clone(),
        sent_bytes: base.sent_bytes,
        images: base.images,
        received_bytes: base.received_bytes,
        tokens_in: base.tokens_in,
        tokens_out: base.tokens_out,
        wait_s: None,
        first_byte_s: None,
        on_wire_s: None,
        thinking_s: None,
        outcome: Outcome::Cache,
        attempt,
    }
}

pub fn next_attempt(previous: Option<&Request>) -> u32 {
    previous.map(|row| row.attempt + 1).unwrap_or(1)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServiceTally {
    pub service: Service,
    pub count: usize,
    /// Cache rows add nothing: they were never on the wire.
    pub on_wire_s: f64,
    pub wait_s: f64,
    pub cached: usize,
}

pub fn tally(rows: &[Request]) -> Vec<ServiceTally> {
    OUTSIDE_SERVICES
        .iter()
        .filter_map(|service| {
            let mine: Vec<&Request> = rows.iter().filter(|row| row.service == *service).collect();
            if mine.is_empty() {
                return None;
            }
            Some(ServiceTally {
                service: *service,
                count: mine.len(),
                on_wire_s: mine.iter().filter_map(|row| row.on_wire_s).sum(),
                wait_s: mine.iter().filter_map(|row| row.wait_s).sum(),
                cached: mine
                    .iter()
                    .filter(|row| row.outcome == Outcome::Cache)
                    .count(),
            })
        })
        .collect()
}

fn service_name(service: Service) -> String {
    serde_json::to_string(&service)
        .expect("a service name is a word")
        .trim_matches('"')
        .to_string()
}

fn spell(seconds: f64) -> String {
    let whole = seconds.round().max(0.0) as u64;
    if whole >= 3600 {
        let hours = whole / 3600;
        let minutes = (whole % 3600) / 60;
        if minutes == 0 {
            return format!("{hours}h");
        }
        return format!("{hours}h {minutes}m");
    }
    if whole >= 60 {
        let minutes = whole / 60;
        let rest = whole % 60;
        // §10 prints `4m` and `6m 10s` in one sentence: a zero remainder drops the unit.
        if rest == 0 {
            return format!("{minutes}m");
        }
        return format!("{minutes}m {rest}s");
    }
    format!("{whole}s")
}

pub fn summary_line(tallies: &[ServiceTally]) -> String {
    if tallies.is_empty() {
        return ">>> requests: none".to_string();
    }
    let parts: Vec<String> = tallies
        .iter()
        .enumerate()
        .map(|(index, tally)| {
            let name = service_name(tally.service);
            // "on the wire" is said once, on the first clause; later services just give their total.
            let tail = if index == 0 { " on the wire" } else { "" };
            let mut line = format!("{name} {} in {}{tail}", tally.count, spell(tally.on_wire_s));
            if tally.wait_s > 0.0 {
                line.push_str(&format!(", {} waiting its turn", spell(tally.wait_s)));
            }
            line
        })
        .collect();
    format!(">>> requests: {}", parts.join("; "))
}

/// §10: a cache hit is a line too, with no time on the wire, so the file shows what a re-run saved.
pub fn record_cached(tree: &crate::layout::Tree, mut base: crate::requests::Request) {
    if base.started.is_empty() {
        base.started = crate::requests::format_started(
            crate::server_leg::epoch_ms(),
            crate::server_leg::local_offset_secs(),
        );
    }
    stamp_run(&mut base);
    let _ = crate::requests::record(tree, &cached_row(&base, 1));
}
