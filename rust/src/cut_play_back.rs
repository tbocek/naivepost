//! The signal door the Narrate preview's player processes are stopped through.

pub(crate) fn signal(pid: u32, signal: i32) {
    // SAFETY: `kill` on an integer pid cannot corrupt memory; every pid here came from `spawn_piped`.
    unsafe { libc::kill(pid as i32, signal) };
}
