//! F2.1's media leg: the doors to ▶'s player, routed to the built-in one ([`crate::play_built_in`]).

pub fn running() -> bool {
    crate::play_built_in::playing()
}

/// Pause the player on its frame. Answers whether it was playing.
pub fn halt() -> bool {
    crate::play_built_in::pause()
}

/// Muted and levelled by playbin's volume property, never by stopping; answers whether a pipeline was there.
pub fn set_volume(gain: f64) -> bool {
    crate::play_built_in::set_volume(gain)
}
