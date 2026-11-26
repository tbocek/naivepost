//! F0.3 ⏹ — the legs that make a press *do* something outside the rule table.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::run::{self, Subprocesses};

pub fn signal(pids: &[u32]) -> Vec<u32> {
    let termed: Vec<u32> = pids
        .iter()
        .copied()
        .filter(|pid| send(*pid, libc::SIGTERM))
        .collect();
    if !termed.is_empty() {
        let escalate = termed.clone();
        std::thread::spawn(move || {
            std::thread::sleep(KILL_GRACE);
            for pid in escalate {
                // Ignored SIGTERM: end it outright.
                if alive(pid) {
                    send(pid, libc::SIGKILL);
                }
            }
        });
    }
    termed
}

/// Long enough for a tool to clean up after itself, short enough that ⏹ feels instant.
const KILL_GRACE: Duration = Duration::from_millis(500);

fn send(pid: u32, signal: i32) -> bool {
    // SAFETY: `kill(2)` with a pid from our own registry; a stale pid only gives ESRCH or EPERM ("not signalled").
    unsafe { libc::kill(pid as libc::pid_t, signal) == 0 }
}

pub fn alive(pid: u32) -> bool {
    // SAFETY: signal 0 performs error checking without sending anything.
    unsafe { libc::kill(pid as libc::pid_t, 0) == 0 }
}

pub fn stop_registered(procs: &mut Subprocesses) -> Vec<u32> {
    let drained = procs.kill_all();
    signal(&drained)
}

/// §S5's question; process-wide since the walk runs on a worker and ⏹ asks on the window thread.
static IN_DESCRIBE: AtomicBool = AtomicBool::new(false);

pub fn enter_describe() {
    IN_DESCRIBE.store(true, Ordering::SeqCst);
}

/// Called even when the stage failed: a stale `true` would arm a restart for the next unrelated stop.
pub fn leave_describe() {
    IN_DESCRIBE.store(false, Ordering::SeqCst);
}

pub fn describe_stage() -> bool {
    IN_DESCRIBE.load(Ordering::SeqCst)
}

/// A stop that landed inside Describe, waiting for the next Prepare run to start over.
static RESTART_ARMED: AtomicBool = AtomicBool::new(false);

pub fn arm_describe_restart() {
    RESTART_ARMED.store(true, Ordering::SeqCst);
}

pub fn take_describe_restart() -> bool {
    RESTART_ARMED.swap(false, Ordering::SeqCst)
}

pub fn stop_page_preview(
    page: crate::shell::Page,
    transport: run::Transport,
) -> Option<run::Transport> {
    run::transport_for(page, transport)
        .filter(|t| t.playing || t.started)
        .map(|_| run::Transport {
            playing: false,
            started: false,
        })
}
