//! F1.1 S5 (§04-prepare): an audio.cpp that does not answer refuses the run, and nothing says it answered.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::common;
use adw::prelude::*;
use naivepost::project::{Project, Source};
use naivepost::ui;

fn video(at: &std::path::Path) {
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x240:rate=10:duration=2",
        ])
        .args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=2",
            "-shortest",
        ])
        .arg(at)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the test video was written");
}

fn shown_log(window: &adw::ApplicationWindow) -> String {
    let view = ui::log_paint::log_view(window).expect("the window has its log view");
    let buffer = view.buffer();
    buffer
        .text(&buffer.start_iter(), &buffer.end_iter(), false)
        .to_string()
}

fn turn_until(wait: Duration, done: impl Fn() -> bool) -> bool {
    let until = Instant::now() + wait;
    let context = glib::MainContext::default();
    while Instant::now() < until {
        if done() {
            return true;
        }
        context.iteration(false);
        std::thread::sleep(Duration::from_millis(5));
    }
    done()
}

/// F1.1 S5: with nothing answering at audio.cpp's address the refusal is the line, and nothing says it answered
/// (2026-11-28: "audio.cpp answered in 0.0 s" stood right before "audio.cpp is not answering").
#[test]
fn f1_1_s5_audio_cpp_that_does_not_answer_is_never_said_to_have_answered() {
    static RAN: AtomicBool = AtomicBool::new(false);
    common::one_app_round(|app| {
        let root = common::temp_dir_created("f11-dead-audio");
        let dir = naivepost::startup::session_dir(&root);
        std::fs::create_dir_all(dir.join("sources")).expect("sources folder");
        std::env::set_current_dir(&root).expect("cwd pinned");
        let name = "2026-10-25 10-28-46.mkv";
        video(&dir.join("sources").join(name));
        let config = root.join("config");
        let paths = naivepost::settings::Paths {
            config_dir: config.join("naivepost"),
            data_dir: config.join("data"),
        };
        // A port nothing listens on: taken, then let go.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|listener| listener.local_addr())
            .expect("a free port")
            .port();
        let mut conf = naivepost::settings::Conf::default();
        conf.audio_server = format!("http://127.0.0.1:{port}");
        naivepost::settings::save(&paths, &conf).expect("conf written");
        unsafe { std::env::set_var("XDG_CONFIG_HOME", &config) };
        let project = Project {
            sources: vec![Source {
                path: format!("project:sources/{name}"),
                footage: true,
                ..Source::default()
            }],
            ..Project::default()
        };
        let window = ui::build_window(app, &project, "Prepare");
        window.present();
        ui::window::log_expander(&window)
            .expect("the log expander")
            .set_expanded(true);
        ui::play_button(&window).expect("▶").emit_clicked();
        assert!(
            turn_until(Duration::from_secs(60), || ui::running_step().is_none()
                && shown_log(&window).contains("audio.cpp is not answering")),
            "the run was refused and closed; on screen: {}",
            shown_log(&window)
        );
        let after = shown_log(&window);
        assert!(
            after.contains("audio.cpp is not answering"),
            "the refusal is said: {after}"
        );
        assert!(
            !after.contains("audio.cpp answered in"),
            "nothing answered, so nothing says it did: {after}"
        );
        window.close();
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst), "the round never ran");
}
