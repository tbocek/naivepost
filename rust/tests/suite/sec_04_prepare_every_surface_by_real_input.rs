//! §04-prepare through the pointer: the source row controls and ▶ pressed with real input (xdotool), each effect
//! asserted on the session. The servers point at a dead port, so ▶ ends on its own refusal.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use adw::prelude::*;
use naivepost::project::{Project, Source};
use naivepost::ui;

use crate::common;
use crate::common::real_input::{drain, real_click_centre};

static RAN: AtomicBool = AtomicBool::new(false);

const NOBODY: &str = "http://127.0.0.1:1";

fn video(at: &Path, voices: usize) {
    let mut command = std::process::Command::new("ffmpeg");
    command.args([
        "-v",
        "error",
        "-y",
        "-f",
        "lavfi",
        "-i",
        "testsrc=size=160x120:rate=5:duration=2",
    ]);
    for n in 0..voices {
        command.args([
            "-f",
            "lavfi",
            "-i",
            &format!("sine=frequency={}:duration=2", 440 + 220 * n),
        ]);
    }
    for n in 0..=voices {
        command.args(["-map", &n.to_string()]);
    }
    let made = command
        .arg("-shortest")
        .arg(at)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the test video was written");
}

fn point_settings_nowhere() {
    let paths = naivepost::settings::from_environment().expect("settings folder");
    let mut conf = naivepost::settings::Conf::default();
    conf.model = "nobody-model".to_string();
    conf.server = NOBODY.to_string();
    conf.audio_server = NOBODY.to_string();
    conf.sd_server = NOBODY.to_string();
    naivepost::settings::save(&paths, &conf).expect("settings written");
}

fn status(window: &adw::ApplicationWindow) -> String {
    ui::state(window).status
}

fn named(window: &adw::ApplicationWindow, name: &str) -> gtk4::Widget {
    common::find_named(window, name).unwrap_or_else(|| panic!("the page has {name}"))
}

fn source(index: usize) -> Source {
    ui::session_handle().borrow().sources[index].clone()
}

#[test]
fn sec_04_prepare_every_surface_answers_real_input() {
    common::pin_private_cwd();
    let root = common::temp_dir_tagged("prepare-real-input");
    let session = root.join("prepare.naivepost");
    std::fs::create_dir_all(session.join("sources")).expect("sources folder");
    video(&session.join("sources/2026-10-25 10-00-00.mkv"), 2);
    video(&session.join("sources/2026-10-25 10-10-00.mkv"), 1);
    point_settings_nowhere();
    common::one_app_round(move |app| {
        let model = Project {
            sources: ["2026-10-25 10-00-00.mkv", "2026-10-25 10-10-00.mkv"]
                .iter()
                .map(|name| Source {
                    path: format!("project:sources/{name}"),
                    footage: true,
                    narrator: 1,
                    ..Source::default()
                })
                .collect(),
            ..Project::default()
        };
        naivepost::project::save(&model, &session).expect("the project file");
        naivepost::startup::set_open_dir(&session);
        let window = ui::window::build_window_at(app, &model, "Prepare", &session);
        window.set_default_size(1280, 900);
        window.present();
        common::wait_for_stable_layout(&window);
        common::settle_workers();
        common::settle();

        // Track counts are probed on a worker and the list redrawn: a click before that hits a row being replaced.
        common::wait_until("the two-stream row grows its track menu", || {
            common::find_named(&window, "track-0").is_some()
        });
        common::settle_workers();
        common::settle();

        // The row's settings are in its ⋯, opened as a person opens it.
        let more = named(&window, "more-0");
        real_click_centre(&more);
        drain(Duration::from_millis(50), Duration::from_millis(400));
        // "Use as" rolls on under the pointer, the menu staying open: B-roll, sound only, a recording again.
        let kind = named(&window, "kind-0");
        assert!(kind.is_mapped(), "a real click on ⋯ opened it");
        real_click_centre(&kind);
        assert!(
            source(0).clip && status(&window).ends_with("placed by hand on the Cut page"),
            "a real click made it B-roll: \"{}\"",
            status(&window)
        );
        real_click_centre(&kind);
        assert!(
            !source(0).footage && !source(0).clip,
            "a second click, on the same button, made it sound only: \"{}\"",
            status(&window)
        );
        real_click_centre(&kind);
        assert!(source(0).footage, "a third click put it back");

        real_click_centre(&named(&window, "narrator-0"));
        let voice = source(0).narrator;
        let face = named(&window, "narrator-face-0")
            .downcast::<gtk4::Label>()
            .expect("the face's number");
        assert!(
            voice != 1 && face.text() == voice.to_string(),
            "a real click on 🎤 moved the row to voice {voice}, the face reads {}",
            face.text()
        );

        let split = named(&window, "separate-0");
        real_click_centre(&split);
        assert!(
            source(0).sepvoice,
            "a real click on 🗣 asked for the split: \"{}\"",
            status(&window)
        );
        real_click_centre(&split);
        assert!(!source(0).sepvoice, "a second click took it back");
        // The list is drawn again when the menu closes, not under it: until then the line is as it was.
        assert!(
            common::find_named(&window, "voice-mark-0").is_none(),
            "the menu is still open"
        );
        if let Some(popover) = more
            .downcast_ref::<gtk4::MenuButton>()
            .and_then(|m| m.popover())
        {
            popover.popdown();
        }
        drain(Duration::from_millis(50), Duration::from_millis(400));
        // Closed, the line shows what was set: the voice, which is no longer the first.
        let mark = named(&window, "voice-mark-0");
        assert!(mark.is_mapped(), "the line carries the voice's mark");
        assert_eq!(
            mark.tooltip_text().as_deref(),
            Some(format!("Voice {voice}").as_str())
        );

        let menu = named(&window, "track-0");
        real_click_centre(&menu);
        drain(Duration::from_millis(50), Duration::from_millis(400));
        // The ticks are named after ffprobe's file-wide index, so the second one is found by place.
        let list = menu
            .downcast_ref::<gtk4::MenuButton>()
            .and_then(|m| m.popover())
            .and_then(|p| common::find_in(p.upcast_ref(), "track-popover-0"))
            .expect("the track menu's list");
        let mut ticks: Vec<gtk4::Widget> = Vec::new();
        let mut child = list.first_child();
        while let Some(widget) = child {
            if widget.is::<gtk4::CheckButton>() {
                ticks.push(widget.clone());
            }
            child = widget.next_sibling();
        }
        let tick = ticks.get(1).cloned().expect("the second stream's tick");
        assert!(tick.is_mapped(), "a real click on the track menu opened it");
        real_click_centre(&tick);
        assert_eq!(
            source(0).tracks,
            vec![0, 1],
            "a real click on the second tick added its stream"
        );
        let menu = named(&window, "track-0");
        if let Some(popover) = menu
            .downcast_ref::<gtk4::MenuButton>()
            .and_then(|m| m.popover())
            .filter(|p| p.is_visible())
        {
            common::real_input::real_key(&window, "Escape");
            drain(Duration::from_millis(50), Duration::from_millis(400));
            assert!(!popover.is_visible(), "Escape closed the track menu");
        }

        real_click_centre(&named(&window, "remove-1"));
        assert_eq!(
            ui::session_handle().borrow().sources.len(),
            1,
            "a real click on 🗑 removed the row: \"{}\"",
            status(&window)
        );

        let before = status(&window);
        real_click_centre(&ui::play_button(&window).expect("the run bar's \u{25b6}"));
        assert!(
            ui::background::settle_for_test(Duration::from_secs(60)),
            "the run's worker answered"
        );
        common::settle();
        assert!(
            status(&window) != before && ui::running_step().is_none(),
            "a real click on \u{25b6} reached Prepare and its refusal closed the bar: \"{}\"",
            status(&window)
        );

        RAN.store(true, Ordering::SeqCst);
        app.quit();
    });
    assert!(RAN.load(Ordering::SeqCst), "the round never ran");
}
