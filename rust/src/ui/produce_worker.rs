//! §03-shell §1 for the Produce page: its run (F5.1) and its six presses (F5.7) walk on a worker. What a walk
//! reads off the page is taken on the window thread ([`Carried`]) and loaded again on the worker's thread.

use crate::produce_translate::SpawnSlot;
use crate::ui::produce_page::ProduceState;
use crate::ui::produce_page_state::{ProducePage, PAGE};

pub(crate) struct Carried {
    state: ProduceState,
    spawn: Option<SpawnSlot>,
}

impl Carried {
    /// On the window thread: the page's state and the scripted seams a test loaded.
    pub(crate) fn take() -> Self {
        Carried {
            state: crate::ui::produce_page::read_state(),
            spawn: crate::produce_translate::spawn_for_test(),
        }
    }

    /// On the worker's thread, so every leg reads what the press found.
    pub(crate) fn load(self) {
        crate::ui::produce_page::set_state(self.state);
        if let Some(spawn) = self.spawn {
            crate::produce_translate::set_spawn_for_test(spawn);
        }
    }
}

pub fn busy() -> bool {
    PAGE.with(|page| page.busy.get())
}

/// `work` answers on the worker, `land` on the window thread; `button` greys while the walk runs. A press made
/// while another walks is ignored and answers `false`.
pub(crate) fn press<T: Send + 'static>(
    button: Option<gtk4::Button>,
    work: impl FnOnce() -> T + Send + 'static,
    land: impl FnOnce(T) + 'static,
) -> bool {
    use gtk4::prelude::*;
    if busy() {
        return false;
    }
    PAGE.with(|ProducePage { busy: flag, .. }| flag.set(true));
    if let Some(button) = button.as_ref() {
        button.set_sensitive(false);
    }
    let carried = Carried::take();
    crate::ui::background::run(
        "produce-press",
        move || {
            carried.load();
            work()
        },
        move |answer| {
            PAGE.with(|ProducePage { busy: flag, .. }| flag.set(false));
            if let Some(button) = button.as_ref() {
                button.set_sensitive(true);
            }
            land(answer);
        },
    );
    true
}
