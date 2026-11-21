//! §05-cut: the Cut page's keys are the Cut page's. They sit on the window, and from Prepare a BackSpace on a focused
//! button removed the scene under the red line; Ctrl+Z on Narrate took back a Cut edit nobody could see. And a toolbar
//! button no longer keeps the focus after a click, so the next Space is the preview's, not a second ↶.

use std::path::{Path, PathBuf};
use std::process::Command;

use adw::prelude::*;
use gtk4::gdk::{Key, ModifierType};
use gtk4::glib::Propagation;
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

fn project(root: &Path) -> PathBuf {
    let dir = root.join("keys.naivepost");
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

fn scenes() -> usize {
    ui::window::newest_review_cut().segs.len()
}

fn settled() {
    common::settle();
    assert!(naivepost::ui::background::settle_for_test(
        std::time::Duration::from_secs(60)
    ));
}

#[test]
fn sec_05_cut_keys_belong_to_the_cut_page() {
    common::pin_private_cwd();
    let root = common::temp_dir("cut-keys");
    let dir = project(&root);
    common::one_app_round(move |app| {
        let loaded = naivepost::project::load(&dir).expect("the project loads");
        let window = ui::window::build_window_at(app, &loaded, "Prepare", &dir);
        window.present();
        settled();
        assert!(
            !ui::window::cut_page_shown(&window),
            "the window opened on Prepare"
        );
        assert_eq!(scenes(), 2);

        // On Prepare: the keys are not the cut's.
        assert_eq!(
            ui::window_trim_strip::delete_key(&window, Key::BackSpace),
            Propagation::Proceed,
            "BackSpace on Prepare is left to Prepare"
        );
        assert_eq!(
            ui::window::history_key(&window, Key::z, ModifierType::CONTROL_MASK),
            Propagation::Proceed
        );
        assert_eq!(
            ui::window::line_key(&window, Key::Left, ModifierType::empty()),
            Propagation::Proceed
        );
        settled();
        assert_eq!(scenes(), 2, "no scene was removed from another page");

        // On the Cut page: ⌦ removes the scene under the line, Ctrl+Z brings it back.
        ui::tab_button(&window, naivepost::shell::Page::Cut)
            .expect("a Cut tab")
            .emit_clicked();
        settled();
        assert!(ui::window::cut_page_shown(&window));
        assert_eq!(
            ui::window_trim_strip::delete_key(&window, Key::BackSpace),
            Propagation::Stop
        );
        settled();
        assert_eq!(
            scenes(),
            1,
            "⌦ on the Cut page removes the scene under the line"
        );
        assert_eq!(
            ui::window::history_key(&window, Key::z, ModifierType::CONTROL_MASK),
            Propagation::Stop
        );
        settled();
        assert_eq!(scenes(), 2, "and Ctrl+Z takes it back");

        // A click leaves no toolbar button holding the focus.
        for name in [
            "play-recording-button",
            "line-step-forward-five",
            "add-button",
            "split-button",
            "undo-button",
            "redo-button",
            "zoom-in-button",
        ] {
            let button = common::find_named(&window, name)
                .unwrap_or_else(|| panic!("no `{name}`"))
                .downcast::<gtk4::Button>()
                .expect("a button");
            assert!(
                !button.gets_focus_on_click(),
                "`{name}` keeps no focus after a click"
            );
        }
    });
}
