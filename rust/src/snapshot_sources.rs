//! The `03-sources` screen: §4's source list staged into the live session and repainted by the page's own
//! painter. Two files are real, since §4's ⚠ and track button read the file.

use std::path::{Path, PathBuf};
use std::process::Command;

use adw::prelude::*;
use gtk4 as gtk;

use crate::project::{Project, Source};
use crate::ui;

/// Newest first in `clock::name_stamp`'s shape; the last two are off-pattern so the ⚠ and the audio row show.
const DAY: &str = "2026-09-16";

/// Slot 1 on the newest, slot 2 on one later take (§4's auto-fill start); `tracks` is 0-based.
fn camera_rows() -> Vec<Source> {
    [
        ("18-43-01", true, 1),
        ("18-39-36", false, 0),
        ("18-38-33", false, 0),
        ("18-37-22", false, 2),
        ("18-33-56", false, 0),
    ]
    .into_iter()
    .map(|(stamp, footage, narrator)| Source {
        path: format!("project:sources/{DAY} {stamp}.mkv"),
        footage,
        narrator,
        sepvoice: false,
        tracks: vec![0],
        sound_off: false,
        sound_from: Vec::new(),
        group: String::new(),
        clip: false,
    })
    .collect()
}

/// §4's track menu needs ≥ 2 audio streams in the file; no timestamp, so the row also carries the ⚠.
pub const TWO_STREAM_NAME: &str = "mix-cam-mic.mkv";

fn stage_dir() -> PathBuf {
    let root = std::env::current_dir().unwrap_or_default();
    let project = crate::startup::session_dir(&root);
    crate::layout::resolve(&root, &project, "project:sources/stage.mkv")
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or(root)
}

/// Two one-second sine streams; without ffmpeg the row is lost rather than showing an unmeasured badge.
pub fn write_two_stream(path: &Path) -> bool {
    let started = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=880:duration=1",
            "-map",
            "0:a",
            "-map",
            "1:a",
            "-c:a",
            "pcm_s16le",
        ])
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    matches!(started, Ok(status) if status.success()) && path.is_file()
}

pub fn staged() -> Project {
    let mut sources = camera_rows();
    if write_two_stream(&stage_dir().join(TWO_STREAM_NAME)) {
        sources.push(Source {
            path: format!("project:sources/{TWO_STREAM_NAME}"),
            footage: true,
            narrator: 1,
            sepvoice: false,
            // Both streams ticked: one of two would hear half its own audio.
            tracks: vec![0, 1],
            sound_off: false,
            sound_from: Vec::new(),
            group: String::new(),
            clip: false,
        });
    }
    sources.push(Source {
        path: "project:sources/mic-lav.wav".to_string(),
        footage: false,
        narrator: 1,
        sepvoice: true,
        tracks: vec![0],
        sound_off: false,
        sound_from: Vec::new(),
        group: String::new(),
        clip: false,
    });
    Project {
        sources,
        ..Default::default()
    }
}

pub fn stage(window: &adw::ApplicationWindow) -> usize {
    let staged = staged();
    let session = ui::session_handle();
    *session.borrow_mut() = staged;
    if !ui::source_rows_refresh::redraw(window) {
        println!("snapshot: 03-sources found no sources-list to redraw");
    }
    ui::source_rows_refresh::drawn_rows(window)
}

/// Never grows the window for the rows: xvfb keeps whatever height content asked, so §1's 900 px would not
/// come back. Rows below the fold scroll.
pub fn stage_for_shot(window: &adw::ApplicationWindow) -> usize {
    let rows = stage(window);
    crate::snapshot_face::pump_context(8);
    window.set_size_request(crate::shell::WINDOW_MIN_W, crate::shell::WINDOW_MIN_H);
    window.set_default_size(crate::shell::WINDOW_MIN_W, crate::shell::WINDOW_MIN_H);
    crate::snapshot_face::pump_context(8);
    if let Some(divider) =
        ui::find_source_widget(window, "main-divider").and_then(|w| w.downcast::<gtk::Paned>().ok())
    {
        crate::ui::window_divider::rest_split(&divider);
    }
    crate::snapshot_face::pump_context(8);
    rows
}

/// §4's subject is the left column (rows and frame controls), which `spec/img/03-sources.png` crops.
pub fn write_column_png(window: &adw::ApplicationWindow, out: &Path) -> Result<(), String> {
    let column = ui::find_source_widget(window, "prepare-left")
        .ok_or("the Prepare page drew no prepare-left")?;
    // Painted in place, no reparenting; only the colours differ (the crop is light, the window shot dark).
    column.add_css_class("prepare-left-shot");
    let theme = gtk::CssProvider::new();
    theme.load_from_string(
        "window { background-color: #fafafa; }\n\
         .prepare-left, .prepare-left-shot, .prepare-left-shot label\n\
         { background-color: #fafafa; color: #1a1a1a; }\n\
         .prepare-left-shot button { color: #1a1a1a; }\n",
    );
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &theme,
            gtk::STYLE_PROVIDER_PRIORITY_USER,
        );
    }
    crate::snapshot_face::pump_context(32);
    let result = crate::snapshot_face::write_png(&column, out);
    column.remove_css_class("prepare-left-shot");
    result
}
