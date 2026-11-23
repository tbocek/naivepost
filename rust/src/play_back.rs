//! F2.1's media leg: the doors the rest of the app asks ▶'s player through ([`running`], [`halt`], [`set_volume`]).
//!
//! The footage plays only through the built-in player ([`crate::play_built_in`]: a `playbin` into the preview's own
//! picture); these doors route to it. (Removed 2026-11-19: a named player program, `NAIVEPOST_PLAYER`, playing the
//! footage in a process of its own, with its `--volume` re-cues.)

/// Is ▶'s player playing?
pub fn running() -> bool {
    crate::play_built_in::playing()
}

/// Pause the player on its frame. Answers whether it was playing.
pub fn halt() -> bool {
    crate::play_built_in::pause()
}

/// Ask the footage to play at `gain`: playbin's live volume property, muted and levelled by property, never by
/// stopping. Answers whether a pipeline was there to ask.
pub fn set_volume(gain: f64) -> bool {
    crate::play_built_in::set_volume(gain)
}
