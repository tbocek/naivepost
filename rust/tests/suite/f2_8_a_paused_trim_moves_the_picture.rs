//! F2.8 S1 (2026-11-22) through the real pointer: with the preview paused, the picture follows a dragged clip edge.
//! The person: "When paused, it stays where it was. -> it follows the drag". The red line goes with the edge and the
//! still shows that second's frame, as a frame step does: a start edge its first frame, an end edge its last kept
//! one (the line inside the scene, so the scene's own camera is shown). Before, only a playing preview followed.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::Cut;
use naivepost::ui;
use naivepost::ui::cut_trim_press::END_PICTURE_LEAD_S;

use crate::common;
use crate::common::real_input::real_drag;

static RAN: AtomicBool = AtomicBool::new(false);

const TAKE: &str = "2026-11-22 11-00-00";

/// A 60 s take and a cut of two scenes, 2–20 s and 35–50 s; the line at 3 s.
fn project(root: &Path) -> PathBuf {
    let dir = root.join("paused-trim.naivepost");
    std::fs::create_dir_all(dir.join("sources")).unwrap();
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc=size=160x90:rate=25:duration=60")
        .args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=60",
            "-shortest",
        ])
        .arg(dir.join("sources").join(format!("{TAKE}.mkv")))
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the take was written");
    std::fs::write(
        dir.join("naivepost.json"),
        format!(
            r#"{{"sources": [{{"path": "project:sources/{TAKE}.mkv", "footage": true, "narrator": 1, "sepvoice": false, "tracks": []}}]}}"#
        ),
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("cut")).unwrap();
    std::fs::write(
        dir.join("cut/cut.json"),
        r#"{"segs": [{"s": 2.0, "e": 20.0}, {"s": 35.0, "e": 50.0}]}"#,
    )
    .unwrap();
    std::fs::write(dir.join("cut/line.json"), r#"{"t": 3.0}"#).unwrap();
    dir
}

fn cut_now() -> Cut {
    ui::window_preview::newest_review_cut()
}

fn x_of(t: f64) -> f64 {
    let scene = ui::cut_view::band_scene_for();
    ui::cut_tracks::band_x(&scene, t) - ui::cut_view::origin()
}

fn line() -> f64 {
    ui::line_position().t
}

/// The second of the take the still panel asked for, on the take's own clock (which is the session's here).
fn asked() -> f64 {
    ui::cut_picture::preview_asked_for_test()
        .expect("the panel asked for a frame")
        .1
}

#[test]
fn f2_8_a_paused_trim_moves_the_line_and_the_still_with_the_edge() {
    common::pin_private_cwd();
    let root = common::temp_dir("paused-trim");
    let dir = project(&root);
    common::one_app_round(move |app| {
        let loaded = naivepost::project::load(&dir).expect("the project loads");
        let window = ui::window::build_window_at(app, &loaded, "Cut", &dir);
        window.set_default_size(1240, 900);
        window.present();
        common::settle();
        common::settle_workers();
        let band = common::widget_in(&window, "track-band").expect("the tracks band");
        ui::cut_view::set_origin(0.0, f64::MAX, 1.0);
        ui::cut_view::repaint_page(&window);
        common::settle();
        assert!(
            !ui::window::preview_player().transport.playing,
            "the preview is paused"
        );
        assert_eq!(line(), 3.0, "the line where line.json put it");
        let bands = ui::cut_tracks::bands_for(naivepost::fx_lane::row_count(&cut_now().fx));
        let picture_y = bands.first_picture + bands.row_height / 2.0;

        // The second scene's end dragged in from 50 s to about 45 s: the line goes inside its last kept frame.
        real_drag(&band, (x_of(50.0), picture_y), (x_of(45.0), picture_y), 1);
        common::settle();
        let end = cut_now().segs[1].e;
        assert!(
            (end - 45.0).abs() < 0.5,
            "the end moved: {:?}",
            cut_now().segs
        );
        let want = end - END_PICTURE_LEAD_S;
        assert!(
            (line() - want).abs() < 1e-6,
            "the line follows the end edge: {} (edge {end})",
            line()
        );
        assert!(
            (asked() - want).abs() < 1e-6,
            "and the still shows that second: {} (edge {end})",
            asked()
        );

        // Its start dragged out from 35 s to about 38 s: the line on the first kept frame.
        real_drag(&band, (x_of(35.0), picture_y), (x_of(38.0), picture_y), 1);
        common::settle();
        let start = cut_now().segs[1].s;
        assert!(
            (start - 38.0).abs() < 0.5,
            "the start moved: {:?}",
            cut_now().segs
        );
        assert!(
            (line() - start).abs() < 1e-6,
            "the line follows the start edge: {} (edge {start})",
            line()
        );
        assert!((asked() - start).abs() < 1e-6, "the still: {}", asked());
        RAN.store(true, Ordering::SeqCst);
        window.close();
    });
    assert!(RAN.load(Ordering::SeqCst));
}
