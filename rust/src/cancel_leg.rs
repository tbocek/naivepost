//! F0.3 S3's third leg: one cancel switch per session, pressed on the GUI thread and read by every HTTP leg.
//! Generation-scoped: a leg is cancelled only while the generation it captured is the stopped one.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// ⏹ is felt within a blink without spinning a core.
const POLL: Duration = Duration::from_millis(50);

static STOPPED_GEN: AtomicU64 = AtomicU64::new(0);
static ANY_STOPPED: AtomicBool = AtomicBool::new(false);
/// 0 is the idle generation, which no ⏹ names.
static CURRENT_GEN: AtomicU64 = AtomicU64::new(0);

/// Set the generation, so the switch and `RunBar::run_epoch` stay one counter.
pub fn reset_to(epoch: u64) {
    ANY_STOPPED.store(false, Ordering::SeqCst);
    CURRENT_GEN.store(epoch, Ordering::SeqCst);
    HOLDING.swap(0, Ordering::SeqCst);
}

pub fn current_generation() -> u64 {
    CURRENT_GEN.load(Ordering::SeqCst)
}

/// ⏹: stop everything riding the cancel context; lock-free, as the press cannot wait on a worker's mutex.
pub fn cancel_now() {
    STOPPED_GEN.store(CURRENT_GEN.load(Ordering::SeqCst), Ordering::SeqCst);
    ANY_STOPPED.store(true, Ordering::SeqCst);
}

pub fn cancelled_at(epoch: u64) -> bool {
    ANY_STOPPED.load(Ordering::SeqCst) && STOPPED_GEN.load(Ordering::SeqCst) == epoch
}

/// The closure [`crate::server_leg`] takes; a leg outside any run passes [`NO_RUN`], which no ⏹ names.
pub fn cancel_check(epoch: u64) -> impl Fn() -> bool {
    move || cancelled_at(epoch)
}

pub fn cancel_check_now() -> impl Fn() -> bool {
    cancel_check(current_generation())
}

/// Whether ⏹ was pressed at all, whatever the generation.
pub fn cancelled() -> bool {
    ANY_STOPPED.load(Ordering::SeqCst)
}

/// Called once a stopped run has unwound, so no later run inherits the stop.
pub fn clear() {
    ANY_STOPPED.store(false, Ordering::SeqCst);
}

static HOLDING: AtomicU64 = AtomicU64::new(0);

pub fn leg_started() {
    HOLDING.fetch_add(1, Ordering::SeqCst);
}

pub fn leg_finished() {
    HOLDING.fetch_sub(1, Ordering::SeqCst);
}

pub fn legs_outstanding() -> u64 {
    HOLDING.load(Ordering::SeqCst)
}

/// Wait out the legs in flight, or until ⏹ lands: an HTTP leg can only be abandoned (S4).
pub fn await_stop(budget: Duration) -> StoppedLegs {
    if !ANY_STOPPED.load(Ordering::SeqCst) || budget.is_zero() {
        return StoppedLegs {
            waited: false,
            legs: legs_outstanding(),
        };
    }
    let started = std::time::Instant::now();
    loop {
        let left = budget.saturating_sub(started.elapsed());
        if legs_outstanding() == 0 || !ANY_STOPPED.load(Ordering::SeqCst) || left.is_zero() {
            return StoppedLegs {
                waited: true,
                legs: legs_outstanding(),
            };
        }
        std::thread::sleep(POLL.min(left));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoppedLegs {
    /// False when there was nothing to wait for.
    pub waited: bool,
    pub legs: u64,
}

/// Give the legs on the wire `budget` to be abandoned, then log and return how many are dropped.
pub fn report_abandoned(budget: Duration) -> u64 {
    let dropped = crate::settings_probe::drain_unload(budget);
    if dropped.legs > 0 {
        crate::ui::window::log_line(&format!(
            ">>> stop: {legs} server call(s) still in flight, abandoned",
            legs = dropped.legs
        ));
    }
    dropped.legs
}
