//! §05-cut §1, the session's rows: a sound recording listed between two cameras leaves both cameras rows of
//! their own. The first rewrite placed the footage on a clock of the footage alone but asked it by project
//! position, so the camera after the recording asked past the clock's end and its scenes played silent from
//! still frames (10-interview 2026-11-19: cam2, final.synced, cam1.deblurred).

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use naivepost::project::{Project, Source};
use naivepost::ui;

fn made(at: &std::path::Path, input: &str) {
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", input])
        .arg(at)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the test file was written");
}

#[test]
fn sec_05_cut_1_screen_a_recording_between_two_cameras_leaves_both_rows() {
    static RAN: AtomicBool = AtomicBool::new(false);
    common::one_app_round(|app| {
        let root = common::temp_dir_created("sound-between");
        let session = root.join("between.naivepost");
        let sources = session.join("sources");
        std::fs::create_dir_all(&sources).expect("sources folder");
        made(
            &sources.join("cam2.mkv"),
            "testsrc=size=320x240:rate=10:duration=2",
        );
        made(&sources.join("final.flac"), "sine=duration=2");
        made(
            &sources.join("cam1.mkv"),
            "testsrc=size=320x240:rate=10:duration=2",
        );
        let row = |name: &str, footage: bool| Source {
            path: format!("project:sources/{name}"),
            footage,
            ..Source::default()
        };
        let project = Project {
            sources: vec![
                row("cam2.mkv", true),
                row("final.flac", false),
                row("cam1.mkv", true),
            ],
            ..Project::default()
        };
        naivepost::project::save(&project, &session).expect("the project file");
        naivepost::startup::set_open_dir(&session);
        let window = ui::window::build_window_at(app, &project, "Cut", &session);
        window.present();
        common::settle_workers();
        let rows = naivepost::ui::cut_session::for_open_session(&naivepost::cut::Cut::default())
            .expect("the open session");
        let bases: Vec<&str> = rows.iter().map(|row| row.base.as_str()).collect();
        assert_eq!(
            bases,
            ["cam2", "cam1"],
            "both cameras, the recording no row"
        );
        assert_eq!(
            (rows[0].start, rows[1].start),
            (0.0, 0.0),
            "unstamped files all sit at the session's start"
        );
        RAN.store(true, Ordering::SeqCst);
        app.quit();
    });
    assert!(RAN.load(Ordering::SeqCst), "the round never ran");
}
