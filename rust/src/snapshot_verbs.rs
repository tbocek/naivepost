//! F2.7's three pictures (`05-add`, `05-split`, `05-remove`): one fixture, every change through the doors
//! the buttons fire.

use std::path::Path;

use crate::cut;
use crate::cut_select::Surface;
use crate::cut_verbs::Outcome;
use crate::snapshot_face::seed_snapshot_frame;
use crate::snapshot_trim::tape;
use crate::ui;

fn seeded() -> cut::Cut {
    cut::Cut {
        segs: vec![
            cut::Seg {
                s: 10.0,
                e: 30.0,
                cam: 0,
                ..Default::default()
            },
            cut::Seg {
                s: 40.0,
                e: 60.0,
                cam: 0,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Returns the verb's sentences, newest last. A Remove's fold badge is not pressed: its words would win.
pub fn stage(window: &adw::ApplicationWindow, screen: &str, dir: &Path) -> Vec<String> {
    ui::set_session_recordings(&tape());
    ui::seed_review_cut(&seeded());
    for _ in 0..6 {
        ui::press_zoom(window, true);
    }
    // Badge 1 needs a frame of this session, and the line inside kept footage for one to be asked.
    seed_snapshot_frame(dir, "session-tape", 0.0);
    ui::cut_picture::set_preview_camera_base("session-tape");
    ui::cut_picture::set_snapshot_dir(dir);

    let mut said: Vec<String> = Vec::new();
    match screen {
        // ＋ Add over the hole; the line goes down after, since `press_add` snaps to the line.
        "05-add" => {
            ui::set_line_position(window, crate::cut_line::LinePos { t: 20.0 });
            ui::draw_selection(window, Surface::PictureRow(0), None, 31.0, 38.0);
            said.push(say(&ui::press_add(window)));
            ui::set_line_position(window, crate::cut_line::LinePos { t: 34.0 });
        }
        // | Split inside the first clip; the line stays at 0 s, since a line on an end makes it an old border.
        "05-split" => {
            ui::set_line_position(window, crate::cut_line::LinePos { t: 0.0 });
            ui::draw_selection(window, Surface::PictureRow(0), None, 14.0, 24.0);
            said.push(say(&ui::press_split(window)));
            ui::set_line_position(window, crate::cut_line::LinePos { t: 16.0 });
        }
        // － Remove across the first clip's middle; the line goes onto a remainder after the drop.
        "05-remove" => {
            ui::set_line_position(window, crate::cut_line::LinePos { t: 0.0 });
            ui::draw_selection(window, Surface::PictureRow(0), None, 20.0, 26.0);
            said.push(say(&ui::press_remove(window)));
            ui::set_line_position(window, crate::cut_line::LinePos { t: 15.0 });
            // Whether the gap wears a − badge is geometry (§B), so the count goes to stdout.
            let gaps = ui::fold_gaps().len();
            println!("snapshot: 05-remove fold badges over the new gap = {gaps}");
        }
        other => return vec![format!("no F2.7 staging for {other}")],
    }
    // Last: before `present()` the preview panel measures 0x0.
    let _painted = ui::cut_picture::refresh(window);
    ui::cut_view::repaint_page(window);
    said
}

fn say(outcome: &Outcome) -> String {
    outcome.status().to_string()
}
