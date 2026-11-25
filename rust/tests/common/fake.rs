//! The loopback HTTP server tests put where audio.cpp, an LLM, sd.cpp or the video server would be. Every request
//! is recorded before it is answered, so once a call has its reply its record is already there.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub method: String,
    pub path: String,
    /// Every header, its name lower-cased.
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub bytes: Vec<u8>,
    pub reply: String,
}

impl Seen {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub fn line(&self) -> String {
        format!("{} {}", self.method, self.path)
    }
}

#[derive(Clone, Debug)]
pub struct Reply {
    /// 0 closes the connection without an answer.
    pub status: u16,
    pub body: Vec<u8>,
    content_type: String,
    /// An event stream: no `Content-Length`, the body ends when the connection does.
    events: bool,
    delay: Duration,
}

impl Reply {
    pub fn ok(body: impl Into<Vec<u8>>) -> Reply {
        Reply::status(200, body)
    }

    pub fn status(status: u16, body: impl Into<Vec<u8>>) -> Reply {
        Reply {
            status,
            body: body.into(),
            content_type: "application/json".into(),
            events: false,
            delay: Duration::ZERO,
        }
    }

    pub fn hang_up() -> Reply {
        Reply::status(0, "")
    }

    pub fn events(lines: &[String]) -> Reply {
        Reply {
            events: true,
            ..Reply::ok(lines.join("\n") + "\n\n").typed("text/event-stream")
        }
    }

    pub fn typed(mut self, content_type: &str) -> Reply {
        self.content_type = content_type.into();
        self
    }

    pub fn after(mut self, delay: Duration) -> Reply {
        self.delay = delay;
        self
    }
}

impl From<String> for Reply {
    fn from(body: String) -> Reply {
        Reply::ok(body)
    }
}

impl From<&str> for Reply {
    fn from(body: &str) -> Reply {
        Reply::ok(body)
    }
}

/// How long [`Fake::next_seen`] waits: a call that takes longer never went out.
const ASK_LIMIT: Duration = Duration::from_secs(120);

#[derive(Default)]
struct Log {
    seen: Mutex<Vec<Seen>>,
    arrived: Condvar,
}

impl Log {
    fn push(&self, seen: Seen) {
        self.seen.lock().unwrap().push(seen);
        self.arrived.notify_all();
    }

    /// The record once it holds `count` requests, or as it stands after `limit`.
    fn at_least(&self, count: usize, limit: Duration) -> MutexGuard<'_, Vec<Seen>> {
        let seen = self.seen.lock().unwrap();
        self.arrived
            .wait_timeout_while(seen, limit, |seen| seen.len() < count)
            .unwrap()
            .0
    }
}

pub struct Fake {
    url: String,
    log: Arc<Log>,
    script: Arc<Mutex<Vec<Reply>>>,
    read: AtomicUsize,
}

impl Fake {
    pub fn answering(answer: impl Fn(&Seen) -> Reply + Send + Sync + 'static) -> Fake {
        Fake::listen(move |log, mut seen, stream| {
            let reply = answer(&seen);
            seen.reply = String::from_utf8_lossy(&reply.body).into_owned();
            log.push(seen);
            write_reply(stream, &reply);
        })
    }

    /// Hands each recorded request and its socket to `handle`, for answers a [`Reply`] cannot say.
    pub fn raw(handle: impl Fn(&Seen, TcpStream) + Send + Sync + 'static) -> Fake {
        Fake::listen(move |log, seen, stream| {
            log.push(seen.clone());
            handle(&seen, stream);
        })
    }

    /// Answers each request with the next of `replies`; the last one answers every request after it.
    pub fn start<R: Into<Reply>>(replies: Vec<R>) -> Fake {
        let script: Arc<Mutex<Vec<Reply>>> =
            Arc::new(Mutex::new(replies.into_iter().map(Into::into).collect()));
        let left = script.clone();
        let mut fake = Fake::answering(move |_| {
            let mut left = left.lock().unwrap();
            if left.len() > 1 {
                left.remove(0)
            } else {
                left.first().cloned().unwrap_or_else(|| Reply::ok(""))
            }
        });
        fake.script = script;
        fake
    }

    pub fn start_slow(replies: Vec<String>, delay: Duration) -> Fake {
        Fake::start(
            replies
                .into_iter()
                .map(|reply| Reply::ok(reply).after(delay))
                .collect(),
        )
    }

    pub fn chat(content: &str) -> Fake {
        Fake::start(vec![serde_json::json!({
            "choices": [{ "message": { "content": content }, "finish_reason": "stop" }]
        })
        .to_string()])
    }

    /// Answers each path in `table` with its body, and any other path 404 with nothing.
    pub fn routes(table: &[(&str, &str)]) -> Fake {
        let table: Vec<(String, String)> = table
            .iter()
            .map(|(path, body)| (path.to_string(), body.to_string()))
            .collect();
        Fake::answering(move |seen| {
            table
                .iter()
                .find(|(path, _)| *path == seen.path)
                .map(|(_, body)| Reply::ok(body.as_str()))
                .unwrap_or_else(|| Reply::status(404, ""))
        })
    }

    pub fn silent() -> Fake {
        Fake::answering(|_| Reply::hang_up().after(Duration::from_secs(60)))
    }

    fn listen(serve: impl Fn(&Log, Seen, TcpStream) + Send + Sync + 'static) -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let url = format!("http://{}", listener.local_addr().expect("its address"));
        let log = Arc::new(Log::default());
        let (shared, serve) = (log.clone(), Arc::new(serve));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (log, serve) = (shared.clone(), serve.clone());
                std::thread::spawn(move || {
                    if let Some(seen) = read_request(&stream) {
                        serve(&log, seen, stream);
                    }
                });
            }
        });
        Fake {
            url,
            log,
            script: Arc::default(),
            read: AtomicUsize::new(0),
        }
    }

    pub fn url(&self) -> String {
        self.url.clone()
    }

    pub fn port(&self) -> u16 {
        self.url.rsplit(':').next().unwrap().parse().unwrap()
    }

    pub fn set_replies<R: Into<Reply>>(&self, replies: Vec<R>) {
        *self.script.lock().unwrap() = replies.into_iter().map(Into::into).collect();
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.log.seen.lock().unwrap().clone()
    }

    /// Every request once there are `count`, or what there is after [`super::WAIT_LIMIT`].
    pub fn wait_for(&self, count: usize) -> Vec<Seen> {
        self.log.at_least(count, super::WAIT_LIMIT).clone()
    }

    pub fn paths(&self, count: usize) -> Vec<String> {
        self.wait_for(count)
            .into_iter()
            .take(count)
            .map(|seen| seen.path)
            .collect()
    }

    /// The next request not handed out yet, if one arrives within `limit`.
    pub fn seen_within(&self, limit: Duration) -> Option<Seen> {
        let at = self.read.load(Ordering::SeqCst);
        let next = self.log.at_least(at + 1, limit).get(at).cloned()?;
        self.read.store(at + 1, Ordering::SeqCst);
        Some(next)
    }

    pub fn next_seen(&self) -> Seen {
        self.seen_within(ASK_LIMIT)
            .unwrap_or_else(|| panic!("no request reached the fake within {ASK_LIMIT:?}"))
    }

    /// Every request not handed out yet, waiting a moment for each straggler.
    pub fn rest(&self) -> Vec<Seen> {
        std::iter::from_fn(|| self.seen_within(Duration::from_millis(900))).collect()
    }

    /// How many requests [`Fake::rest`] hands out.
    pub fn drained(&self) -> usize {
        self.rest().len()
    }

    /// The next request and every one that follows it closely: a whole conversation once its flow returned.
    pub fn drain(&self) -> Vec<Seen> {
        let mut all = vec![self.next_seen()];
        all.extend(self.rest());
        all
    }
}

pub fn dead_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free port")
        .port()
}

/// `None` when the client hung up first.
pub fn read_request(stream: &TcpStream) -> Option<Seen> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    if reader.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let mut parts = line.split_whitespace();
    let mut seen = Seen {
        method: parts.next().unwrap_or_default().to_string(),
        path: parts.next().unwrap_or_default().to_string(),
        ..Default::default()
    };
    let mut length = 0;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).ok()? == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.trim_end().split_once(':') {
            let (name, value) = (name.trim().to_ascii_lowercase(), value.trim().to_string());
            if name == "content-length" {
                length = value.parse().unwrap_or(0);
            }
            seen.headers.push((name, value));
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    seen.body = String::from_utf8_lossy(&body).into_owned();
    seen.bytes = body;
    Some(seen)
}

pub fn write_reply(mut stream: TcpStream, reply: &Reply) {
    std::thread::sleep(reply.delay);
    if reply.status == 0 {
        return;
    }
    let reason = ureq::http::StatusCode::from_u16(reply.status)
        .ok()
        .and_then(|status| status.canonical_reason())
        .unwrap_or("Status");
    let length = if reply.events {
        String::new()
    } else {
        format!("Content-Length: {}\r\n", reply.body.len())
    };
    let mut framed = format!(
        "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\n{length}Connection: close\r\n\r\n",
        reply.status, reply.content_type
    )
    .into_bytes();
    framed.extend_from_slice(&reply.body);
    // One write: a body sent after its head waits out Nagle, and a client watching ⏹ meanwhile sees a half answer.
    let _ = stream.write_all(&framed);
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Both);
}
