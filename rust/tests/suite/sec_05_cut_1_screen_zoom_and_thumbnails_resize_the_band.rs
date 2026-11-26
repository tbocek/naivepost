//! §05-cut §1 / §A: zoom − / + and the picture rows' grip change what the band paints, read off the band's own
//! scene and fitted height after every real press; at either end the press says it can go no further.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use naivepost::project::{Project, Source};
use naivepost::shell::Page;
use naivepost::ui;

/// A test video `seconds` long, tiny and at one frame a second so it is written in a moment.
fn video(at: &std::path::Path, seconds: u32) {
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!("testsrc=size=160x90:rate=2:duration={seconds}"))
        .arg(at)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the test video was written");
}

fn status(window: &adw::ApplicationWindow) -> String {
    ui::state(window).status
}

fn band_height(window: &adw::ApplicationWindow) -> i32 {
    common::widget_in(window, "track-band")
        .expect("the page draws its tracks on track-band")
        .size_request()
        .1
}

fn press(window: &adw::ApplicationWindow, name: &str) {
    ui::line_step_button(window, name)
        .unwrap_or_else(|| panic!("the page carries {name}"))
        .emit_clicked();
    common::settle_workers();
}

/// Short enough that its fit on a desktop-wide band is above the 4 px/s open zoom.
const SECONDS: f64 = 120.0;

#[test]
fn sec_05_cut_1_screen_zoom_and_thumbnails_resize_the_band() {
    static RAN: AtomicBool = AtomicBool::new(false);
    common::one_app_round(|app| {
        let root = common::temp_dir_created("zoom-thumbs");
        let session = root.join("zoom.naivepost");
        std::fs::create_dir_all(session.join("sources")).expect("sources folder");
        video(
            &session.join("sources").join("2026-10-25 10-00-00.mkv"),
            SECONDS as u32,
        );
        let project = Project {
            sources: vec![Source {
                path: "project:sources/2026-10-25 10-00-00.mkv".to_string(),
                footage: true,
                ..Source::default()
            }],
            ..Project::default()
        };
        naivepost::project::save(&project, &session).expect("the project file");
        naivepost::startup::set_open_dir(&session);
        let window = ui::window::build_window_at(app, &project, "Prepare", &session);
        window.set_default_size(1400, 900);
        window.present();
        ui::tab_button(&window, Page::Cut)
            .expect("the Cut tab")
            .emit_clicked();
        common::settle_workers();
        common::settle();

        // At open a short session is drawn under its fit: − cannot widen it, and says so.
        let view = ui::cut_view::wheel_gestures_view(&window);
        let opened = ui::cut_view::band_scene_for().pps;
        assert!(
            opened < view / SECONDS,
            "this session's fit is above the open zoom: {opened} px/s, fit {}",
            view / SECONDS
        );
        press(&window, "zoom-out-button");
        assert_eq!(
            ui::cut_view::band_scene_for().pps,
            opened,
            "− never widens a band already showing the whole session"
        );
        assert!(
            status(&window).contains("the whole session is on screen"),
            "and says why it did nothing: \"{}\"",
            status(&window)
        );

        let mut painted = opened;
        let mut first = true;
        let mut at_limit = false;
        for _ in 0..40 {
            press(&window, "zoom-in-button");
            let now = ui::cut_view::band_scene_for().pps;
            if now > painted + 1e-9 {
                // From under the fit, the first + goes straight to it.
                if first {
                    assert!(
                        now >= view / SECONDS - 1e-6,
                        "the first + from under the fit lands on it: {now} px/s"
                    );
                    first = false;
                }
                painted = now;
                continue;
            }
            assert!(
                status(&window).contains("as close as it goes"),
                "a + that does not deepen the band says it is at the limit, not \"{}\" (band at {now} px/s)",
                status(&window)
            );
            at_limit = true;
            break;
        }
        assert!(at_limit, "the ladder reaches its ceiling in 40 presses");
        assert!(
            (painted - naivepost::cut_screen::ZOOM_MAX).abs() < 1e-6,
            "the ceiling is ZOOM_MAX, got {painted}"
        );

        let mut at_floor = false;
        for _ in 0..60 {
            press(&window, "zoom-out-button");
            let now = ui::cut_view::band_scene_for().pps;
            if now < painted - 1e-9 {
                painted = now;
                continue;
            }
            assert!(
                status(&window).contains("the whole session is on screen"),
                "a − that does not widen the view says so, not \"{}\" (band at {now} px/s)",
                status(&window)
            );
            at_floor = true;
            break;
        }
        assert!(at_floor, "the ladder reaches its floor in 60 presses");
        assert!(
            (painted - view / SECONDS).abs() < 0.05,
            "the floor fits the session on the band: {painted} px/s over a {view} px view"
        );

        // The pointer turns into the up-down arrow at the grip and only there.
        let grips = |window: &adw::ApplicationWindow| -> Vec<f64> {
            let mut found = Vec::new();
            let mut y = 0.0;
            while y < f64::from(band_height(window)) {
                if ui::band_cursor_at(200.0, y) == Some("row-resize") {
                    let from = y;
                    while ui::band_cursor_at(200.0, y) == Some("row-resize") {
                        y += 0.5;
                    }
                    found.push((from + y - 0.5) / 2.0);
                }
                y += 0.5;
            }
            found
        };
        // The row's two grips top to bottom: the line above its sound strip, and its bottom edge, pulled here.
        let edges = |window: &adw::ApplicationWindow| -> Vec<f64> {
            let all = grips(window);
            all[all.len() - 1..].to_vec()
        };
        let all = grips(&window);
        assert_eq!(all.len(), 2, "one picture row, its two grips: {all:?}");
        let opened = edges(&window);
        let edge = opened[0];
        assert_ne!(
            ui::band_cursor_at(200.0, all[0] - 20.0),
            Some("row-resize"),
            "inside the pictures the pointer is not the grip's"
        );
        assert_eq!(
            ui::cut_tracks::thumb_px(),
            naivepost::cut_screen::THUMB_AT_OPEN,
            "the page opens at 64 px"
        );
        let drag = ui::band_left_gesture_for_test().expect("the band's left drag");
        let pull = |window: &adw::ApplicationWindow, from: f64, dy: f64| {
            drag.emit_by_name::<()>("drag-begin", &[&200.0f64, &from]);
            drag.emit_by_name::<()>("drag-update", &[&0.0f64, &dy]);
            drag.emit_by_name::<()>("drag-end", &[&0.0f64, &dy]);
            common::settle();
            let _ = window;
        };

        let tall = band_height(&window);
        pull(&window, edge, 30.0);
        assert_eq!(ui::cut_tracks::thumb_px(), 94, "64 px and the 30 px pulled");
        assert!(
            band_height(&window) > tall,
            "a bigger thumbnail grows the band the page draws: {tall} -> {} px",
            band_height(&window)
        );
        assert_eq!(status(&window), "thumbnails 94 px");
        let moved = edges(&window);
        assert!(
            (moved[0] - (edge + 30.0)).abs() <= 1.0,
            "the grip stays under the hand: {edge} pulled 30 px is at {moved:?}"
        );
        assert!(
            ui::selection().is_none(),
            "a pull on the grip draws no selection"
        );

        // Far down it stops at 160 px and says so; far up at 40 px.
        pull(&window, moved[0], 400.0);
        assert_eq!(
            ui::cut_tracks::thumb_px(),
            naivepost::cut_screen::THUMB_MAX,
            "the size stops at 160 px"
        );
        assert!(
            status(&window).contains("largest"),
            "a pull past the top says so, not \"{}\"",
            status(&window)
        );
        let edge = edges(&window)[0];
        let tall = band_height(&window);
        pull(&window, edge, -400.0);
        assert_eq!(
            ui::cut_tracks::thumb_px(),
            naivepost::cut_screen::THUMB_MIN,
            "the size stops at 40 px"
        );
        assert!(
            band_height(&window) < tall,
            "a smaller thumbnail shrinks the band"
        );
        assert!(
            status(&window).contains("smallest"),
            "a pull past the bottom says so, not \"{}\"",
            status(&window)
        );
        RAN.store(true, Ordering::SeqCst);
        app.quit();
    });
    assert!(RAN.load(Ordering::SeqCst), "the round never ran");
}
