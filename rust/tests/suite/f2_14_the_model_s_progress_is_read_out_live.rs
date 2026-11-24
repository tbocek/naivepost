//! 05 F2.14 (2026-11-22, the person chose it): while the model's cut is out, the run's status line says how far it has
//! got — how much it has thought, how much it has written, how long it has been — every few seconds, and the bar
//! pulses. First rewrite: the bar moved only when a round of the answer was complete, so a model thinking for minutes
//! looked the same as a stuck one.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;

use naivepost::llm_live::{self, Reading};
use naivepost::llm_watch_leg::{self, Liveness, Probe};
use naivepost::ui;

use crate::common;

static RAN: AtomicBool = AtomicBool::new(false);

#[test]
fn f2_14_the_reading_says_what_was_thought_and_written() {
    let head = naivepost::cut_suggest::THINKING_STATUS;
    assert_eq!(
        llm_live::line(
            head,
            &Reading {
                thought: 0,
                answered: 0,
                seconds: 7
            }
        ),
        format!("{head} \u{2014} 7s in")
    );
    assert_eq!(
        llm_live::line(
            head,
            &Reading {
                thought: 14_500,
                answered: 300,
                seconds: 130
            }
        ),
        format!("{head} \u{2014} 14.1 kB thought, 300 B written, 2m10s in")
    );
}

#[test]
fn f2_14_the_cut_call_in_flight_is_read_out_on_the_status_line() {
    common::pin_private_cwd();
    common::one_app_round(|app| {
        let project = naivepost::project::load(&common::fixture_dir()).expect("the fixture loads");
        let window = ui::build_window(app, &project, "Cut");
        window.present();
        common::settle();
        ui::cut_suggest_progress::clear_painted_for_test();
        // A call that thinks for 3 s, a little at a time, as a streamed reply arrives.
        let probe = Probe::new();
        let writing = probe.clone();
        let answer = llm_watch_leg::guarded(
            &Liveness::streamed(ui::cut_suggest_model_run::STEP),
            &probe,
            &|| false,
            &naivepost::server_leg::LetGo::new(),
            move || {
                for _ in 0..30 {
                    writing.byte();
                    writing.wrote(&"x".repeat(100), true);
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                Ok::<_, String>("done")
            },
        );
        assert_eq!(answer, Ok("done"));
        common::settle();
        let painted = ui::cut_suggest_progress::painted_for_test();
        let reading = painted
            .iter()
            .find(|progress| progress.line.contains(" thought, "))
            .unwrap_or_else(|| panic!("a live reading was painted: {painted:?}"));
        assert!(reading.pulsing, "the bar pulses while the model thinks");
        assert!(
            reading
                .line
                .starts_with(naivepost::cut_suggest::THINKING_STATUS)
                && reading.line.contains("0 B written"),
            "{}",
            reading.line
        );
        RAN.store(true, Ordering::SeqCst);
        window.close();
    });
    assert!(RAN.load(Ordering::SeqCst));
}
