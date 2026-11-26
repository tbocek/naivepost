//! The `05-insert` snapshot (F2.12): every mark is written by a real door, never by poking state;
//! one PNG records the page after the inserts with the last form open.

use std::path::Path;

use adw::prelude::*;
use gtk4 as gtk;

use crate::cut;
use crate::cut_cards;
use crate::cut_insert;
use crate::cut_line::LinePos;
use crate::cut_screen;
use crate::timeline::Recording;
use crate::ui;

fn tape() -> Vec<Recording> {
    vec![Recording {
        base: "session-tape".into(),
        start: 0.0,
        end: 120.0,
    }]
}

/// Two clips with a hole at 30–40, so spliced and over cards land differently.
fn seeded() -> cut::Cut {
    cut::Cut {
        segs: vec![
            cut::Seg {
                s: 0.0,
                e: 30.0,
                cam: 0,
                ..Default::default()
            },
            cut::Seg {
                s: 40.0,
                e: 110.0,
                cam: 0,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn seeded_cards(dir: &Path) {
    let assets = dir.join("assets");
    let _ = std::fs::create_dir_all(&assets);
    cut_insert::seed_cards(&assets, &cut_cards::seeds());
    for name in ["s.svg", "a.svg"] {
        assert!(
            assets.join(name).is_file(),
            "the built-in card {name} was not seeded into {}",
            assets.display()
        );
    }
}

fn card_path(dir: &Path, name: &str) -> std::path::PathBuf {
    dir.join("assets").join(name)
}

/// A video with an audio stream: §S4's tick needs sound, and ffprobe hears none in a stub of bytes.
fn sound_card(dir: &Path) -> std::path::PathBuf {
    let assets = dir.join("assets");
    let _ = std::fs::create_dir_all(&assets);
    let wav = assets.join("sting-src.wav");
    if crate::snapshot::write_silence_wav(&wav, 8000, 8000 * 3).is_err() {
        std::fs::write(&wav, b"staged silent sting").expect("a staged wav");
    }
    let path = assets.join("sting-card.mp4");
    if !path.is_file() {
        let _ = crate::subprocess::run(
            "ffmpeg",
            &[
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=black:s=320x240:d=3:r=10",
                "-i",
                &wav.to_string_lossy(),
                "-shortest",
                "-pix_fmt",
                "yuv420p",
                &path.to_string_lossy(),
            ],
            |_| {},
        );
    }
    if path.is_file() {
        path
    } else {
        // No ffmpeg here: fall back to the bare WAV; only the tick is absent (§S4).
        wav
    }
}

/// With no length the file sets it (§5): the animation ends at 1.6 s, not `cut_insert::DEFAULT_SECONDS`.
fn timed_card(dir: &Path) -> std::path::PathBuf {
    let assets = dir.join("assets");
    let _ = std::fs::create_dir_all(&assets);
    let path = assets.join("timed.svg");
    // Rewritten every run so a stale copy cannot survive into the shot.
    std::fs::write(
        &path,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1920\" height=\"1080\" viewBox=\"0 0 1920 1080\">\
         <!-- Input: title | Title | what the card says -->\
         <rect width=\"1920\" height=\"1080\" fill=\"#0d1117\"/>\
         <g transform=\"translate(0,40)\"><text x=\"960\" y=\"720\" font-size=\"240\" text-anchor=\"middle\" fill=\"#ffffff\">{{title}}</text>\
         <animateTransform attributeName=\"transform\" type=\"translate\" values=\"0 40;0 0\" keyTimes=\"0;1\" dur=\"1.6s\" fill=\"freeze\" additive=\"sum\"/></g></svg>",
    )
    .expect("a card file whose own timing the form can read");
    path
}

fn close_form(window: &adw::ApplicationWindow) -> String {
    ui::cut_form_frame::press_close(window)
}

pub fn stage(window: &adw::ApplicationWindow, dir: &Path) -> Vec<String> {
    ui::cut_card_preview::set_card_snapshot_dir(dir);
    ui::set_session_recordings(&tape());
    ui::seed_review_cut(&seeded());
    ui::reopen_history_on(&seeded());
    for _ in 0..4 {
        ui::press_zoom(window, true);
    }
    let mut said: Vec<String> = Vec::new();
    seeded_cards(dir);

    // 1. Between: with nothing marked the chooser's answer splices (S3).
    ui::note_place(true);
    ui::set_line_position(window, LinePos { t: 10.0 });
    ui::clear_selection(window);
    said.push(ui::insert_chosen_with_length(
        window,
        &card_path(dir, "s.svg"),
        10.0,
        Some(5.0),
    ));
    said.push(close_form(window));

    // 2. Over: a selection across the first clip's end and the hole supplies length and overwrite.
    ui::draw_selection(
        window,
        crate::cut_select::Surface::PictureRow(0),
        None,
        24.0,
        44.0,
    );
    said.push(ui::insert_chosen_with_length(
        window,
        &card_path(dir, "a.svg"),
        24.0,
        Some(8.0),
    ));
    said.push(close_form(window));

    // 3. §5's own length (1.6 s), and one ↶ takes the whole visit back.
    ui::set_line_position(window, LinePos { t: 15.0 });
    let timed = ui::insert_chosen_with_length(window, &timed_card(dir), 15.0, None);
    let shown = find_form_entry(window, "insert-seconds").text().to_string();
    said.push(format!(
        "{timed}; seconds {} (the card's own time, not {})",
        shown,
        cut_insert::DEFAULT_SECONDS
    ));
    said.push(close_form(window));
    said.push(ui::press_undo(window));

    // 4. §S4's sound tick: a video with sound in the second clip; its form stays open for the shot.
    ui::set_line_position(window, LinePos { t: 60.0 });
    let stung = ui::insert_chosen_with_length(window, &sound_card(dir), 60.0, Some(3.0));
    let tick_drawn =
        crate::ui::window::find_widget_by_name(window.upcast_ref(), "insert-sound-tick").is_some();
    assert!(
        tick_drawn,
        "\u{a7}S4's sound tick was not drawn for a card that brings a sound of its own"
    );
    said.push(format!("{stung}; sound tick drawn"));
    let status_after = status(window);

    // 5. The last log word: S1's refusal with no line and no selection.
    ui::note_place(false);
    ui::clear_selection(window);
    said.push(ui::press_insert(window));
    // The status row keeps the placement the open form stands on.
    if let Some(line) = ui::find_status(window.upcast_ref()) {
        line.set_text(&status_after);
    }
    ui::note_place(true);
    ui::set_line_position(window, LinePos { t: 60.0 });
    ui::refresh_insert_button(window);
    said
}

fn status(window: &adw::ApplicationWindow) -> String {
    ui::find_status(window.upcast_ref())
        .map(|line| line.text().to_string())
        .unwrap_or_default()
}

fn find_form_entry(window: &adw::ApplicationWindow, name: &str) -> gtk::Entry {
    let form = ui::window::find_widget_by_name(window.upcast_ref(), "insert-form")
        .expect("the form holder exists");
    let found = ui::window::find_widget_by_name(&form, name)
        .unwrap_or_else(|| panic!("the insert form drew no {name}"));
    found
        .downcast::<gtk::Entry>()
        .expect("the seconds entry is an entry")
}

pub fn describe() -> String {
    let held = cut::Cut {
        segs: ui::review_cut_segs(),
        ..Default::default()
    };
    format!(
        "{} segs, {} s of video",
        held.segs.len(),
        cut_screen::cut_seconds(&held).round(),
    )
}
