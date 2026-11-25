//! §12-decisions#cut-and-effects entry 21, on the wire: a length the reader cannot spell prints its gap line in the
//! shell's log from the ▶ press (F0.7's door) while `P.policy.targetLengthSeconds` stays none.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::ui;

use crate::common;
use crate::suite::policy_live_harness as harness;
use common::{fake_audio_server, fixture_dir, settle, wait_until};

static RAN_GAP_DOOR: AtomicBool = AtomicBool::new(false);

/// The context: a length mentioned in words this build cannot spell in seconds, so the read lands as a gap.
const CONTEXT: &str = "make it the length of a train journey";

fn fresh_window(app: &adw::Application) -> adw::ApplicationWindow {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    settle();
    window
}

fn log_lines_from(mark: usize) -> Vec<String> {
    ui::window_logs()[mark..].to_vec()
}

/// Found by what it says, not by position: other lines land around it.
fn gap_line(lines: &[String]) -> Option<String> {
    lines
        .iter()
        .find(|line| line.contains("could not be read"))
        .cloned()
}

fn check_the_gap_line_prints_from_the_press_door(app: &adw::Application) {
    let _fixture = harness::fixture("gap-line");
    // A model that proposes nothing, so any target line on the log came from the program's own print site.
    let llm = harness::FakeLlm::start(vec![harness::chat("nothing to set")]);
    harness::point_at(&llm.url());
    let paths = naivepost::settings::from_environment().expect("the pinned settings folder");
    let mut conf = naivepost::settings::read(&paths).expect("settings read back");
    conf.audio_server = fake_audio_server();
    naivepost::settings::save(&paths, &conf).expect("the conf points at the audio fake");

    let window = fresh_window(app);
    let log_mark = ui::window_logs().len();
    ui::set_session_context(CONTEXT);

    ui::play_button(&window)
        .expect("the run bar has a \u{25b6}")
        .emit_by_name::<()>("clicked", &[]);
    // The derivation lands on the main loop after the step starts: wait for the line itself.
    wait_until("the press-derived gap line reached the log", || {
        gap_line(&log_lines_from(log_mark)).is_some()
    });
    let line = gap_line(&log_lines_from(log_mark)).expect("waited for it");
    assert!(
        line.contains("stays none"),
        "the line says what the number is left at: {line}"
    );
    assert_eq!(
        ui::window_policy::live_session_policy()
            .target_length_seconds
            .value,
        0.0,
        "P.policy.targetLengthSeconds: a length mentioned and unread leaves §10's none"
    );
    let lines = log_lines_from(log_mark);
    assert!(
        !lines.iter().any(|line| line.contains("read from")),
        "no line may claim a read that understood nothing: {lines:?}"
    );

    // The step is still running against the fake: the first ⏹ pauses, the second idles the bar so `close` works.
    for _ in 0..2 {
        ui::stop_button(&window)
            .expect("the run bar has a \u{23f9}")
            .emit_by_name::<()>("clicked", &[]);
        settle();
    }
    window.close();
    settle();
    RAN_GAP_DOOR.store(true, Ordering::SeqCst);
}

#[test]
fn sec_12_decisions_cut_and_effects_s21_the_gap_line_prints_from_the_press_door() {
    common::pin_private_cwd();
    common::one_app_round(check_the_gap_line_prints_from_the_press_door);
    assert!(
        RAN_GAP_DOOR.load(Ordering::SeqCst),
        "the press-door check never ran inside activate"
    );
}
