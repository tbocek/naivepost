//! §05-cut#1-screen: the run bar's Inputs line on the Cut page counts the clips the band shows, after every edit, as
//! the side panel's readings do. It was painted only at a page switch, an Open or the end of a run, from the cut on
//! disk, so an edit left "Segments: 4" in the panel beside "Inputs: 0 clip(s)" under it (2026-11-20 review shots).

use std::path::{Path, PathBuf};
use std::process::Command;

use adw::prelude::*;
use naivepost::ui;

use crate::common;

const A: &str = "2026-10-18 19-21-52";

fn video(path: &Path) {
    let made = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=160x90:rate=10:duration=6",
        ])
        .arg(path)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the test clip was written");
}

/// One recording as footage, a cut of two scenes, and the red line inside the second.
fn project(root: &Path) -> PathBuf {
    let dir = root.join("counts.naivepost");
    std::fs::create_dir_all(dir.join("sources")).unwrap();
    video(&dir.join("sources").join(format!("{A}.mkv")));
    std::fs::write(
        dir.join("naivepost.json"),
        format!(
            r#"{{"sources": [
                {{"path": "project:sources/{A}.mkv", "footage": true, "narrator": 0, "sepvoice": false, "tracks": []}}
            ]}}"#
        ),
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("cut")).unwrap();
    std::fs::write(
        dir.join("cut/cut.json"),
        r#"{"segs": [{"s": 0.5, "e": 2.0}, {"s": 3.0, "e": 5.5}]}"#,
    )
    .unwrap();
    std::fs::write(dir.join("cut/line.json"), r#"{"t": 4.2}"#).unwrap();
    dir
}

fn panel(window: &adw::ApplicationWindow, row: &str) -> String {
    ui::find_source_widget(window, &naivepost::cut_screen::readout_widget(row))
        .and_then(|w| w.downcast::<gtk4::Label>().ok())
        .map(|label| label.text().to_string())
        .unwrap_or_default()
}

fn run_bar(window: &adw::ApplicationWindow) -> String {
    ui::inputs_readout(window)
        .map(|label| label.text().to_string())
        .unwrap_or_default()
}

#[test]
fn sec_05_cut_1_screen_the_run_bar_counts_each_edit() {
    common::pin_private_cwd();
    let root = common::temp_dir("run-bar-counts");
    let dir = project(&root);
    common::one_app_round(move |app| {
        let loaded = naivepost::project::load(&dir).expect("the project loads");
        let window = ui::window::build_window_at(app, &loaded, "Cut", &dir);
        window.present();
        common::settle();
        assert!(
            naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(60)),
            "the workers answered"
        );
        assert_eq!(panel(&window, "Segments"), "2");
        assert_eq!(run_bar(&window), "Inputs: 2 clip(s)", "opened on its cut");

        // ✂ at the red line: three scenes, in the panel and in the run bar alike.
        ui::cut_verb_press::press_split(&window);
        common::settle();
        assert!(naivepost::ui::background::settle_for_test(
            std::time::Duration::from_secs(60)
        ));
        assert_eq!(panel(&window, "Segments"), "3", "the panel counts the edit");
        assert_eq!(
            run_bar(&window),
            "Inputs: 3 clip(s)",
            "and the run bar under it counts the same cut"
        );

        // ↶ takes it back in both.
        ui::press_undo(&window);
        common::settle();
        assert!(naivepost::ui::background::settle_for_test(
            std::time::Duration::from_secs(60)
        ));
        assert_eq!(panel(&window, "Segments"), "2");
        assert_eq!(
            run_bar(&window),
            "Inputs: 2 clip(s)",
            "undo repaints it too"
        );
    });
}
