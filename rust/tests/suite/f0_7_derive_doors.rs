//! F0.7: the derivation runs behind one door, a press of ▶; typing asks no model.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use crate::suite::policy_live_harness as harness;
use adw::prelude::*;
use common::{fake_audio_server, fixture_dir, settle, wait_until};
use naivepost::project::Origin;
use naivepost::ui;

static RAN_PRESS_DOOR: AtomicBool = AtomicBool::new(false);

/// Words the model answers with one field, so the stored value proves the derivation ran.
const CONTEXT: &str = "cut on the words, not the model";

/// A fake policy model answering `cutMode` = words, plus the audio fake so ▶ passes F1.1's preflight.
fn serve_policy_and_audio() -> harness::FakeLlm {
    let llm = harness::FakeLlm::start(vec![
        harness::set_policy("cutMode", "words", CONTEXT),
        harness::chat("done"),
    ]);
    harness::point_at(&llm.url());
    let paths = naivepost::settings::from_environment().expect("the pinned settings folder");
    let mut conf = naivepost::settings::read(&paths).expect("settings read back");
    conf.audio_server = fake_audio_server();
    naivepost::settings::save(&paths, &conf).expect("the conf points at the audio fake");
    llm
}

fn fresh_window(app: &adw::Application) -> adw::ApplicationWindow {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    settle();
    window
}

/// A press derives once and says it in the log (S4); an unchanged context asks no second time.
fn check_the_next_press_derives_once(app: &adw::Application) {
    let _fixture = harness::fixture("press-door");
    let llm = serve_policy_and_audio();

    let window = fresh_window(app);
    let log_mark = ui::window_logs().len();
    ui::set_session_context(CONTEXT);
    assert_eq!(llm.drained(), 0, "typing alone asks nothing");

    let play = ui::play_button(&window).expect("the run bar has a \u{25b6}");
    play.emit_by_name::<()>("clicked", &[]);
    // The derivation lands on the main loop: wait for the fact, not a guess of turns.
    wait_until(
        "after the press the policy answers the context the step is about to use",
        || !ui::derive_owed(CONTEXT),
    );
    assert!(llm.drained() >= 1, "the model was asked over the wire");
    assert_eq!(
        ui::window_policy::live_session_policy().cut_mode.origin,
        Origin::Model,
        "and what landed is the model's answer, stored with its source"
    );
    let lines = ui::window_logs()[log_mark..].to_vec();
    assert!(
        lines.iter().any(|line| line.contains("cutMode")
            && line.contains("words")
            && line.contains(CONTEXT)),
        "the derivation said what it set: {lines:?}"
    );

    // Stop, then press again over the same context: the tracker says it is current, so no request.
    ui::stop_button(&window)
        .expect("the run bar has a \u{23f9}")
        .emit_by_name::<()>("clicked", &[]);
    settle();
    play.emit_by_name::<()>("clicked", &[]);
    settle();
    assert_eq!(
        llm.drained(),
        0,
        "§F0.7: an unchanged context re-derives nothing — the door is free on every later press"
    );

    ui::stop_button(&window)
        .expect("the run bar has a \u{23f9}")
        .emit_by_name::<()>("clicked", &[]);
    settle();
    window.close();
    settle();
}

fn doors_round() {
    common::one_app_round(|app| {
        check_the_next_press_derives_once(app);
        RAN_PRESS_DOOR.store(true, Ordering::SeqCst);
    });
}

#[test]
fn f0_7_s2_the_next_press_derives_a_context_nobody_derived_from() {
    common::pin_private_cwd();
    doors_round();
    assert!(
        RAN_PRESS_DOOR.load(Ordering::SeqCst),
        "the \u{25b6} door check never ran"
    );
}
