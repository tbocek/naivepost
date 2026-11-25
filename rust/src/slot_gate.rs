//! One request at a time per server, different servers side by side (02-services §1, 09 §4): one
//! [`crate::llm_liveness::Gate`] per server address, taken before the socket opens, released when the reply is in.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::llm_liveness::{Acquisition, Gate};

const POLL: Duration = Duration::from_millis(20);

/// A held server; dropping it gives the server back, so an early `?` releases too.
#[derive(Debug)]
pub struct Held {
    inner: Box<Guard>,
}

#[derive(Debug)]
struct Guard {
    url: String,
    step: String,
}

impl Drop for Held {
    fn drop(&mut self) {
        release(&self.inner.url, &self.inner.step);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    Cancelled,
}

/// §4's line for a step queued behind another step's call; behind its own call it waits silently.
pub fn waited_log(step: &str, other: &str) -> String {
    format!(">>> {step}: waited for the LLM -- it was busy with {other}; one request at a time")
}

/// Wait until `url`'s server is ours; `holder` is the step name. Returns the guard and the seconds waited.
pub fn hold(url: &str, holder: &str, cancelled: &dyn Fn() -> bool) -> Result<(Held, f64), Wait> {
    let started = Instant::now();
    // Per-ask suffix: two asks from one step sharing an identity would both go out at once.
    let holder = format!(
        "{holder}#{}",
        ASK.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    );
    loop {
        match acquire(url, &holder) {
            Acquisition::Taken => {
                return Ok((
                    Held {
                        inner: Box::new(Guard {
                            url: url.to_string(),
                            step: holder,
                        }),
                    },
                    started.elapsed().as_secs_f64(),
                ))
            }
            Acquisition::Waiting { log } => {
                if !log.is_empty() {
                    crate::ui::window::log_line(&log);
                }
            }
        }
        // Busy is a wait, not a failure (§4).
        if cancelled() {
            cancel_waiting(url, &holder);
            return Err(Wait::Cancelled);
        }
        std::thread::sleep(POLL);
    }
}

static ASK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

/// Not one lock over the registry: the map is locked only to find a gate; the wait is on the gate's own lock.
fn registry() -> &'static Mutex<HashMap<String, Arc<Mutex<Gate>>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<String, Arc<Mutex<Gate>>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn gate_of(url: &str) -> Arc<Mutex<Gate>> {
    registry()
        .lock()
        .expect("the gate map")
        .entry(url.to_string())
        .or_insert_with(|| Arc::new(Mutex::new(Gate::new(url, 1))))
        .clone()
}

fn acquire(url: &str, holder: &str) -> Acquisition {
    let gate = gate_of(url);
    let mut gate = gate.lock().expect("the gate");
    gate.acquire(holder)
}

/// ⏹ during a wait: leave the queue so a release does not hand the server to a step that gave up.
fn cancel_waiting(url: &str, holder: &str) {
    gate_of(url)
        .lock()
        .expect("the gate")
        .cancel_waiting(holder);
}

fn release(url: &str, holder: &str) {
    gate_of(url).lock().expect("the gate").release(holder);
}

/// The one exception to one request per server (§09 §4): `slots` at once, until dropped.
pub struct Opened {
    url: String,
}

pub fn open_to(url: &str, slots: u32) -> Opened {
    gate_of(url).lock().expect("the gate").set_slots(slots);
    Opened {
        url: url.to_string(),
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        gate_of(&self.url).lock().expect("the gate").set_slots(1);
    }
}

pub fn holders(url: &str) -> Vec<String> {
    let found = registry().lock().expect("the gate map").get(url).cloned();
    found
        .map(|gate| gate.lock().expect("the gate").holders())
        .unwrap_or_default()
}
