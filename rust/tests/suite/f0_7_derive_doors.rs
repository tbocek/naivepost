//! F0.7 — the one door the derivation runs behind: a press of ▶. Typing asks no model.
//!
//! `tests/suite/policy_derive.rs` proves the rules (S1 defaults, S2 the request's shape, S3 validation,
//! S4 what gets stored). What it cannot pin is the header line of §F0.7: "Runs after the User Context
//! changes, on the next ▶". The ▶ door has a widget test here — a press derives a context nobody derived
//! from, once, and says the result in the log.
//!
//! One application, one `connect_activate`, one `#[test]`: the check mutates process-shared state (this
//! window's live session policy, the settings folder), so it reports through a flag its test asserts on.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use crate::suite::policy_live_harness as harness;
use adw::prelude::*;
use common::{fake_audio_server, fixture_dir, settle, wait_until};
use naivepost::project::Origin;
use naivepost::ui;

static RAN_PRESS_DOOR: AtomicBool = AtomicBool::new(false);

/// The context every check types: words the model can answer with one field, so an assertion about the
/// stored value says the derivation ran rather than that a default happened to match.
const CONTEXT: &str = "cut on the words, not the model";

/// A fake policy model at the Settings address answering `cutMode` = words, and the loopback audio fake, so a
/// real ▶ reaches the step body instead of refusing at F1.1's preflight.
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

/// ▶ must never run a step on a policy that lags what the person just typed, and the derivation it makes is
/// said in the log (S4): a field, its value and the model's reason, so what was decided is visible without
/// a form. The tracker is what keeps the door free on every later press: an unchanged context asks once.
fn check_the_next_press_derives_once(app: &adw::Application) {
    let _fixture = harness::fixture("press-door");
    let llm = serve_policy_and_audio();

    let window = fresh_window(app);
    let log_mark = ui::window_logs().len();
    ui::set_session_context(CONTEXT);
    assert_eq!(llm.drained(), 0, "typing alone asks nothing");

    let play = ui::play_button(&window).expect("the run bar has a \u{25b6}");
    play.emit_by_name::<()>("clicked", &[]);
    // The derivation is queued ahead of the step body but lands on the main loop, so wait for the fact
    // rather than for a guess of how many turns it takes.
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
    // §F0.7 S4: the derived value is SAID, with its field, its value and its `because` — the log is where
    // what the model decided is visible, since there is no form to open.
    let lines = ui::window_logs()[log_mark..].to_vec();
    assert!(
        lines.iter().any(|line| line.contains("cutMode")
            && line.contains("words")
            && line.contains(CONTEXT)),
        "the derivation said what it set: {lines:?}"
    );

    // Leave the bar idle the way a person would, then press again over the SAME context: the tracker
    // says it is current, so the second press costs no request.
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

    // Whatever the step did with the fake server, the bar must be left idle for the next check.
    ui::stop_button(&window)
        .expect("the run bar has a \u{23f9}")
        .emit_by_name::<()>("clicked", &[]);
    settle();
    window.close();
    settle();
}

// ---------------------------------------------------------------------------
// the round: ONE application, so the door runs inside a single `connect_activate` and reports
// through its flag.
// ---------------------------------------------------------------------------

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
