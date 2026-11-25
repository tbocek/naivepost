//! 05 S2b: while the model's cut streams in, the live line counts the segments its answer has closed so far.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;

use naivepost::llm_watch_leg::{self, Liveness, Probe};
use naivepost::ui;

use crate::common;

static RAN_COUNTED: AtomicBool = AtomicBool::new(false);

/// Once the streaming answer has closed a segment, the live line leads with the count and where the last one ends.
#[test]
fn f2_14_s2b_the_segments_an_answer_has_written_are_counted_while_it_streams() {
    common::pin_private_cwd();
    common::one_app_round(|app| {
        let project = naivepost::project::load(&common::fixture_dir()).expect("the fixture loads");
        let window = ui::build_window(app, &project, "Cut");
        window.present();
        common::settle();
        ui::cut_suggest_progress::clear_painted_for_test();
        // A one-minute run; the call thinks, then writes two segments in compact JSON and is still writing.
        ui::cut_suggest_model_run::start_progress(60.0);
        let probe = Probe::new();
        let writing = probe.clone();
        let answer = llm_watch_leg::guarded(
            &Liveness::streamed(ui::cut_suggest_model_run::STEP),
            &probe,
            &|| false,
            &naivepost::server_leg::LetGo::new(),
            move || {
                writing.byte();
                writing.wrote(&"x".repeat(500), true);
                for piece in [
                    "{\"segments\":[",
                    "{\"start\":3,\"end\":19},",
                    "{\"start\":24,\"end\":40},",
                    "{\"start\":4",
                ] {
                    writing.byte();
                    writing.wrote(piece, false);
                }
                std::thread::sleep(std::time::Duration::from_millis(2500));
                Ok::<_, String>("done")
            },
        );
        assert_eq!(answer, Ok("done"));
        common::settle();
        let painted = ui::cut_suggest_progress::painted_for_test();
        let head = naivepost::cut_suggest::progress(2, 40.0, 60.0);
        let reading = painted
            .iter()
            .find(|progress| progress.line.contains(" written, "))
            .unwrap_or_else(|| panic!("a live reading was painted: {painted:?}"));
        assert!(
            reading
                .line
                .starts_with(&format!("{head} \u{2014} 500 B thought, ")),
            "the line leads with what the answer has closed so far: {}",
            reading.line
        );
        assert!(
            !reading.pulsing && (reading.fraction - 40.0 / 60.0).abs() < 1e-9,
            "the bar stands where the last closed segment ends: {reading:?}"
        );
        RAN_COUNTED.store(true, Ordering::SeqCst);
        window.close();
    });
    assert!(RAN_COUNTED.load(Ordering::SeqCst));
}
