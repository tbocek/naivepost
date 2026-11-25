//! §05-cut#7-rules — the Cut page's standing rules, `spec/05-cut.md` §7 and `spec/inventory/cut.md` §J.

use crate::cut_line::Held;

/// §7, §J rule 3: picking something up replaces what was held, so no two things wait for one drag.
pub fn pick_up(next: Held) -> Option<Held> {
    Some(next)
}

/// §7: picking up is not an edit, so it earns no undo step.
pub fn picking_up_edits(moved: bool) -> bool {
    moved
}
