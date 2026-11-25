//! §07-narrate#1-screen, number **2**: the Narrate page's preview picture.

use adw::prelude::*;
use gtk4 as gtk;

use crate::ui::cut_preview_frame::{self as picture, Frame};
use crate::ui::narrate_frame_wheel::picture_of;
use crate::ui::narrate_page_state::{NarratePage, PAGE as NARRATE_PAGE};

/// Called from the page's `wire`, once.
pub fn install_draw(window: &adw::ApplicationWindow) {
    let Some(area) = picture_of(window) else {
        return;
    };
    area.set_draw_func(move |_area, cr, width, height| {
        paint(cr, width.max(1) as f64, height.max(1) as f64);
    });
}

/// From `refresh`, and from the 100 ms tick so the frame walks with ▶.
pub fn repaint(window: &adw::ApplicationWindow) {
    show_frame(window);
    if let Some(area) = picture_of(window) {
        area.queue_draw();
    }
}

/// Two kinds, not one `Option` doing both: "the player's frames" and "no still found" must not read alike.
#[derive(Clone, PartialEq)]
pub(crate) enum Shown {
    Player,
    Still(std::path::PathBuf),
}

const RECHECK_MS: u64 = 100;

/// The built-in player's own frames while it is the preview's picture, else the still Prepare extracted for the
/// cut's recording at the page's second; nothing extracted leaves the dark plate.
fn show_frame(window: &adw::ApplicationWindow) {
    let Some(video) = video_of(window) else {
        return;
    };
    if crate::narrate_preview_leg::picture_built_in() {
        if NARRATE_PAGE.with(|NarratePage { shown, .. }| *shown.borrow() == Some(Shown::Player)) {
            return;
        }
        if let Some(paintable) = crate::play_built_in::paintable()
            .and_then(|object| object.downcast::<gtk::gdk::Paintable>().ok())
        {
            video.set_paintable(Some(&paintable));
            NARRATE_PAGE
                .with(|NarratePage { shown, .. }| *shown.borrow_mut() = Some(Shown::Player));
        }
        return;
    }
    // The Cut page's caches: a worker lists and decodes, the picture up stays up, a recheck picks the answer up.
    let Some(still) = still_at(crate::ui::narrate_page::read_state().session) else {
        recheck(window);
        return;
    };
    // No frame for this second: nothing held, so the next look tries again.
    let Some(path) = still else {
        video.set_paintable(None::<&gtk::gdk::Paintable>);
        NARRATE_PAGE.with(|NarratePage { shown, .. }| *shown.borrow_mut() = None);
        return;
    };
    let wanted = Shown::Still(path.clone());
    if NARRATE_PAGE.with(|NarratePage { shown, .. }| shown.borrow().as_ref() == Some(&wanted)) {
        return;
    }
    let texture = match crate::ui::cut_picture_cache::picture(&path) {
        crate::ui::cut_picture_cache::Decoded::Ready(held) => Some(held.texture),
        crate::ui::cut_picture_cache::Decoded::Missing => None,
        crate::ui::cut_picture_cache::Decoded::Coming => {
            recheck(window);
            return;
        }
    };
    video.set_paintable(texture.as_ref());
    NARRATE_PAGE.with(|NarratePage { shown, .. }| *shown.borrow_mut() = Some(wanted));
}

/// For a worker's answer that landed: the page's own repaint, on the window the page lives in.
pub fn repaint_landed() {
    if let Some(window) = crate::ui::window::built_window() {
        repaint(&window);
    }
}

fn recheck(window: &adw::ApplicationWindow) {
    if NARRATE_PAGE.with(|NarratePage { recheck: set, .. }| set.replace(true)) {
        return;
    }
    let window = window.clone();
    glib::timeout_add_local_once(std::time::Duration::from_millis(RECHECK_MS), move || {
        NARRATE_PAGE.with(|NarratePage { recheck: set, .. }| set.set(false));
        show_frame(&window);
    });
}

/// `Some(None)` when Prepare left no frame there, `None` while a worker still lists the recording's frames.
fn still_at(at: f64) -> Option<Option<std::path::PathBuf>> {
    let Some(tree) = crate::ui::window::narrate_session_tree() else {
        return Some(None);
    };
    let Some((base, local)) = crate::narrate_preview_media::shown_at(&current_cut(), at) else {
        return Some(None);
    };
    let paths = crate::ui::cut_picture_cache::frames_or_coming(&tree, &base)?;
    let zero = crate::ui::cut_tracks::first_second(&paths);
    Some(crate::ui::cut_tracks::frame_near(&paths, zero + local))
}

fn video_of(window: &adw::ApplicationWindow) -> Option<gtk::Picture> {
    let content = window.content()?;
    crate::ui::window::find_widget_by_name(&content, "narrate-video")?
        .downcast()
        .ok()
}

/// The page's second, its own cut, and no held effect (§A.3: "No effect editing here").
fn frame_of(fit: (f64, f64)) -> Frame {
    let state = crate::ui::narrate_page::read_state();
    let cut = current_cut();
    Frame {
        cut,
        t: state.session,
        held: None,
        drawing_box: false,
        box_px: None,
        playing: state.playing,
        // No zoom is armed on this page, so the camera stays up.
        camera_down: false,
        fit,
    }
}

/// The session's `cut.json`, not the Cut page's in-progress review cut.
fn current_cut() -> crate::cut::Cut {
    crate::ui::window::narrate_session_tree()
        .map(|tree| crate::cut::load(&tree).unwrap_or_default())
        .unwrap_or_default()
}

/// The shared painter: mask, the stop's still, and the burned overlays, as the Cut page's surface paints.
fn paint(cr: &cairo::Context, width: f64, height: f64) {
    let fit = picture::fit_size_of(width, height);
    let frame = frame_of(fit);
    let seen = picture::observe(&frame, None);
    // Only what the cut lays over the footage: the footage is `narrate-video` under this surface.
    picture::paint(cr, &frame, &seen);
}
