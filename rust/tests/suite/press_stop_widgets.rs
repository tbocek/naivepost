//! §03-shell F0.3 Press ⏹ through the widget: the click is forwarded to `RunBar::press_stop` (00-principles §5).

use crate::common;
use adw::prelude::*;
use common::fixture_dir;
use naivepost::run;
use naivepost::ui;

/// Both scenarios run inside one `activate`, in order: ⏹'s meaning depends on what the press before it did.
fn window_round() {
    static ONCE: std::sync::Once = std::sync::Once::new();

    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            // §S5's preflight runs before any stage, so the Prepare presses below need an audio.cpp.
            crate::common::serve_fake_audio();
            APP.with(|held| *held.borrow_mut() = Some(app.clone()));
            stops_a_run(app);
            says_nothing_when_there_is_nothing_to_stop(app);
            stops_the_playing_cut_preview_through_the_button();
            RAN_PLAY.store(true, std::sync::atomic::Ordering::SeqCst);
            RAN.store(true, std::sync::atomic::Ordering::SeqCst);
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
}

static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_PLAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

thread_local! {
    static APP: std::cell::RefCell<Option<adw::Application>> = const { std::cell::RefCell::new(None) };
}

/// S1 through a genuinely playing preview: ⏹ must stop the player, not only write a status line.
fn stops_the_playing_cut_preview_through_the_button() {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    // Cut owns a preview (`transport_for` answers Some there), so this is the page where S1 applies.
    let window = ui::build_window(
        &APP.with(|held| held.borrow().clone())
            .expect("the round's application"),
        &model,
        "Cut",
    );
    window.present();

    ui::set_preview_state(
        true,
        false,
        naivepost::run::Transport {
            playing: true,
            started: true,
        },
    );
    assert!(
        ui::preview_player().transport.playing,
        "the fixture really has the preview playing"
    );

    let stop = ui::stop_button(&window).expect("⏹ exists on the Cut page's run bar");
    stop.emit_clicked();

    assert!(
        !ui::preview_player().transport.playing,
        "⏹ stopped the player, not just the sentence: {:?}",
        ui::preview_player().transport
    );
    // No run behind the player, so nothing to fall through to: the line reads "playback stopped".
    assert_eq!(
        ui::state(&window).status,
        run::PLAYBACK_STOPPED,
        "S1's own sentence reaches the status line"
    );
    window.close();
}

#[test]
fn f0_3_s1_pressing_stop_while_the_cut_preview_plays_stops_the_player() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_PLAY.load(std::sync::atomic::Ordering::SeqCst),
        "the playing-preview ⏹ check never ran"
    );
}

/// S1 → S3: ▶ starts a run, ⏹ ends it, and the status reads "stopping…" rather than the run's progress.
fn stops_a_run(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    let play = ui::play_button(&window).expect("play button");
    let stop = ui::stop_button(&window).expect("F0.3 puts a ⏹ in the run bar");

    assert!(
        !stop.is_sensitive(),
        "with no run and no preview, ⏹ is not sensitive"
    );

    // The run stays open until the window takes the worker's answer, which needs the main loop to turn.
    play.emit_clicked();
    assert_eq!(
        ui::running_step(),
        Some(run::Step::Prepare),
        "the press opened Prepare's run"
    );
    assert!(
        stop.is_sensitive(),
        "S3: with a run under way ⏹ must be sensitive"
    );

    stop.emit_clicked();
    assert_eq!(
        ui::state(&window).status,
        run::STOPPING,
        "one press of ⏹ brings the run down and says so"
    );
    // ⏹ only marks the run stopped; the walk ends at its next checkpoint and closes on the worker's answer.
    assert_eq!(
        ui::running_step(),
        Some(run::Step::Prepare),
        "the stop is said at once; the run unwinds on the worker"
    );
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );
    assert_eq!(
        ui::running_step(),
        None,
        "the run closed once its walk had unwound"
    );
    window.close();
}

/// S2: a fresh window has no run, so ⏹ leaves the status line as it was.
fn says_nothing_when_there_is_nothing_to_stop(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Produce");
    window.present();

    let stop = ui::stop_button(&window).expect("⏹ exists on every page's run bar");
    let before = ui::state(&window).status.clone();
    assert!(
        !stop.is_sensitive(),
        "nothing to end, so ⏹ draws insensitive"
    );
    // Fire it anyway: even forced, S2 changes nothing.
    stop.emit_clicked();
    assert_eq!(
        ui::state(&window).status,
        before,
        "S2: a press with no run says nothing and clears nothing"
    );
    window.close();
}

#[test]
fn f0_3_pressing_the_stop_button_goes_through_the_bar() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the ⏹ checks never ran"
    );
}
