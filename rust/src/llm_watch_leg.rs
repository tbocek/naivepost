//! F6.3 §4's live half: the stall watch put around a real request.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::llm_liveness::{self, Poll, Watch};

/// What the caller says this call is, for the log's `>>> <step>` prefix, and whether §4's silence rule applies.
#[derive(Debug, Clone)]
pub struct Liveness {
    pub step: String,
    pub streamed: bool,
}

impl Liveness {
    pub fn streamed(step: &str) -> Liveness {
        Liveness {
            step: step.to_string(),
            streamed: true,
        }
    }
}

/// What the reader pings and the watch reads: when a byte last arrived, and whether any ever did.
#[derive(Debug, Default)]
pub struct Probe {
    /// Epoch seconds, as the watch works in.
    last_byte: AtomicU64,
    ever_arrived: AtomicBool,
    gave_up: AtomicBool,
    /// Text since the watch last looked, each piece with whether it is reasoning: what §4's heartbeat quotes.
    written: std::sync::Mutex<Vec<(String, bool)>>,
    /// Thinking and answer bytes so far, for [`crate::llm_live`]; never drained.
    thought_bytes: AtomicU64,
    answered_bytes: AtomicU64,
    /// The answer so far, never drained: the cut's live reading counts its segments in it (05 S2b).
    answer: std::sync::Mutex<String>,
}

impl Probe {
    pub fn new() -> Arc<Probe> {
        Arc::new(Probe::default())
    }

    /// Any byte counts, keep-alives included (§4).
    pub fn byte(&self) {
        self.byte_at(now_secs());
    }

    /// The stamp from the call's own clock, comparable with the `now` handed to [`Watch::poll`].
    pub fn byte_at(&self, now: u64) {
        self.last_byte.store(now, Ordering::Relaxed);
        self.ever_arrived.store(true, Ordering::Relaxed);
    }

    pub fn wrote(&self, text: &str, reasoning: bool) {
        let counter = if reasoning {
            &self.thought_bytes
        } else {
            &self.answered_bytes
        };
        counter.fetch_add(text.len() as u64, Ordering::Relaxed);
        if !reasoning {
            if let Ok(mut answer) = self.answer.lock() {
                answer.push_str(text);
            }
        }
        if let Ok(mut written) = self.written.lock() {
            written.push((text.to_string(), reasoning));
        }
    }

    pub fn take_written(&self) -> Vec<(String, bool)> {
        self.written
            .lock()
            .map(|mut written| std::mem::take(&mut *written))
            .unwrap_or_default()
    }

    pub fn carried(&self) -> (usize, usize) {
        (
            self.thought_bytes.load(Ordering::Relaxed) as usize,
            self.answered_bytes.load(Ordering::Relaxed) as usize,
        )
    }

    pub fn answer(&self) -> String {
        self.answer
            .lock()
            .map(|answer| answer.clone())
            .unwrap_or_default()
    }

    /// When the most recent byte arrived; `None` when none has.
    pub fn last_byte_seen(&self) -> Option<u64> {
        match self.last_byte.load(Ordering::Relaxed) {
            0 => None,
            secs => Some(secs),
        }
    }

    /// The watch ended this call, so the filed row says `stalled` rather than a generic error.
    pub fn note_gave_up(&self) {
        self.gave_up.store(true, Ordering::Relaxed);
    }

    pub fn gave_up(&self) -> bool {
        self.gave_up.load(Ordering::Relaxed)
    }
}

fn poll_wait() -> Duration {
    // Four looks per heartbeat (§4), floored so a watch still gets its four looks inside a short test minute.
    Duration::from_millis((llm_liveness::heartbeat_seconds() * 1000 / 4).max(50))
}

/// One epoch second plus a monotonic elapsed since start.
#[derive(Debug, Clone)]
pub struct WatchClock {
    origin: std::time::Instant,
    epoch: u64,
}

impl WatchClock {
    fn start() -> WatchClock {
        // `epoch` fixes the start and `origin.elapsed()` adds to it, so a wall-clock jump mid-call changes nothing.
        WatchClock {
            origin: std::time::Instant::now(),
            epoch: now_secs(),
        }
    }

    pub fn now(&self) -> u64 {
        self.epoch + self.origin.elapsed().as_secs()
    }
}

/// Wall-clock milliseconds: a bound in seconds is compared against real elapsed time, never a warped scale.
fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_millis() as u64)
        .unwrap_or_default()
}

fn now_secs() -> u64 {
    now_millis().div_ceil(1000)
}

/// Run `send` under §4's watch: heartbeats every minute, a give-up when the silence bound passes, and ⏹ read every
/// [`crate::server_leg::LET_GO_POLL`] (F0.3 S3). Both endings set `let_go`, so the socket closes and frees the server.
pub fn guarded<T: Send + 'static>(
    liveness: &Liveness,
    probe: &Arc<Probe>,
    cancelled: &dyn Fn() -> bool,
    let_go: &crate::server_leg::LetGo,
    send: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let stopped = || {
        let_go.now();
        Err(crate::server_leg::stopped_on_the_wire(&liveness.step))
    };
    if cancelled() {
        let_go.now();
        return Err(crate::server_leg::stopped_before_sending(&liveness.step));
    }
    // The worker holds its own clone of the clock, so its stamps and the ticker's `now` share one origin.
    let clock = WatchClock::start();
    let worker_clock = clock.clone();
    let worker_probe = probe.clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            let answer = send();
            // If it finished, whatever it read was proof of life (§4).
            worker_probe.byte_at(worker_clock.now());
            let _ = sender.send(answer);
        })
        .expect("a thread with an owned closure always starts");

    let mut watch = match liveness.streamed {
        true => Watch::streamed(&liveness.step, clock.now()),
        false => Watch::unstreamed(&liveness.step, clock.now()),
    }
    .with_stall_seconds(llm_liveness::stall_seconds());
    // The watch still looks four times per heartbeat (§4); ⏹ is read between its looks, far more often.
    let look = poll_wait();
    let mut looked = std::time::Instant::now();
    let mut read_out = std::time::Instant::now();
    loop {
        match receiver.recv_timeout(look.min(crate::server_leg::LET_GO_POLL)) {
            Ok(answer) => return answer,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err(format!(
                    "{}: the call ended without an answer",
                    liveness.step
                ))
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        }
        if cancelled() {
            return stopped();
        }
        if read_out.elapsed() >= crate::llm_live::EVERY {
            read_out = std::time::Instant::now();
            let (thought, answered) = probe.carried();
            crate::llm_live::publish(
                &liveness.step,
                &crate::llm_live::Reading {
                    thought,
                    answered,
                    seconds: clock.origin.elapsed().as_secs(),
                },
                probe,
            );
        }
        if looked.elapsed() < look {
            continue;
        }
        looked = std::time::Instant::now();
        if let Some(secs) = probe.last_byte_seen() {
            watch.byte_arrived(secs);
        }
        for (text, reasoning) in probe.take_written() {
            watch.wrote(&text, reasoning);
        }
        let now = clock.now();
        match watch.poll(now) {
            Poll::Idle => {}
            Poll::Heartbeat(line) => crate::ui::window::log_line(&line),
            Poll::GaveUp { log, blame } => {
                crate::ui::window::log_line(&log);
                // Tells the filing leg this is why it ended (§10's `stalled`).
                probe.note_gave_up();
                // §7's watchdog dump: this give-up is the stall a `hang-*.txt` records; a failed write changes nothing.
                crate::machine_store::note_hang(
                    &liveness.step,
                    std::time::Duration::from_secs(watch.quiet(now)),
                );
                // §4's give-up ends the call now; the abandoned read is let go and closes its socket at its next look.
                let_go.now();
                return Err(blame);
            }
        }
    }
}
