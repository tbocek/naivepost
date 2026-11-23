//! The signal door the Narrate preview's player processes are stopped through.
//!
//! (Removed 2026-11-19: the cut preview's own player processes, the one playing and the spare, for a named player
//! program; ▶✂ plays only through the built-in player, [`crate::play_built_in`].)

/// Send `signal` to a pid.
pub(crate) fn signal(pid: u32, signal: i32) {
    // SAFETY: `kill` on an integer pid cannot corrupt memory; every pid here came from `spawn_piped`, so
    // the only processes ever signalled are ones the app started in this user's session.
    unsafe { libc::kill(pid as i32, signal) };
}
