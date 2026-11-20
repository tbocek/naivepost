//! The `05-insert` snapshot: F2.12's screen, staged like `05-copy` (§F2.9): every mark is written by a real door (`insert_chosen_with_length`, the chooser's answer, which places the file at once; a radio click, which re-places it; the pinned ✕; ↶), never by poking state. Split out of `snapshot.rs`.
//! Faces of the flow (2026-11-19, the form is live): 1. a card spliced BETWEEN the footage (S5); 2. a card OVER a drawn selection across a hole, one violet frame (S5); 3. a video placed, then switched to a LANE of its own by its radio (S5); 4. a card asked with no length, so its Seconds come from the file (§5), taken back whole by one ↶; 5. a video that brings a sound, placed and left with its form open — no button in it, its item on the band; 6. the S1 refusal with no line and no selection.
//! One PNG records the page after the inserts with the last form open. The form column is `insert-form`, pinned by `tests/suite/insert_form_widgets.rs`.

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

/// The tape: 0–120 s, one take, so a card dropped between clips has its hole.
fn tape() -> Vec<Recording> {
    vec![Recording {
        base: "session-tape".into(),
        start: 0.0,
        end: 120.0,
    }]
}

/// The starting cut: two clips with a hole at 30–40, so spliced and over cards land differently and the lane has footage to overlap.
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

/// Write the cards the flow inserts: the assets folder is seeded as `press_insert` does (`cut_insert::seed_cards`), and the two inserts are built-in cards.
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

/// Click a radio under this window's own `insert-form` holder, as `tests/suite/insert_form_widgets.rs` does; a tree-wide name lookup can hit another window's form.
fn pick_mode(window: &adw::ApplicationWindow, name: &str) {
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
    let form = ui::window::find_widget_by_name(window.upcast_ref(), "insert-form")
        .expect("the form holder exists");
    let radio = find(&form, name).unwrap_or_else(|| panic!("the insert form drew no {name}"));
    let radio = radio
        .downcast::<gtk::CheckButton>()
        .expect("the mode radios are radio buttons");
    radio.set_active(true);
}

/// The card a LANE insert needs: LANE is offered only to a VIDEO-shaped file (`cut_insert::lane_offered`), so a video is written next to the SVG badges; its seconds come from the `file_seconds` the seam is handed (a snapshot must not need ffprobe).
fn video_card(dir: &Path) -> std::path::PathBuf {
    let assets = dir.join("assets");
    let _ = std::fs::create_dir_all(&assets);
    let path = assets.join("sting.mp4");
    if !path.is_file() {
        std::fs::write(
            &path,
            b"staged for the snapshot: an insert is a FILE, its bytes are never read here",
        )
        .expect("a card file the chooser could have returned");
    }
    path
}

/// A card with a sound of its own: a video with an audio stream (§S4's tick is drawn only when there is sound; `cut_insert::sound_open` refuses bare audio or a LANE). `window_insert::file_has_sound` asks ffprobe, so a stub of bytes answers "no sound".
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

/// A card with a moving moment of its own. §5's "card length = last moving moment" is shown: with no length `insert_chosen_with_length` asks the FILE (ffprobe reads an SVG as one frame). The animation ends at 1.6 s, not `cut_insert::DEFAULT_SECONDS`; its holes are declared (§G's `<!-- Input: ... -->`) so the field row appears.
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

/// Close the open form as the pinned ✕ does, the insert kept as last written.
fn close_form(window: &adw::ApplicationWindow) -> String {
    ui::cut_form_frame::press_close(window)
}

pub fn stage(window: &adw::ApplicationWindow, dir: &Path) -> Vec<String> {
    ui::cut_card_preview::set_card_snapshot_dir(dir);
    ui::set_session_recordings(&tape());
    ui::seed_review_cut(&seeded());
    ui::reopen_history_on(&seeded());
    // Deepen the zoom so a 5 s card is a real bar (at 4 px/s it is a hairline).
    for _ in 0..4 {
        ui::press_zoom(window, true);
    }
    let mut said: Vec<String> = Vec::new();
    seeded_cards(dir);

    // 1. BETWEEN: the chooser's answer places the card at once (a card with nothing marked splices, S3).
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

    // 2. OVER: a drawn selection supplies the length and the overwrite — across the first clip's end and the hole
    // 30–40 s into the second clip, drawn as ONE violet frame with its name plate (2026-11-19: not a filled block).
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

    // 3. LANE: a video placed at the line, then its LANE radio — the same insert re-placed as a row of its own.
    ui::clear_selection(window);
    ui::set_line_position(window, LinePos { t: 34.0 });
    said.push(ui::insert_chosen_with_length(
        window,
        &video_card(dir),
        34.0,
        Some(8.0),
    ));
    pick_mode(window, "insert-mode-lane");
    said.push(status(window));
    said.push(close_form(window));

    // 4. §5's own length: a card asked with no length opens at its last moving moment (1.6 s), and one ↶ takes the
    // whole visit back, placement included.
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

    // 5. §S4's sound tick: a video that brings a sound, placed in the second clip; its form stays open for the shot.
    ui::set_line_position(window, LinePos { t: 60.0 });
    let stung = ui::insert_chosen_with_length(window, &sound_card(dir), 60.0, Some(3.0));
    let tick_drawn =
        crate::ui::window::find_widget_by_name(window.upcast_ref(), "insert-sound-tick").is_some();
    // The proof: the tick is on screen or the log says so.
    assert!(
        tick_drawn,
        "\u{a7}S4's sound tick was not drawn for a card that brings a sound of its own"
    );
    said.push(format!("{stung}; sound tick drawn"));
    let status_after = status(window);

    // 6. The last word in the log: S1's refusal with no line and no selection (the form stays as it is).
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

/// An entry the form drew, found as [`pick_mode`] does, on the widget names §G lists.
fn find_form_entry(window: &adw::ApplicationWindow, name: &str) -> gtk::Entry {
    let form = ui::window::find_widget_by_name(window.upcast_ref(), "insert-form")
        .expect("the form holder exists");
    let found = ui::window::find_widget_by_name(&form, name)
        .unwrap_or_else(|| panic!("the insert form drew no {name}"));
    found
        .downcast::<gtk::Entry>()
        .expect("the seconds entry is an entry")
}

/// The band's arithmetic behind the shot, for the log line: lanes after the LANE insert and the video's new length.
pub fn describe() -> String {
    let held = cut::Cut {
        segs: ui::review_cut_segs(),
        lanes: ui::review_lanes(),
        ..Default::default()
    };
    let lane_names: Vec<&str> = held.lanes.iter().map(|lane| lane.name.as_str()).collect();
    format!(
        "{} segs, {} lane(s) [{}], {} s of video",
        held.segs.len(),
        held.lanes.len(),
        lane_names.join(", "),
        cut_screen::cut_seconds(&held).round(),
    )
}
