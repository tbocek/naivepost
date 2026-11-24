//! §05-cut#8 (`⌦ refuses`) — `spec/05-cut.md` §8's first bullet, the ⌦ half.

use crate::cut::Seg;
use crate::cut_hear;

/// §05-cut#8 (`⌦ refuses "⌦ drops footage — the selection is <base>'s sound"`): a lane's seconds are not the
/// pictures' seconds, and a verb that removes scenes cannot be pointed at a sound. The copy and insert verbs
/// aim at sound happily; dropping is not one of them.
pub fn drops_footage(base: &str) -> String {
    format!("\u{2326} drops footage \u{2014} the selection is {base}'s sound")
}

/// §05-cut#8: the scene ⌦ would take at `t` — the [`crate::cut_hear::scene_at`] index read back as the scene
/// itself, so a caller holding the list hands [`refuses`] the thing it asks for. `None` is a second the cut
/// removed, which is exactly the answer that makes ⌦ refuse.
pub fn scene_under(segs: &[Seg], t: f64) -> Option<&Seg> {
    let index = cut_hear::scene_at(segs, t)?;
    segs.get(index)
}
