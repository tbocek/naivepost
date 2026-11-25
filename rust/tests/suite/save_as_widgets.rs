//! §03-shell F0.10 Save as through the widgets — Save only asks [`naivepost::save_as`]: a click opens the
//! dialog or is refused, never saves.

use crate::common;
use adw::prelude::*;
use common::fixture_dir;
use naivepost::save_as;
use naivepost::ui;

/// One GTK application per test binary; each check records that it ran, so one that never ran fails.
fn window_round() {
    common::one_app_round(|app| {
        check_save_offers_the_project(app);
        RAN_OFFER.store(true, std::sync::atomic::Ordering::SeqCst);
        check_refused_during_a_run(app);
        RAN_REFUSED.store(true, std::sync::atomic::Ordering::SeqCst);
    });
}

static RAN_OFFER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_REFUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// S2: the button carries §1's tooltip and opens the chooser, which a headless test never answers.
#[test]
fn f0_10_s2_the_save_button_offers_the_project_for_naming() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_OFFER.load(std::sync::atomic::Ordering::SeqCst),
        "the Save check never ran"
    );
}

#[test]
fn f0_10_s1_save_is_refused_while_a_run_is_on() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_REFUSED.load(std::sync::atomic::Ordering::SeqCst),
        "the refused-during-a-run check never ran"
    );
}

fn check_save_offers_the_project(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    let save_ = ui::save_button(&window).expect("the header bar has a Save button");
    assert_eq!(
        ui::save_tooltip(&window).as_deref(),
        Some("Save this project to a file"),
        "badge 3 of §1's header bar"
    );

    save_.emit_clicked();
    assert_eq!(
        ui::state(&window).status,
        "",
        "opening a dialog says nothing"
    );
}

fn check_refused_during_a_run(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    // F0.5 S4 closes what a single-step press opens, so the busy state is stood up with `start_run`.
    ui::play_button(&window)
        .expect("the run bar has a ▶")
        .emit_clicked();
    if let (Some(bar), Some(queue)) = (ui::run_bar(&window), ui::run_queue(&window)) {
        naivepost::runqueue::start_run(
            &mut bar.borrow_mut(),
            &mut queue.borrow_mut(),
            &mut naivepost::exchanges::RunLog::new(),
            naivepost::run::Step::Prepare,
            naivepost::run::snapshot_sources(&model),
        );
    }
    ui::save_button(&window)
        .expect("the header bar has a Save button")
        .emit_clicked();
    assert_eq!(ui::state(&window).status, save_as::RUN_REFUSAL);
}
