//! §07-narrate#1-screen (**Preview**): the wheel that steps a frame while the picture is paused; the rule is
//! [`crate::narrate_frame`]'s.

use adw::prelude::*;
use gtk4 as gtk;

use crate::narrate_frame::{self, DEFAULT_FPS};

/// Called once from the page's `wire`, after `set_content`.
pub fn install(window: &adw::ApplicationWindow) {
    let Some(picture) = picture_of(window) else {
        return;
    };
    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    wheel.set_name(Some("wheel-narrate-picture"));
    let win = window.clone();
    wheel.connect_scroll(move |_ctrl, _dx, dy| {
        match step_paused(&win, dy) {
            Some(_stepped) => glib::Propagation::Stop,
            // Playing (the players own the clock) or no cut: the notch is left unclaimed.
            None => glib::Propagation::Proceed,
        }
    });
    picture.add_controller(wheel);
}

/// One notch while paused: the second the picture should show, or `None` when the notch is not ours.
pub fn step_paused(window: &adw::ApplicationWindow, dy: f64) -> Option<f64> {
    let state = crate::ui::narrate_page::read_state();
    if state.playing || dy == 0.0 {
        return None;
    }
    let stepped = narrate_frame::step(
        state.session,
        state.length,
        narrate_frame::frame_seconds(DEFAULT_FPS),
        // Positive dy walks forward, as the Cut page's transport reads the gesture.
        dy > 0.0,
    )?;
    let state = crate::ui::narrate_page::read_state();
    crate::ui::narrate_page::mutate(|s| s.session = stepped);
    // The still has to be the new frame: the transport's seek cues a frozen picture when nothing plays.
    crate::ui::narrate_page::seek_preview(window, stepped, Some(&state.segs), dy > 0.0);
    crate::ui::narrate_picture::repaint(window);
    Some(stepped)
}

/// The same lookup the painter's `install_draw` uses, so the wheel and the ink are on one widget.
pub(crate) fn picture_of(window: &adw::ApplicationWindow) -> Option<gtk::DrawingArea> {
    let content = window.content()?;
    crate::ui::window::find_widget_by_name(&content, "narrate-picture")?
        .downcast()
        .ok()
}
