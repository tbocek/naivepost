//! 05-cut §1's name plate, one more line: "sound: ‹recording›" on a video row that carries a separate
//! recording's sound in place of its own (04 F1.15), so the link set on Prepare is seen on Cut.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

thread_local! {
    /// What each video carries, read at most once in [`FRESH`]: the plates are painted on every draw, and a draw
    /// reads no file.
    static CARRIED: std::cell::RefCell<Option<(Instant, BTreeMap<String, String>)>> =
        const { std::cell::RefCell::new(None) };
}

const FRESH: Duration = Duration::from_secs(2);

/// The recording(s) whose sound the video `base` carries, or `None` when it plays its own. No window, no
/// project or nothing lent answers `None`.
pub fn carried(base: &str) -> Option<String> {
    CARRIED.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.as_ref().is_none_or(|(read, _)| read.elapsed() > FRESH) {
            *slot = Some((Instant::now(), read()));
        }
        slot.as_ref()
            .and_then(|(_, names)| names.get(base).cloned())
    })
}

fn read() -> BTreeMap<String, String> {
    let Some(session) =
        WINDOW_PAGE.with(|WindowPage { session: slots, .. }| slots.borrow().last().cloned())
    else {
        return BTreeMap::new();
    };
    let Ok(project) = session.try_borrow() else {
        return BTreeMap::new();
    };
    if !project.sources.iter().any(|source| source.sound_off) {
        return BTreeMap::new();
    }
    let Ok(tree) = crate::layout::Tree::new(crate::startup::open_dir()) else {
        return BTreeMap::new();
    };
    let listed =
        std::fs::read_to_string(crate::sync_sound::same_sound_path(&tree)).unwrap_or_default();
    crate::sync_sound::carried_names(&listed, &project.sources)
}
