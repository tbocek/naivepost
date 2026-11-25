//! §05-cut#1-screen badge 1 — the preview's picture (cut.md §A: "GtkPicture contain-fit, min height 160").

use adw::prelude::*;
use gtk4 as gtk;

use crate::layout;
use crate::timeline;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};
use crate::ui::{self, cut_tracks};

/// §A: the picture never shrinks below this.
pub const PICTURE_MIN_HEIGHT: i32 = 160;

pub const CLICK_TIP: &str = "click toggles play";

pub fn build() -> gtk::Button {
    let picture = gtk::Picture::new();
    picture.set_widget_name("preview-picture");
    // Contain-fit (§A): a 16:9 frame letterboxes instead of squashing.
    picture.set_content_fit(gtk::ContentFit::Contain);
    picture.set_size_request(-1, PICTURE_MIN_HEIGHT);
    picture.set_can_shrink(true);
    // Fills whatever the paned gives the panel and contain-fits inside it, rather than drawing at its minimum.
    picture.set_hexpand(true);
    picture.set_vexpand(true);

    let button = gtk::Button::new();
    button.set_widget_name("preview-picture-button");
    button.add_css_class("video-plate");
    button.set_tooltip_text(Some(CLICK_TIP));
    button.set_hexpand(true);
    button.set_vexpand(true);
    button.set_child(Some(&picture));
    button
}

fn picture(window: &adw::ApplicationWindow) -> Option<gtk::Picture> {
    find(window.content()?.upcast_ref(), "preview-picture")?
        .downcast()
        .ok()
}

fn find(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if root.widget_name() == name {
        return Some(root.clone());
    }
    for child in root.observe_children().iter::<glib::Object>() {
        let Ok(child) = child else { continue };
        let Ok(widget) = child.downcast::<gtk::Widget>() else {
            continue;
        };
        if let Some(found) = find(&widget, name) {
            return Some(found);
        }
    }
    None
}

/// One extracted frame on the panel; a line move never waits on a decode.
pub fn show_frame(window: &adw::ApplicationWindow, path: Option<&std::path::Path>) -> bool {
    let Some(picture) = picture(window) else {
        return false;
    };
    let shown = match path {
        Some(file) => match crate::ui::cut_picture_cache::picture(file) {
            crate::ui::cut_picture_cache::Decoded::Ready(held) => Some(held.texture),
            crate::ui::cut_picture_cache::Decoded::Coming => {
                owe_picture(&picture);
                return true;
            }
            crate::ui::cut_picture_cache::Decoded::Missing => None,
        },
        None => None,
    };
    CUT_PAGE.with(
        |CutPage {
             picture_owed: owed, ..
         }| owed.borrow_mut().take(),
    );
    match shown {
        Some(texture) => {
            picture.set_paintable(Some(&texture));
            CUT_PAGE.with(
                |CutPage {
                     frame_shown: slot, ..
                 }| *slot.borrow_mut() = path.map(|p| p.to_path_buf()),
            );
            true
        }
        None => {
            picture.set_paintable(None::<&gtk::gdk::Paintable>);
            CUT_PAGE.with(
                |CutPage {
                     frame_shown: slot, ..
                 }| *slot.borrow_mut() = None,
            );
            false
        }
    }
}

fn owe_picture(picture: &gtk::Picture) {
    CUT_PAGE.with(
        |CutPage {
             picture_owed: owed, ..
         }| {
            let mut owed = owed.borrow_mut();
            if owed.is_none() {
                *owed = Some(crate::ui::settle::owe("the Cut preview's picture", picture));
            }
        },
    );
}

pub fn repaint_landed() {
    let Some(window) = crate::ui::window::built_window() else {
        return;
    };
    if video_shown() {
        return;
    }
    refresh(&window);
}

pub fn frame_shown() -> Option<std::path::PathBuf> {
    CUT_PAGE.with(
        |CutPage {
             frame_shown: slot, ..
         }| slot.borrow().clone(),
    )
}

pub fn preview_recording_base() -> Option<String> {
    CUT_PAGE.with(
        |CutPage {
             preview_base: slot, ..
         }| slot.borrow().clone(),
    )
}

pub fn set_preview_camera_base(base: &str) {
    CUT_PAGE.with(
        |CutPage {
             preview_base: slot, ..
         }| *slot.borrow_mut() = Some(base.to_string()),
    );
}

pub fn preview_asked_for_test() -> Option<(String, f64)> {
    CUT_PAGE.with(
        |CutPage {
             preview_asked: slot,
             ..
         }| slot.borrow().clone(),
    )
}

pub fn refresh(window: &adw::ApplicationWindow) -> bool {
    // F2.12 S7 first: a line standing on a card shows the card's rendered frame.
    if let Some((frame, held)) = crate::ui::cut_card_preview::card_frame(
        &ui::window::newest_review_cut(),
        // The FRAME's second, not the clock's: on a stop it keeps the stop's first frame (§F3.3 S4).
        crate::cut_speed_play::picture_second(
            &ui::window::newest_review_cut().fx,
            ui::line_position().t,
        ),
    ) {
        // Said while the card is up: everywhere else on this page the picture moves when the clock does.
        if let (Some(line), Some(status)) = (held, ui::find_status(window.upcast_ref())) {
            status.set_text(&line);
        }
        release_video();
        if frame.as_os_str().is_empty() {
            return true;
        }
        return show_frame(window, Some(&frame));
    }
    if video_shown() && crate::ui::cut_record_play::follow_in_video(window, ui::line_position().t) {
        return true;
    }
    release_video();
    let colouring = crate::ui::cut_cameras::row_spans(&ui::window::newest_review_cut());
    let recordings = if colouring.is_empty() {
        ui::page_recordings()
    } else {
        colouring
    };
    if recordings.is_empty() {
        return show_frame(window, None);
    }
    // The preview's row is a ROW of the colouring, holding every file one camera filmed in turn.
    let row = ui::preview_row();
    let t = crate::cut_speed_play::picture_second(
        &ui::window::newest_review_cut().fx,
        ui::line_position().t,
    );
    // A snapshot names its session (`snapshot.rs`): its folder is a fixture, not a working copy.
    let named = preview_recording_base();
    let chosen: Option<&timeline::Recording> = match named {
        Some(base) => recordings.iter().find(|recording| recording.base == base),
        None => recording_at(&recordings, row, t),
    };
    let Some(recording) = chosen else {
        return show_frame(window, None);
    };
    let base = recording.base.clone();
    let Some(tree) = session_tree() else {
        return show_frame(window, None);
    };
    // Frames carry the FILE's own stamps, so the session second is converted first: under a stop the held frame's,
    // moved by a picture-moving shift (F3.13), as the playing preview does.
    let shown = crate::cut_speed_play::picture_second(
        &ui::window::newest_review_cut().fx,
        ui::line_position().t,
    );
    let at = timeline::local_at(
        shown,
        recording.start,
        0.0,
        timeline::shift_of(&ui::window::newest_review_cut(), &base),
    ) + picture_lead(shown);
    CUT_PAGE.with(
        |CutPage {
             preview_asked: slot,
             ..
         }| *slot.borrow_mut() = Some((base.clone(), at)),
    );
    let Some(paths) = crate::ui::cut_picture_cache::frames_or_coming(&tree, &base) else {
        if let Some(picture) = picture(window) {
            owe_picture(&picture);
        }
        return true;
    };
    // Named on the file's clock (`frames::frame_file(start, at)`); every folder's first frame is second 0.
    let zero = paths
        .first()
        .and_then(|path| path.file_name())
        .and_then(|name| name.to_str())
        .and_then(crate::clock::read_frame)
        .unwrap_or(0.0);
    let found = cut_tracks::frame_near(&paths, zero + at);
    let agreed =
        crate::effect_overlap::source_frame(first_footage_shape(), shown_shape(found.as_deref()));
    note_plate_shape(agreed);
    // §8 `unrenderable still`: when no frame is found under a stop, the preview owes that sentence.
    crate::ui::cut_stop_frame::say_missing_still(
        window,
        &ui::window::newest_review_cut().fx,
        ui::line_position().t,
        found.is_some(),
    );
    show_frame(window, found.as_deref())
}

pub fn show_video(window: &adw::ApplicationWindow) {
    let (Some(picture), Some(paintable)) = (picture(window), crate::play_built_in::paintable())
    else {
        return;
    };
    if let Ok(paintable) = paintable.downcast::<gtk::gdk::Paintable>() {
        picture.set_paintable(Some(&paintable));
        CUT_PAGE.with(
            |CutPage {
                 video_shown: cell, ..
             }| cell.set(true),
        );
    }
}

pub fn video_shown() -> bool {
    CUT_PAGE.with(
        |CutPage {
             video_shown: cell, ..
         }| cell.get(),
    )
}

fn release_video() {
    if CUT_PAGE.with(
        |CutPage {
             video_shown: cell, ..
         }| cell.replace(false),
    ) {
        crate::play_built_in::stop();
    }
}

/// On the preview's row, as [`refresh`] chooses it, and that second on the recording's own clock.
pub fn picture_source(t: f64) -> Option<(timeline::Recording, f64)> {
    let cut_ = ui::window::newest_review_cut();
    let colouring = crate::ui::cut_cameras::row_spans(&cut_);
    let recordings = if colouring.is_empty() {
        ui::page_recordings()
    } else {
        colouring
    };
    let recording = recording_at(&recordings, ui::preview_row(), t)?.clone();
    let local = timeline::local_at(
        t,
        recording.start,
        0.0,
        timeline::shift_of(&cut_, &recording.base),
    );
    Some((recording, local))
}

/// F3.13: how far the camera picture is read ahead of the session clock at `t` (a picture-moving shift).
pub fn picture_lead(t: f64) -> f64 {
    let cut_ = ui::window::newest_review_cut();
    crate::fx_audio_shift::lead_at(&cut_.segs, &cut_.fx, ui::preview_row() as i32, t)
}

/// [`picture_source`] moved on by [`picture_lead`] (never before the file's first second), and that lead.
pub fn shown_source(t: f64) -> Option<(timeline::Recording, f64, f64)> {
    let (recording, local) = picture_source(t)?;
    let lead = picture_lead(t);
    Some((recording, (local + lead).max(0.0), lead))
}

pub fn recording_at(
    recordings: &[timeline::Recording],
    row: usize,
    t: f64,
) -> Option<&timeline::Recording> {
    timeline::recording_on_row(recordings, &ui::window::newest_review_cut(), row, t)
}

fn session_tree() -> Option<layout::Tree> {
    if let Some(dir) = snapshot_tree() {
        return layout::Tree::new(&dir).ok();
    }
    let dir = ui::line_root()?;
    layout::Tree::new(&dir).ok()
}

fn snapshot_tree() -> Option<std::path::PathBuf> {
    CUT_PAGE.with(
        |CutPage {
             snapshot_dir: slot, ..
         }| slot.borrow().clone(),
    )
}

pub fn set_snapshot_dir(dir: &std::path::Path) {
    CUT_PAGE.with(
        |CutPage {
             snapshot_dir: slot, ..
         }| *slot.borrow_mut() = Some(dir.to_path_buf()),
    );
}

pub fn snapshot_frame_tree() -> Option<layout::Tree> {
    snapshot_tree().and_then(|dir| {
        layout::Tree::new(&dir)
            .ok()
            .or_else(|| layout::Tree::new(crate::startup::session_dir(&dir)).ok())
    })
}
pub fn note_line_moved(window: &adw::ApplicationWindow, at: f64) {
    ui::set_line_position(window, crate::cut_line::LinePos { t: at });
    refresh(window);
}

fn shown_shape(path: Option<&std::path::Path>) -> Option<(i32, i32)> {
    let path = path?;
    if let Some(shape) = crate::ui::cut_picture_cache::held_shape(path) {
        return Some(shape);
    }
    if let Some(shape) = CUT_PAGE.with(|CutPage { shapes, .. }| shapes.borrow().get(path).copied())
    {
        return shape;
    }
    let shape = gtk::gdk_pixbuf::Pixbuf::file_info(path)
        .map(|(_, w, h)| (w, h))
        .filter(|(w, h)| *w > 0 && *h > 0);
    CUT_PAGE.with(|CutPage { shapes, .. }| shapes.borrow_mut().insert(path.to_path_buf(), shape));
    shape
}

fn first_footage_shape() -> Option<(i32, i32)> {
    let recordings = ui::page_recordings();
    let first = recordings.first()?;
    let tree = session_tree()?;
    shown_shape(
        crate::ui::cut_picture_cache::frames_of(&tree, &first.base)
            .first()
            .map(|path| path.as_path()),
    )
}

/// §9: the plate and every overlay on it are fitted to this.
pub fn plate_shape() -> (i32, i32) {
    CUT_PAGE
        .with(
            |CutPage {
                 plate_shape: slot, ..
             }| *slot.borrow(),
        )
        .unwrap_or(FALLBACK_SHAPE)
}

const FALLBACK_SHAPE: (i32, i32) = (
    crate::ui::window::PREVIEW_PANEL_W as i32,
    crate::ui::window::PREVIEW_PANEL_H as i32,
);

/// For a caller that knows the plate's shape from a file (`snapshot_preview`), so the fractions mean one px box.
pub fn note_plate_shape(shape: (i32, i32)) {
    CUT_PAGE.with(
        |CutPage {
             plate_shape: slot, ..
         }| *slot.borrow_mut() = Some(shape),
    );
}

pub fn wire_click(window: &adw::ApplicationWindow) {
    crate::ui::cut_picture_cache::on_landed(repaint_landed);
    let Some(root) = window.content() else { return };
    let Some(button) = find(root.upcast_ref(), "preview-picture-button")
        .and_then(|widget| widget.downcast::<gtk::Button>().ok())
    else {
        return;
    };
    let win = window.clone();
    button.connect_clicked(move |_| {
        let runs = timeline::filmed_runs(&ui::page_recordings())
            .iter()
            .map(|(start, end)| (*start, *end))
            .collect::<Vec<_>>();
        let _said = ui::press_play_recording(&win, &runs);
        refresh(&win);
    });
}
