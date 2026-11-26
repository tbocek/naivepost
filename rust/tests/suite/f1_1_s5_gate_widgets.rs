//! F1.1 S5 — the audio.cpp preflight through the real ▶ button: a dead conf port is refused at the screen, on the
//! run's worker with the bar open. Its own binary: `XDG_CONFIG_HOME` is process-wide.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::footage;
use naivepost::layout::Tree;
use naivepost::project::Project;
use naivepost::{prepare_run, run, ui};

/// The ▶ handler resolves the project through `startup::session_dir(current_dir())` at press time.
fn pin_session(tag: &str) -> (PathBuf, Tree) {
    let root = std::env::temp_dir().join(format!("naivepost-f11s5w-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = naivepost::startup::session_dir(&root);
    std::fs::create_dir_all(&dir).expect("session folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the session root");
    let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
    (root, tree)
}

fn dead_port() -> String {
    "http://127.0.0.1:1".to_string()
}

/// `AUDIOCPP_SERVER` is cleared so the refusal is provably about the address the conf names.
fn point_audio_at(url: &str) {
    unsafe {
        std::env::remove_var("AUDIOCPP_SERVER");
        std::env::remove_var("NAIVEPOST_TTS_URL");
    }
    let config = std::env::temp_dir().join(format!("np-f11s5w-cfg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&config);
    let paths = naivepost::settings::Paths {
        config_dir: config.join("naivepost"),
        data_dir: config.join("data"),
    };
    let mut conf = naivepost::settings::Conf::default();
    conf.audio_server = url.to_string();
    naivepost::settings::save(&paths, &conf).expect("the conf points at the dead port");
    unsafe { std::env::set_var("XDG_CONFIG_HOME", &config) };
}

#[test]
fn f1_1_s5_a_press_with_no_audio_server_refuses_through_the_button() {
    static RAN: AtomicBool = AtomicBool::new(false);

    // The conf is process-wide, so it goes up before the window exists and stays up for the press.
    let dead = dead_port();
    point_audio_at(&dead);

    let app = adw::Application::builder()
        .application_id(ui::APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| {
        check_the_press_is_refused_at_the_screen(app, &dead);
        RAN.store(true, Ordering::SeqCst);
        app.quit();
    });
    app.run_with_args::<String>(&[]);

    assert!(RAN.load(Ordering::SeqCst), "the refusal check never ran");
}

/// One footage source: enough for S1 to pass, so any refusal can only be S5's.
fn check_the_press_is_refused_at_the_screen(app: &adw::Application, dead: &str) {
    let (_keep, tree) = pin_session("dead");
    // An uncleared `state.txt` would arm the next press in this process (F0.3) and its restart notice.
    std::fs::create_dir_all(tree.describe_dir("lecture")).expect("describe dir");
    std::fs::write(tree.describe_state("lecture"), b"halfway\n").expect("state.txt");
    let model = Project {
        sources: vec![footage("project:sources/lecture.mkv")],
        ..Project::default()
    };
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    let play = ui::play_button(&window).expect("the run bar has a ▶");
    let before_tooltip = ui::play_tooltip(&window);
    assert_eq!(
        before_tooltip.as_deref(),
        Some(run::PLAY_TOOLTIP),
        "an idle ▶ says what §2 makes it say"
    );
    play.emit_clicked();
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );

    let why = prepare_run::preflight_error(false, false, false, false, false).expect("a sentence");
    assert_eq!(
        ui::state(&window).status,
        why,
        "the status line carries §S5's refusal, from the port {dead}"
    );
    let logs = ui::window_logs();
    assert!(
        logs.contains(&format!("!!! {why}")),
        "the log says which server was missing: {logs:?}"
    );
    // S4 has already spoken, so the refusal lands after the opening lines rather than replacing them.
    let opening = logs
        .iter()
        .position(|line| line == ">>> prepare: 1 input file(s)")
        .unwrap_or_else(|| panic!("S4's opening line is missing from this press: {logs:?}"));
    let refused_at = logs
        .iter()
        .rposition(|line| line == &format!("!!! {why}"))
        .expect("the refusal line is in the log");
    assert!(
        refused_at > opening,
        "the preflight answers after the inputs are logged, before any phase runs: {logs:?}"
    );
    assert_eq!(
        naivepost::ui::run_close::last_run_step_for_test(),
        Some(run::Step::Prepare),
        "the press opened the bar before the preflight was asked"
    );
    assert_eq!(
        ui::running_step(),
        None,
        "and the refused preflight closed it again"
    );
    assert_eq!(
        ui::state(&window).status,
        why,
        "and the sentence is still the row's last word after every repaint the press made"
    );
}
