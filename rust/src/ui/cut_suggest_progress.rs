//! §F2.14 S2b "Streaming progress counts segments", painted on the run bar from
//! [`crate::ui::cut_suggest_watch::Live::report`].

use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::cut_suggest_watch::Progress;

pub(crate) type Paint = fn(&adw::ApplicationWindow, &Progress);

pub fn install(paint: Paint) {
    CUT_PAGE.with(|CutPage { paint: slot, .. }| slot.set(Some(paint)));
}

/// With no window or door the reading is dropped.
pub fn watch(progress: &Progress) {
    if crate::ui::background::on_worker() {
        let reading = progress.clone();
        crate::ui::background::on_window_thread(move || watch(&reading));
        return;
    }
    let Some(window) = crate::ui::window::built_window() else {
        return;
    };
    if let Some(paint) = CUT_PAGE.with(|CutPage { paint: slot, .. }| slot.get()) {
        paint(&window, progress);
    }
    CUT_PAGE.with(|CutPage { said: held, .. }| held.borrow_mut().push(progress.clone()));
}

pub fn painted_for_test() -> Vec<Progress> {
    CUT_PAGE.with(|CutPage { said: held, .. }| held.borrow().clone())
}

pub fn clear_painted_for_test() {
    CUT_PAGE.with(|CutPage { said: held, .. }| held.borrow_mut().clear());
}
