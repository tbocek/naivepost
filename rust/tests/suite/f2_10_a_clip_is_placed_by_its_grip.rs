//! 05 F2.10 S5 (new, 2026-11-22) through the real pointer: a clip from elsewhere (04 F1.4's clip switch) has no name on
//! the session clock, so it starts at 0:00 on a row of its own; the grip at its first second drags it to where it
//! belongs, written to `placed` in `cut.json`, one ↶ per drag; ＋ Add over seconds of its row then cuts to it, and the
//! scene shows the clip's own seconds from where it was placed. The user (2026-11-22): "if its a clip or picture from
//! somewhere else, I think it should be added in the prepaere as its own group. Then it gets added as a lane... Then in
//! cut I dont need a add Lane".

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::Cut;
use naivepost::ui;
use naivepost::ui::cut_clip_place as place;

use crate::common;
use crate::common::real_input::{real_drag, real_hover};

static RAN: AtomicBool = AtomicBool::new(false);
static RAN_PURE: AtomicBool = AtomicBool::new(false);

const TAKE: &str = "2026-11-22 10-00-00";
const CLIP: &str = "intro";

fn video(path: &Path, seconds: u32) {
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!("testsrc=size=160x90:rate=25:duration={seconds}"))
        .args(["-f", "lavfi", "-i"])
        .arg(format!("sine=frequency=440:duration={seconds}"))
        .arg("-shortest")
        .arg(path)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "{} was written", path.display());
}

/// A 60 s talk take and a 20 s clip from elsewhere, no cut yet.
fn project(root: &Path) -> PathBuf {
    let dir = root.join("clip.naivepost");
    std::fs::create_dir_all(dir.join("sources")).unwrap();
    video(&dir.join("sources").join(format!("{TAKE}.mkv")), 60);
    video(&dir.join("sources").join(format!("{CLIP}.mkv")), 20);
    std::fs::write(
        dir.join("naivepost.json"),
        format!(
            r#"{{"sources": [
                {{"path": "project:sources/{TAKE}.mkv", "footage": true, "narrator": 1, "sepvoice": false, "tracks": []}},
                {{"path": "project:sources/{CLIP}.mkv", "footage": true, "clip": true, "narrator": 0, "sepvoice": false, "tracks": []}}
            ]}}"#
        ),
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("cut")).unwrap();
    std::fs::write(dir.join("cut/cut.json"), r#"{"segs": []}"#).unwrap();
    std::fs::write(dir.join("cut/line.json"), r#"{"t": 40.0}"#).unwrap();
    dir
}

fn cut_now() -> Cut {
    ui::window_preview::newest_review_cut()
}

fn clip_span() -> (f64, f64) {
    let clip = ui::page_recordings()
        .into_iter()
        .find(|recording| recording.base == CLIP)
        .expect("the clip is on the page");
    (round(clip.start), round(clip.end))
}

fn round(t: f64) -> f64 {
    (t * 10.0).round() / 10.0
}

fn x_of(t: f64) -> f64 {
    let scene = ui::cut_view::band_scene_for();
    ui::cut_tracks::band_x(&scene, t) - ui::cut_view::origin()
}

fn grip() -> place::Plate {
    let scene = ui::cut_view::band_scene_for();
    let rows = ui::cut_tracks::rows_for_press(&scene);
    place::plates(&scene, rows, &place::clip_bases())
        .into_iter()
        .find(|plate| plate.base == CLIP)
        .expect("the clip's grip is drawn")
}

#[test]
fn f2_10_a_clip_from_elsewhere_is_placed_by_dragging_its_grip() {
    common::pin_private_cwd();
    let root = common::temp_dir("clip-grip");
    let dir = project(&root);
    common::one_app_round(move |app| {
        let loaded = naivepost::project::load(&dir).expect("the project loads");
        let window = ui::window::build_window_at(app, &loaded, "Cut", &dir);
        window.set_default_size(1240, 900);
        window.present();
        common::settle();
        common::settle_workers();
        // The page learns each file's length from ffprobe on a worker; wait until both rows stand.
        for _ in 0..50 {
            if ui::page_recordings().len() == 2 {
                break;
            }
            ui::cut_session::refresh_page_spans(&cut_now());
            common::settle_workers();
        }
        let band = common::widget_in(&window, "track-band").expect("the tracks band");
        ui::cut_view::set_origin(0.0, f64::MAX, 1.0);
        ui::cut_view::repaint_page(&window);
        common::settle();

        // Unplaced, the clip starts at 0:00, on a row of its own beside the talk.
        assert_eq!(clip_span(), (0.0, 20.0), "{:?}", ui::page_recordings());
        let scene = ui::cut_view::band_scene_for();
        let rows_of: Vec<(String, usize)> = scene
            .recordings
            .iter()
            .enumerate()
            .map(|(index, recording)| {
                (
                    recording.base.clone(),
                    scene.recording_rows.get(index).copied().unwrap_or(0),
                )
            })
            .collect();
        assert!(
            rows_of.contains(&(TAKE.to_string(), 0)) && rows_of.contains(&(CLIP.to_string(), 1)),
            "the talk on row 1, the clip on row 2: {rows_of:?}"
        );
        // Its grip says what a press there does.
        let plate = grip();
        assert_eq!(plate.text, format!("{} {CLIP}", place::GRIP));
        let (gx, gy) = (plate.x + 6.0, plate.y + plate.h / 2.0);
        real_hover(&band, gx, gy);
        let cursor = band.cursor().and_then(|c| c.name()).map(|n| n.to_string());
        assert_eq!(cursor.as_deref(), Some("grab"), "over the clip's grip");

        // Dragged 20 s on: the clip follows the hand, one ↶ for the whole drag.
        real_drag(&band, (gx, gy), (gx + x_of(20.0) - x_of(0.0), gy), 1);
        let moved = cut_now();
        let at = moved.placed.get(CLIP).copied().expect("the clip is placed");
        assert!((at - 20.0).abs() < 0.2, "placed at {at}");
        assert_eq!(
            clip_span(),
            (round(at), round(at + 20.0)),
            "the page moved it"
        );
        let said = ui::state(&window).status;
        assert!(
            said.starts_with(&format!("{CLIP} placed at 00:2"))
                && said.ends_with("\u{21b6} Undo takes it back"),
            "{said}"
        );
        // On disk, as `placed` in cut.json.
        let saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("cut/cut.json")).unwrap())
                .unwrap();
        assert_eq!(saved["placed"][CLIP].as_f64(), Some(at), "{saved}");

        // One ↶ takes the whole drag back to 0:00 (the hand moved eight times), ↷ brings it again.
        common::click(&window, "undo-button");
        assert!(
            cut_now().placed.is_empty(),
            "one step per drag: {:?}",
            cut_now().placed
        );
        assert_eq!(clip_span(), (0.0, 20.0), "undone, the clip is back at 0:00");
        common::click(&window, "redo-button");
        assert_eq!(clip_span(), (round(at), round(at + 20.0)), "redone");

        // Near the red line (40 s) it lands on it.
        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 40.0 });
        ui::cut_view::repaint_page(&window);
        common::settle();
        let plate = grip();
        let (gx, gy) = (plate.x + 6.0, plate.y + plate.h / 2.0);
        real_drag(&band, (gx, gy), (gx + x_of(39.8) - x_of(at), gy), 1);
        assert_eq!(
            cut_now().placed.get(CLIP).copied(),
            Some(40.0),
            "on the red line"
        );
        assert_eq!(clip_span(), (40.0, 60.0));

        // ＋ Add over 47–53 s of its row (an end within 5 s of the red line or the clip's ends would snap onto it) cuts to
        // it, and the scene shows the clip's own seconds from where it was placed.
        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 10.0 });
        ui::draw_selection(
            &window,
            naivepost::cut_select::Surface::PictureRow(1),
            None,
            47.0,
            53.0,
        );
        common::click(&window, "add-button");
        let added = cut_now();
        let scene = added
            .segs
            .iter()
            .find(|seg| seg.s <= 50.0 && 50.0 < seg.e)
            .unwrap_or_else(|| panic!("a scene over 50 s: {:?}", added.segs))
            .clone();
        assert_eq!(
            (scene.s, scene.e, scene.cam),
            (47.0, 53.0, 1),
            "{:?}",
            added.segs
        );
        ui::set_line_position(&window, naivepost::cut_line::LinePos { t: 50.0 });
        common::settle();
        let (shown, second) = ui::cut_picture::picture_source(50.0).expect("a picture at 50 s");
        assert_eq!(shown.base, CLIP);
        assert!(
            (second - 10.0).abs() < 1e-6,
            "the clip's own tenth second (placed at 40 s), not {second}"
        );
        RAN.store(true, Ordering::SeqCst);
        window.close();
    });
    assert!(RAN.load(Ordering::SeqCst));
}

/// The rules under the drag: a clip at 0:00 carries no entry, a placement is kept to a hundredth, the hand's seconds
/// are read through the band as the press saw it, and the red line takes a clip within reach of it.
#[test]
fn f2_10_a_clip_placement_is_written_and_read_by_its_rules() {
    let cut = Cut::default();
    let placed = place::placed_at(&cut, CLIP, 12.345);
    assert_eq!(placed.placed.get(CLIP).copied(), Some(12.35));
    assert!(
        place::placed_at(&placed, CLIP, 0.0).placed.is_empty(),
        "at 0:00, no entry"
    );
    assert!(
        place::placed_at(&placed, CLIP, -3.0).placed.is_empty(),
        "never before 0:00"
    );

    let recordings = vec![
        naivepost::timeline::Recording {
            base: TAKE.into(),
            start: 0.0,
            end: 60.0,
        },
        naivepost::timeline::Recording {
            base: CLIP.into(),
            start: 5.0,
            end: 15.0,
        },
    ];
    let laid = std::collections::BTreeMap::from([(CLIP.to_string(), 5.0)]);
    let now = std::collections::BTreeMap::from([(CLIP.to_string(), 30.0)]);
    let moved = place::moved(&recordings, &[CLIP.to_string()], &laid, &now);
    assert_eq!(moved[0], recordings[0], "the talk stays");
    assert_eq!(
        (moved[1].start, moved[1].end),
        (30.0, 40.0),
        "the clip moves by the difference"
    );
    let back = place::moved(&moved, &[CLIP.to_string()], &now, &Default::default());
    assert_eq!(
        (back[1].start, back[1].end),
        (0.0, 10.0),
        "unplaced, at 0:00"
    );

    assert_eq!(
        place::placed_status(CLIP, 83.44),
        format!("{CLIP} placed at 01:23.4 \u{2014} \u{21b6} Undo takes it back")
    );
    // The cut file reads an old cut without the field, and writes none for an unplaced clip.
    let old: Cut = serde_json::from_str(r#"{"segs": []}"#).unwrap();
    assert!(old.placed.is_empty());
    assert!(!serde_json::to_string(&old).unwrap().contains("placed"));
    RAN_PURE.store(true, Ordering::SeqCst);
}
