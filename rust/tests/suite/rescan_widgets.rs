//! §03-shell F0.11 Rescan through the widgets — the header bar's ⟳ only calls [`naivepost::rescan`] and draws the
//! answer: a click names the dropped row and says "rescanned".

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::fixture_dir;
use naivepost::rescan;
use naivepost::ui;

/// One GTK application per test binary; the check records that it ran, so one that never ran fails.
fn window_round() {
    common::one_app_round(|app| {
        check_rescan(app);
        RAN.store(true, Ordering::SeqCst);
    });
}

static RAN: AtomicBool = AtomicBool::new(false);
static OK: AtomicBool = AtomicBool::new(false);

fn check_rescan(app: &adw::Application) {
    // The fixture names one source and ships no file for it, so the scan has something to drop.
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    let button = ui::rescan_button(&window).expect("the header bar has a Rescan button");
    assert_eq!(
        ui::rescan_tooltip(&window).as_deref(),
        Some("Rescan inputs and outputs"),
        "§1's wording for badge 8"
    );

    button.emit_clicked();

    assert_eq!(ui::state(&window).status, rescan::RESCANNED);
    // `window_logs` accumulates across checks in this binary, so the line is looked for, not counted.
    assert!(
        ui::window_logs()
            .iter()
            .any(|line| line == "!!! dropped project:sources/lecture.mkv -- it is no longer there"),
        "S1 names the row it dropped: {:?}",
        ui::window_logs()
    );
    OK.store(true, Ordering::SeqCst);
}

#[test]
fn f0_11_s1_rescanning_the_window_names_what_it_dropped() {
    common::pin_private_cwd();
    window_round();
    assert!(RAN.load(Ordering::SeqCst), "the application never ran");
    assert!(OK.load(Ordering::SeqCst), "the check never finished");
}
