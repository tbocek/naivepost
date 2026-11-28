//! 05-cut §1's name plate, one more line: "sound: ‹recording›" on a video row that carries another recording's sound
//! (04 F1.15), so the link set on Prepare is seen on Cut.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

thread_local! {
    /// Read at most once in [`FRESH`]: plates paint on every draw, and a draw reads no file.
    static CARRIED: std::cell::RefCell<Option<(Instant, BTreeMap<String, String>)>> =
        const { std::cell::RefCell::new(None) };
}

const FRESH: Duration = Duration::from_secs(2);

/// `None` when it plays its own, or with no window, project or anything lent.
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
    if !(0..project.sources.len())
        .any(|index| !crate::sources::heard_by(&project, index).is_empty())
    {
        return BTreeMap::new();
    }
    let Ok(tree) = crate::layout::Tree::new(crate::startup::open_dir()) else {
        return BTreeMap::new();
    };
    crate::sync_sound::carried_names(
        &std::fs::read_to_string(crate::sync_sound::carried_path(&tree)).unwrap_or_default(),
    )
}
