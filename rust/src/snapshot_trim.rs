//! F2.8's own picture — `spec/img/05-trim.png`, "Trimming the end of clip 2".

use std::path::Path;

use crate::cut;
use crate::cut_trim::{self, Border};
use crate::snapshot_face::seed_snapshot_frame;
use crate::ui;

pub(crate) fn tape() -> Vec<crate::timeline::Recording> {
    vec![crate::timeline::Recording {
        base: "session-tape".to_string(),
        start: 0.0,
        end: 120.0,
    }]
}

fn write_lane_file(_dir: &Path) {
    let root = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let wav = crate::layout::resolve(
        &root,
        &crate::startup::session_dir(&root),
        "project:sources/mic-lav.wav",
    );
    if let Some(folder) = wav.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let _ = crate::snapshot::write_silence_wav(&wav, 8000, 8000 * 45);
}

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

const TRIM_TO: f64 = 46.0;
const CLIP: usize = 1;

pub fn stage(window: &adw::ApplicationWindow, dir: &Path) -> Vec<String> {
    ui::set_session_recordings(&tape());
    ui::seed_review_cut(&seeded());
    write_lane_file(dir);
    for _ in 0..6 {
        ui::press_zoom(window, true);
    }
    seed_snapshot_frame(dir, "session-tape", 0.0);
    ui::cut_picture::set_preview_camera_base("session-tape");
    ui::cut_picture::set_snapshot_dir(dir);
    // The line inside clip 2 first: in the head gap the panel paints an empty plate.
    ui::set_line_position(window, crate::cut_line::LinePos { t: 44.0 });

    let mut said: Vec<String> = Vec::new();
    // The first write spends the single step (`first: true`), as the strip's first `drag-update` does.
    ui::cut_trim_press::press_border_move(window, CLIP, Border::End, TRIM_TO, true);
    let landed = ui::cut_trim_press::press_border_move(window, CLIP, Border::End, TRIM_TO, false);
    ui::cut_trim_press::end_release();
    // Recomputed from the cut the drag left, so a clamped edge says where it really landed.
    let seg = ui::review_cut_segs().remove(CLIP);
    said.push(cut_trim::trim_status(CLIP + 1, seg.s, seg.e));
    println!(
        "snapshot: 05-trim dragged clip {}'s end border to {TRIM_TO} s, it landed at {landed} s",
        CLIP + 1
    );
    // The paused picture follows the edge (F2.8 S1); the camera rows redraw to the trimmed cut.
    ui::cut_trim_press::scrub_edge(CLIP, Border::End);
    ui::cut_view::repaint_page(window);
    ui::refresh_camera_rows(window);
    said
}
