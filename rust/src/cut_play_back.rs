//! F2.2 S5's rate rule and the signal door the Narrate preview's player processes are stopped through.
//!
//! (Removed 2026-11-19: the cut preview's own player processes, the one playing and the spare, for a named player
//! program; ▶✂ plays only through the built-in player, [`crate::play_built_in`].)

/// Send `signal` to a pid.
pub(crate) fn signal(pid: u32, signal: i32) {
    // SAFETY: `kill` on an integer pid cannot corrupt memory; every pid here came from `spawn_piped`, so
    // the only processes ever signalled are ones the app started in this user's session.
    unsafe { libc::kill(pid as i32, signal) };
}

/// S5, "speed effects at their flat rate", handed to the player.
pub const RATE_SEEK_GAP_MS: u64 = 250;

/// What a rate change asks of the player: re-cue now, or leave the rate alone and let a later tick ask again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateSeek {
    /// Too soon after the last one: the rate goes back and nothing is re-cued.
    Hold,
    /// At or past the gap: the re-cue may happen, and its moment is the one to remember.
    Seek,
}

/// §D's `rateSeekGap`: the plain answer, asked of elapsed time rather than of a clock, so a test needs neither.
pub fn rate_seek_action(changed: bool, since_last_ms: Option<u64>) -> RateSeek {
    if !changed {
        return RateSeek::Hold;
    }
    match since_last_ms {
        // No seek has happened yet on this player: the first one is never too soon.
        None => RateSeek::Seek,
        Some(elapsed) if elapsed >= RATE_SEEK_GAP_MS => RateSeek::Seek,
        Some(_) => RateSeek::Hold,
    }
}
