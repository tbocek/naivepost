//! §05-cut#7-rules bullet 8 — `the page is rebuilt only when Prepare's output changed`.

use crate::layout;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};

pub fn fingerprint(tree: &layout::Tree) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(tree.session_tsv()).ok()?;
    let secs = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Some((meta.len(), secs))
}

/// True the first time, and again whenever the file's size or mtime moves or it disappears and returns.
pub fn output_changed(tree: &layout::Tree) -> bool {
    let now = fingerprint(tree);
    // One slot, not a map keyed by window: the page belongs to the newest window, as all of `window.rs`'s slots do.
    CUT_PAGE.with(|CutPage { seen, .. }| {
        let previous = *seen.borrow();
        *seen.borrow_mut() = Some(now);
        previous.is_none_or(|was| was != now)
    })
}

/// For a folder taken over wholesale (an open, a rescan), whose `session.tsv` might match the last one byte for byte.
pub fn forget() {
    CUT_PAGE.with(|CutPage { seen, .. }| *seen.borrow_mut() = None);
}
