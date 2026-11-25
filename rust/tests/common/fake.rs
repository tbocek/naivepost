//! The one loopback HTTP server the tests stand where audio.cpp, an LLM, sd.cpp or the video server would be:
//! it reads each request, records it, and answers what the test says. Every request is recorded BEFORE it is
//! answered, so once a call has its reply the record of it is already there.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// One request as the fake read it off the wire.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub method: String,
    pub path: String,
    /// Every header, its name lower-cased.
    pub headers: Vec<(String, String)>,
    pub body: String,
    /// The body exactly as sent.
    pub bytes: Vec<u8>,
    /// The body this request was answered with.
    pub reply: String,
}

impl Seen {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// `METHOD /path`, the start of the request line.
    pub fn line(&self) -> String {
        format!("{} {}", self.method, self.path)
    }
}

/// What the fake answers one request with.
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

    /// The connection closed without an answer.
    pub fn hang_up() -> Reply {
        Reply::status(0, "")
    }

    /// These SSE lines as one event stream.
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

    /// The same answer, held back `delay` first.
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

/// How long [`Fake::next_seen`] waits for a request: a call that takes longer is a call that never went out.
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

/// A server on a free loopback port, one thread per connection.
pub struct Fake {
    url: String,
    log: Arc<Log>,
    script: Arc<Mutex<Vec<Reply>>>,
    /// How many requests [`Fake::next_seen`] has handed out.
    read: AtomicUsize,
}

impl Fake {
    /// Answers each request with `answer(request)`.
    pub fn answering(answer: impl Fn(&Seen) -> Reply + Send + Sync + 'static) -> Fake {
        Fake::listen(move |log, mut seen, stream| {
            let reply = answer(&seen);
            seen.reply = String::from_utf8_lossy(&reply.body).into_owned();
            log.push(seen);
            write_reply(stream, &reply);
        })
    }

    /// Hands each request, once recorded, to `handle` with its socket, for answers a [`Reply`] cannot say: a
    /// stream written piece by piece, a hang-up watched for, an answer that waits for the test.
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

    /// [`Fake::start`] with every answer held back `delay`: a model that takes its time.
    pub fn start_slow(replies: Vec<String>, delay: Duration) -> Fake {
        Fake::start(
            replies
                .into_iter()
                .map(|reply| Reply::ok(reply).after(delay))
                .collect(),
        )
    }

    /// A chat server answering every request with `content`, the way an answer that ended ends.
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

    /// Takes every request and never answers it.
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

    /// The replies [`Fake::start`] answers from, from now on.
    pub fn set_replies<R: Into<Reply>>(&self, replies: Vec<R>) {
        *self.script.lock().unwrap() = replies.into_iter().map(Into::into).collect();
    }

    /// Every request so far, oldest first.
    pub fn seen(&self) -> Vec<Seen> {
        self.log.seen.lock().unwrap().clone()
    }

    /// Every request once there are `count`, or what there is after [`super::WAIT_LIMIT`].
    pub fn wait_for(&self, count: usize) -> Vec<Seen> {
        self.log.at_least(count, super::WAIT_LIMIT).clone()
    }

    /// The paths of the first `count` requests, in order, once they arrived.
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

    /// The next request not handed out yet.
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

/// A port nothing listens on.
pub fn dead_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free port")
        .port()
}

/// One request read off `stream`: its line, headers and `Content-Length` body. `None` when the client hung up first.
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

/// Answers `reply` on `stream` and closes it.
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
