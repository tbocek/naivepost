//! §05-cut#8 (`⌦ refuses`) — `spec/05-cut.md` §8's first bullet, the ⌦ half.

use crate::cut::Seg;
use crate::cut_hear;

/// §05-cut#8: ⌦ removes scenes, so it refuses a lane's seconds.
pub fn drops_footage(base: &str) -> String {
    format!("\u{2326} drops footage \u{2014} the selection is {base}'s sound")
}

/// §05-cut#8: the scene ⌦ would take at `t`; `None` is a removed second, where ⌦ refuses.
pub fn scene_under(segs: &[Seg], t: f64) -> Option<&Seg> {
    let index = cut_hear::scene_at(segs, t)?;
    segs.get(index)
}
