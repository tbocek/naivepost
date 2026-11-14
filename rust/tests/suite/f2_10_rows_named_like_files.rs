//! F2.10: the preview shows the camera of the scene under the line also when the session's files are NAMED
//! like rows. The cut names its rows `cam<N>` from 0; two files called `cam1.mkv` and `cam2.mkv` are rows 1
//! and 2. The page kept a recording when its name was one of the cut's row names, so `cam1` (it reads like the
//! second row) stayed, `cam2` was dropped, and every scene shown from the second row was looked up in a list
//! without that camera: the preview showed the first camera there (10-interview, 2026-11-12).

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use naivepost::cut::{Cut, Seg};
use naivepost::project::{Project, Source};
use naivepost::shell::Page;
use naivepost::ui;

fn video(at: &std::path::Path) {
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc=size=160x90:rate=4:duration=20")
        .args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=20",
            "-shortest",
        ])
        .arg(at)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the test video was written");
}

#[test]
fn f2_10_files_named_cam1_and_cam2_are_shown_by_their_rows() {
    static RAN: AtomicBool = AtomicBool::new(false);
    common::one_app_round(|app| {
        let root = common::temp_dir_created("rows-named-like-files");
        let session = root.join("two.naivepost");
        std::fs::create_dir_all(session.join("sources")).expect("sources folder");
        let mut sources = Vec::new();
        for name in ["cam1.mkv", "cam2.mkv"] {
            video(&session.join("sources").join(name));
            sources.push(Source {
                path: format!("project:sources/{name}"),
                footage: true,
                ..Source::default()
            });
        }
        let project = Project {
            sources,
            ..Project::default()
        };
        naivepost::project::save(&project, &session).expect("the project file");
        naivepost::startup::set_open_dir(&session);
        let window = ui::window::build_window_at(app, &project, "Prepare", &session);
        window.set_default_size(1240, 900);
        window.present();
        ui::tab_button(&window, Page::Cut)
            .expect("the Cut tab")
            .emit_clicked();
        common::settle_workers();
        common::settle();
        let bases: Vec<String> = ui::page_recordings()
            .iter()
            .map(|recording| recording.base.clone())
            .collect();
        assert_eq!(
            bases,
            ["cam1", "cam2"],
            "both files are on the page, one row each"
        );

        // The first scene from the upper row, the second from the lower.
        let scene = |s: f64, e: f64, cam: i32| Seg {
            s,
            e,
            cam,
            ..Seg::default()
        };
        ui::seed_review_cut(&Cut {
            segs: vec![scene(0.0, 8.0, 0), scene(8.0, 16.0, 1)],
            ..Cut::default()
        });
        common::settle();
        ui::set_watched_row(None);
        let shown = |t: f64| {
            ui::cut_picture::picture_source(t)
                .map(|(recording, _)| recording.base)
                .unwrap_or_default()
        };
        ui::window_preview::set_playhead(&window, 4.0);
        assert_eq!(ui::preview_row(), 0);
        assert_eq!(
            shown(4.0),
            "cam1",
            "the upper row's scene shows the upper file"
        );
        ui::window_preview::set_playhead(&window, 12.0);
        assert_eq!(
            ui::preview_row(),
            1,
            "the line stands in the scene shown from the lower row"
        );
        assert_eq!(
            shown(12.0),
            "cam2",
            "and the preview takes its picture from the lower file"
        );
        RAN.store(true, Ordering::SeqCst);
        app.quit();
    });
    assert!(RAN.load(Ordering::SeqCst), "the round never ran");
}
