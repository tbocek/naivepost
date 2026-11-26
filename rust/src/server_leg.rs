//! The wire. §02-services#1 names four servers and the API each one serves.

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ureq::unversioned::transport::{
    time::Duration as WireDuration, Buffers, ConnectionDetails, Connector, DefaultConnector,
    NextTimeout, Transport,
};

use crate::request_timing::{self, Timer};
use crate::requests::{self, Outcome, Request, Service};
use crate::services::{self, Endpoint, Kind, Server};

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// F0.3 S3: how often a request on the wire asks whether it has been let go; a few looks a second spin no core.
pub const LET_GO_POLL: Duration = Duration::from_millis(100);

/// `llm_retry` reads these words as a stop rather than a server fault; `call_dialed` files the row as `cancelled`.
pub fn stopped_before_sending(path: &str) -> String {
    format!("{path}: cancelled before sending")
}

pub fn stopped_on_the_wire(path: &str) -> String {
    format!("{path}: cancelled mid-reply")
}

/// Set, the socket closes within [`LET_GO_POLL`], so the server sees the client go and frees its slot (§02 §1).
#[derive(Debug, Clone, Default)]
pub struct LetGo(Arc<AtomicBool>);

impl LetGo {
    pub fn new() -> LetGo {
        LetGo::default()
    }

    pub fn now(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

pub type Check = Arc<dyn Fn() -> bool + Send + Sync>;

/// Every connection asks `check` at least every [`LET_GO_POLL`] while waiting, reading or sending, and closes when
/// it says so; `ureq`'s own wait blocks until the server speaks, minutes for a thinking model.
pub fn agent_letting_go(check: Check) -> ureq::Agent {
    ureq::Agent::with_parts(
        ureq::Agent::config_builder().build(),
        DefaultConnector::new().chain(LetGoConnector(check)),
        ureq::unversioned::resolver::DefaultResolver::default(),
    )
}

struct LetGoConnector(Check);

impl std::fmt::Debug for LetGoConnector {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("LetGoConnector")
    }
}

impl Connector<Box<dyn Transport>> for LetGoConnector {
    type Out = LetGoTransport;

    fn connect(
        &self,
        _details: &ConnectionDetails,
        chained: Option<Box<dyn Transport>>,
    ) -> Result<Option<Self::Out>, ureq::Error> {
        if (self.0)() {
            return Err(let_go_error());
        }
        Ok(chained.map(|inner| LetGoTransport {
            inner,
            check: self.0.clone(),
        }))
    }
}

struct LetGoTransport {
    inner: Box<dyn Transport>,
    check: Check,
}

impl std::fmt::Debug for LetGoTransport {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("LetGoTransport")
            .field("inner", &self.inner)
            .finish()
    }
}

/// Not `Interrupted`: `read_to_end` and friends retry that kind, so a stop mid-body would spin forever.
fn let_go_error() -> ureq::Error {
    ureq::Error::Io(std::io::Error::new(
        std::io::ErrorKind::ConnectionAborted,
        "let go: the run was stopped",
    ))
}

impl Transport for LetGoTransport {
    fn buffers(&mut self) -> &mut dyn Buffers {
        self.inner.buffers()
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        if (self.check)() {
            return Err(let_go_error());
        }
        self.inner.transmit_output(amount, timeout)
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        // The wait cut into looks, each a chance to see ⏹; only the wait's own end is reported as its timeout.
        let started = Instant::now();
        loop {
            if (self.check)() {
                return Err(let_go_error());
            }
            let left = match timeout.after {
                WireDuration::NotHappening => None,
                WireDuration::Exact(after) => Some(after.saturating_sub(started.elapsed())),
            };
            let slice = left.map_or(LET_GO_POLL, |left| left.min(LET_GO_POLL));
            let look = NextTimeout {
                after: WireDuration::Exact(slice.max(Duration::from_millis(1))),
                reason: timeout.reason,
            };
            match self.inner.await_input(look) {
                Err(ureq::Error::Timeout(_)) if left.is_none_or(|left| left > slice) => continue,
                other => return other,
            }
        }
    }

    fn is_open(&mut self) -> bool {
        self.inner.is_open()
    }

    fn is_tls(&self) -> bool {
        self.inner.is_tls()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sent {
    pub status: u16,
    pub body: String,
    /// Lower-cased, empty when none was sent; §09 §1 reads only `text/event-stream` as an event stream.
    pub content_type: String,
    pub sent_bytes: Option<i64>,
    pub received_bytes: i64,
    pub wait_ms: i64,
    pub first_byte_ms: Option<i64>,
    pub on_wire_ms: Option<i64>,
    pub thinking_ms: Option<i64>,
}

impl Sent {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

fn down(server: Server, url: &str, why: &str) -> String {
    format!("{} ({}) is not answering: {why}", server_label(server), url)
}

/// §09 §2 S8: a server no request reached, so a pass stops asking it rather than dialling once per line.
pub fn is_down(why: &str) -> bool {
    why.contains(") is not answering: ")
}

fn server_label(server: Server) -> &'static str {
    match server {
        Server::Llm => "llm",
        Server::Audio => "audio.cpp",
        Server::Image => "sd.cpp",
    }
}

fn service_of(server: Server) -> Service {
    match server {
        Server::Llm => Service::Llm,
        Server::Audio => Service::Audio,
        Server::Image => Service::Image,
    }
}

pub fn epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_millis() as i64)
        .unwrap_or_default()
}

pub fn local_offset_secs() -> i32 {
    0
}

pub fn send(
    server: Server,
    endpoint: &Endpoint,
    kind: Kind,
    job: Option<&str>,
    body: Option<&str>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Sent, String> {
    send_named(
        server,
        endpoint,
        kind,
        job,
        body.map(str::as_bytes),
        None,
        cancelled,
    )
}

pub fn send_budget(
    server: Server,
    endpoint: &Endpoint,
    kind: Kind,
    job: Option<&str>,
    body: Option<&str>,
    budget: Option<std::time::Duration>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Sent, String> {
    send_pinged(
        server,
        endpoint,
        kind,
        job,
        body.map(str::as_bytes),
        None,
        cancelled,
        None,
        None,
        budget,
    )
}

pub fn send_named(
    server: Server,
    endpoint: &Endpoint,
    kind: Kind,
    job: Option<&str>,
    body: Option<&[u8]>,
    filename: Option<&str>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Sent, String> {
    send_pinged(
        server, endpoint, kind, job, body, filename, cancelled, None, None, None,
    )
}

/// [`send_named`] with §4's byte ping. ⏹ reaches the request on the wire (F0.3 S3): a scoped worker sends while
/// this thread reads `cancelled` every [`LET_GO_POLL`], and on a stop lets go and answers at once.
fn send_pinged(
    server: Server,
    endpoint: &Endpoint,
    kind: Kind,
    job: Option<&str>,
    body: Option<&[u8]>,
    filename: Option<&str>,
    cancelled: &dyn Fn() -> bool,
    probe: Option<&crate::llm_watch_leg::Probe>,
    delta: Option<&Delta>,
    budget: Option<std::time::Duration>,
) -> Result<Sent, String> {
    #![allow(clippy::too_many_arguments)]
    let rides = services::rides_cancel_context(kind);
    if rides && cancelled() {
        return Err(stopped_before_sending(&kind.path(job)));
    }
    let let_go = LetGo::new();
    std::thread::scope(|scope| {
        let (sender, answer) = std::sync::mpsc::channel();
        let worker_let_go = let_go.clone();
        scope.spawn(move || {
            let sent = send_wire(
                server,
                endpoint,
                kind,
                job,
                body,
                filename,
                &worker_let_go,
                probe,
                delta,
                budget,
            );
            let _ = sender.send(sent);
        });
        loop {
            match answer.recv_timeout(LET_GO_POLL) {
                // A reply that finished in the same moment ⏹ landed still belongs to a stopped run.
                Ok(Ok(_)) if rides && cancelled() => {
                    return Err(stopped_on_the_wire(&kind.path(job)))
                }
                Ok(sent) => return sent,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(down(
                        server,
                        &endpoint.url,
                        "the call ended without an answer",
                    ))
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            }
            if rides && cancelled() {
                let_go.now();
                return Err(stopped_on_the_wire(&kind.path(job)));
            }
        }
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn send_wire(
    server: Server,
    endpoint: &Endpoint,
    kind: Kind,
    job: Option<&str>,
    body: Option<&[u8]>,
    filename: Option<&str>,
    let_go: &LetGo,
    probe: Option<&crate::llm_watch_leg::Probe>,
    delta: Option<&Delta>,
    budget: Option<std::time::Duration>,
) -> Result<Sent, String> {
    if let_go.is_set() {
        return Err(stopped_before_sending(&kind.path(job)));
    }
    let url = format!("{}{}", endpoint.url.trim_end_matches('/'), kind.path(job));
    let agent = {
        let switch = let_go.clone();
        agent_letting_go(Arc::new(move || switch.is_set()))
    };

    let overall = services::timeout_for(kind).or(budget);
    // Nothing about silence: a chat ask has no whole-call ceiling (§1), and §4's silence rule is not the socket's.
    let builder = match kind.method() {
        "POST" => agent.post(&url),
        _ => agent.get(&url).force_send_body(),
    };
    let builder = builder
        .config()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_recv_body(overall)
        .timeout_global(overall)
        // 4xx/5xx come back as a response: §1's upload rule needs the status and the server's own message.
        .http_status_as_error(false)
        .build();

    let sent_bytes = body.map(|text| text.len() as i64);
    let started = Instant::now();

    let mut builder = builder;
    if let Some(bearer) = services::authorization(&endpoint.key) {
        builder = builder.header("Authorization", bearer);
    }
    if let Some(name) = filename {
        builder = builder.header("X-Audiocpp-Filename", name);
    }
    // Every other body is JSON and says so (§1): a FastAPI proxy answers 400 to a body with no content type.
    if body.is_some() && filename.is_none() {
        builder = builder.header("Content-Type", "application/json");
    }

    let response = match body {
        Some(text) => builder.send(text),
        None => builder.send_empty(),
    };

    let response = match response {
        Ok(response) => response,
        // Let go of while it waited for its first byte: a stop, not a server that is not answering.
        Err(_) if let_go.is_set() => return Err(stopped_on_the_wire(&kind.path(job))),
        Err(err) => return Err(down(server, &url, &err.to_string())),
    };
    let status = response.status().as_u16();
    let header = response
        .headers()
        .get("content-type")
        .map(|value| value.to_str().unwrap_or_default().trim().to_string())
        .unwrap_or_default();
    let mut reader = response.into_body().into_reader();
    let on_chunk = delta;
    let mut buf = Vec::new();
    let mut first: Option<i64> = None;
    // §10's thinking column: the first read bringing answer text after reasoning text is when thinking stopped.
    let mut saw_reasoning = false;
    let mut thinking: Option<i64> = None;
    let mut counted_to = 0usize;
    let total_reads = loop {
        let mut chunk = [0u8; 8192];
        match reader.read(&mut chunk) {
            Ok(0) => break started.elapsed().as_millis() as i64,
            Ok(n) => {
                let elapsed = started.elapsed().as_millis() as i64;
                // Any byte counts (§4), except only blank text: a model stuck on newlines is not answering.
                if let Some(probe) = probe {
                    if crate::llm_liveness::says_something(&chunk[..n]) {
                        probe.byte();
                    }
                }
                buf.extend_from_slice(&chunk[..n]);
                if let Some(probe) = probe {
                    if let Some(end) = buf[counted_to..].iter().rposition(|b| *b == b'\n') {
                        let lines = String::from_utf8_lossy(&buf[counted_to..counted_to + end]);
                        for line in lines.lines() {
                            for (text, reasoning) in crate::llm_request::delta_text(line) {
                                probe.wrote(&text, reasoning);
                            }
                        }
                        counted_to += end + 1;
                    }
                }
                if thinking.is_none() {
                    let fresh = String::from_utf8_lossy(&chunk[..n]);
                    if fresh.contains("reasoning_content") {
                        saw_reasoning = true;
                    }
                    if saw_reasoning && fresh.contains("\"content\"") {
                        thinking = Some(elapsed);
                    }
                }
                if let Some(sink) = &on_chunk {
                    sink(&buf);
                }
                if first.is_none() {
                    first = Some(elapsed);
                }
            }
            Err(why) => {
                drop(reader);
                let _ = why;
                if let_go.is_set() {
                    return Err(stopped_on_the_wire(&kind.path(job)));
                }
                return Err(down(server, &url, "the connection died mid-reply"));
            }
        }
    };
    let total = total_reads;
    let text = String::from_utf8_lossy(&buf).to_string();
    let content_type = header.to_ascii_lowercase();

    // A reply that finished in the same moment ⏹ landed still belongs to a stopped run.
    if let_go.is_set() {
        return Err(stopped_on_the_wire(&kind.path(job)));
    }

    Ok(Sent {
        status,
        body: text,
        content_type,
        sent_bytes,
        received_bytes: buf.len() as i64,
        wait_ms: 0,
        first_byte_ms: Some(first.unwrap_or_else(|| started.elapsed().as_millis() as i64)),
        on_wire_ms: Some(total),
        thinking_ms: thinking,
    })
}

pub fn call(
    tree: &crate::layout::Tree,
    base: &Request,
    server: Server,
    endpoint: &Endpoint,
    kind: Kind,
    job: Option<&str>,
    body: Option<&str>,
    cancelled: &dyn Fn() -> bool,
) -> (Request, Result<Sent, String>) {
    #![allow(clippy::too_many_arguments)]
    call_budget(
        tree, base, server, endpoint, kind, job, body, None, cancelled,
    )
}

pub fn call_budget(
    tree: &crate::layout::Tree,
    base: &Request,
    server: Server,
    endpoint: &Endpoint,
    kind: Kind,
    job: Option<&str>,
    body: Option<&str>,
    budget: Option<std::time::Duration>,
    cancelled: &dyn Fn() -> bool,
) -> (Request, Result<Sent, String>) {
    #![allow(clippy::too_many_arguments)]
    call_dialed(
        tree,
        base,
        &Dial {
            server,
            endpoint,
            kind,
            job,
            body: body.map(str::as_bytes),
            filename: None,
            cancelled,
            liveness: None,
            waited_ms: 0,
            delta: None,
            budget,
            attempt: 1,
        },
    )
}

pub struct Dial<'a> {
    pub server: Server,
    pub endpoint: &'a Endpoint,
    pub kind: Kind,
    pub job: Option<&'a str>,
    /// Bytes, not text: a WAV pushed through a lossy UTF-8 string arrives with every invalid byte replaced.
    pub body: Option<&'a [u8]>,
    pub filename: Option<&'a str>,
    pub cancelled: &'a dyn Fn() -> bool,
    /// §4's watch: `Some` puts the request under the stall rule and the heartbeat; only a chat ask sets it.
    pub liveness: Option<crate::llm_watch_leg::Liveness>,
    pub waited_ms: i64,
    /// §7's live reply: called after every read with every byte so far; the caller decodes only what is new.
    pub delta: Option<Delta>,
    pub budget: Option<std::time::Duration>,
    pub attempt: u32,
}

pub type Delta = std::sync::Arc<dyn Fn(&[u8]) + Send + Sync>;

pub fn call_dialed(
    tree: &crate::layout::Tree,
    base: &Request,
    dial: &Dial<'_>,
) -> (Request, Result<Sent, String>) {
    let attempt = dial.attempt.max(1);
    let timer_start = epoch_ms();
    let mut watched: Option<std::sync::Arc<crate::llm_watch_leg::Probe>> = None;
    let result = match &dial.liveness {
        // Under §4's watch: the send runs where a blocked read cannot stop the ticker.
        Some(liveness) => {
            let probe = crate::llm_watch_leg::Probe::new();
            watched = Some(probe.clone());
            let ping = Some(probe.clone());
            let cancelled_now = crate::cancel_leg::cancel_check_now();
            let server = dial.server;
            let endpoint = dial.endpoint.clone();
            let kind = dial.kind;
            let job = dial.job.map(str::to_owned);
            let body = dial.body.map(<[u8]>::to_vec);
            let filename = dial.filename.map(str::to_owned);
            let delta = dial.delta.clone();
            // ⏹ and §4's give-up end the call from the watching thread; the switch makes the detached read close.
            let let_go = LetGo::new();
            let worker_let_go = let_go.clone();
            let rides = services::rides_cancel_context(kind);
            crate::llm_watch_leg::guarded(
                liveness,
                &probe,
                &|| rides && (dial.cancelled)(),
                &let_go,
                move || {
                    if rides && cancelled_now() {
                        return Err(stopped_before_sending(&kind.path(job.as_deref())));
                    }
                    let sent = send_wire(
                        server,
                        &endpoint,
                        kind,
                        job.as_deref(),
                        body.as_deref(),
                        filename.as_deref(),
                        &worker_let_go,
                        ping.as_deref(),
                        delta.as_ref(),
                        None,
                    );
                    match sent {
                        Ok(_) if rides && cancelled_now() => {
                            Err(stopped_on_the_wire(&kind.path(job.as_deref())))
                        }
                        other => other,
                    }
                },
            )
        }
        None => send_pinged(
            dial.server,
            dial.endpoint,
            dial.kind,
            dial.job,
            dial.body,
            dial.filename,
            dial.cancelled,
            None,
            dial.delta.as_ref(),
            dial.budget,
        ),
    };
    let mut timer = Timer::queued(dial.waited_ms, timer_start);
    match &result {
        Ok(reply) => {
            if let Some(first) = reply.first_byte_ms {
                timer.first_byte(timer_start + first);
            }
            if let Some(total) = reply.on_wire_ms {
                timer.finished(timer_start + total);
            }
            if let Some(thinking) = reply.thinking_ms {
                timer.thought(thinking);
            }
        }
        Err(_) => timer.finished(epoch_ms()),
    }

    let outcome = match &result {
        Ok(reply) if reply.ok() => Outcome::Ok,
        Ok(reply) => Outcome::Error(format!("{}", reply.status)),
        Err(_) if watched.as_ref().is_some_and(|probe| probe.gave_up()) => Outcome::Stalled,
        Err(reason) if reason.contains("cancelled") => Outcome::Cancelled,
        Err(reason) => Outcome::Error(reason.clone()),
    };

    let mut row = fill_sizes(
        request_timing::finish_row(base, &timer, outcome, attempt),
        dial.body,
    );
    if let Ok(reply) = &result {
        if row.received_bytes.is_none() {
            row.received_bytes = Some(reply.received_bytes);
        }
        if row.tokens_in.is_none() && row.tokens_out.is_none() {
            let (taken, made) = request_timing::usage_of(&reply.body);
            row.tokens_in = taken;
            row.tokens_out = made;
        }
    }
    request_timing::stamp_run(&mut row);
    row.started = requests::format_started(timer_start, local_offset_secs());
    let _ = requests::record(tree, &row);
    (row, result)
}

pub fn fill_sizes(mut row: Request, body: Option<&[u8]>) -> Request {
    let Some(text) = body else { return row };
    if row.sent_bytes.is_none() {
        let asked: serde_json::Value =
            serde_json::from_slice(text).unwrap_or(serde_json::Value::Null);
        let bytes = asked
            .get("messages")
            .and_then(|messages| messages.as_array())
            .map(|list| {
                list.iter()
                    .flat_map(|message| {
                        message
                            .get("content")
                            .and_then(|content| content.as_array())
                            .map(|parts| parts.to_vec())
                            .unwrap_or_default()
                    })
                    .filter(|part| {
                        part.get("type").and_then(serde_json::Value::as_str) == Some("text")
                    })
                    .map(|part| {
                        part.get("text")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or_default()
                            .len()
                    })
                    .sum::<usize>()
            });
        row.sent_bytes = Some(bytes.unwrap_or(text.len()) as i64);
    }
    if row.images.is_none() {
        let images = serde_json::from_slice::<serde_json::Value>(text)
            .ok()
            .and_then(|asked| {
                Some(
                    asked
                        .get("messages")?
                        .as_array()?
                        .iter()
                        .flat_map(|message| {
                            message
                                .get("content")
                                .and_then(|content| content.as_array())
                                .map(|parts| parts.to_vec())
                                .unwrap_or_default()
                        })
                        .filter(|part| {
                            part.get("type").and_then(serde_json::Value::as_str)
                                == Some("image_url")
                        })
                        .count(),
                )
            })
            .unwrap_or_else(|| {
                String::from_utf8_lossy(text)
                    .matches("\"image_url\"")
                    .count()
                    / 2
            });
        if images > 0 {
            row.images = u32::try_from(images).ok();
        }
    }
    row
}

pub fn base_row(
    server: Server,
    model: &str,
    kind: &str,
    run: &str,
    step: &str,
    job: &str,
) -> Request {
    Request {
        started: requests::format_started(epoch_ms(), local_offset_secs()),
        run: run.to_string(),
        step: step.to_string(),
        job: job.to_string(),
        service: service_of(server),
        model: model.to_string(),
        kind: kind.to_string(),
        ..Default::default()
    }
}
