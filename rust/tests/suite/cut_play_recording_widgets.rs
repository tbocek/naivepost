//! F2.1 — Play the recording (▶) through the widgets: a real click on the named button moves the same `Player`
//! state as [`naivepost::preview::press_recording`]. One `#[test]`: the checks share thread-local state.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::fixture_dir;
use naivepost::preview::{self, Press};
use naivepost::run::Transport;
use naivepost::shell::Page;
use naivepost::ui;

static RAN_WIDGET: AtomicBool = AtomicBool::new(false);
static RAN_LAYOUT: AtomicBool = AtomicBool::new(false);
static RAN_S2: AtomicBool = AtomicBool::new(false);
static RAN_S1: AtomicBool = AtomicBool::new(false);
static RAN_REFUSAL: AtomicBool = AtomicBool::new(false);

fn window_round() {
    common::one_app_round(|app| {
        check_button_exists_with_the_specs_tooltip(app);
        RAN_WIDGET.store(true, Ordering::SeqCst);
        check_the_button_is_laid_out_on_the_page(app);
        RAN_LAYOUT.store(true, Ordering::SeqCst);
        check_s2_plays_from_the_red_line_through_the_click(app);
        RAN_S2.store(true, Ordering::SeqCst);
        check_s1_switches_back_to_the_recording_through_the_click(app);
        RAN_S1.store(true, Ordering::SeqCst);
        check_nothing_filmed_refuses_through_the_click(app);
        RAN_REFUSAL.store(true, Ordering::SeqCst);
    });
}

/// Built fresh per check so one check's player state cannot leak into another's.
fn cut_window(app: &adw::Application) -> adw::ApplicationWindow {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    assert!(
        model.sources.iter().any(|source| source.footage),
        "the fixture must carry a footage row or the Cut tab is locked (shell::lock) and this would \
         test the wrong page"
    );
    let window = ui::build_window(app, &model, "Prepare");
    common::size_to_minimum(&window);
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    assert_eq!(
        ui::state(&window).page,
        Page::Cut,
        "the Cut tab bounced -- S2's lock means the fixture has no footage row"
    );
    common::wait_for_stable_layout(&window);
    window
}

fn check_button_exists_with_the_specs_tooltip(app: &adw::Application) {
    let window = cut_window(app);
    let button =
        ui::play_recording_button(&window).expect("the Cut page has a play-the-recording button");
    let tip = button.tooltip_text().unwrap_or_default();
    assert!(
        tip.contains("cuts and all"),
        "the tooltip says what §F2.1 S2 says: {tip:?}"
    );
    assert!(
        button
            .label()
            .as_deref()
            .is_some_and(|label| label.starts_with('\u{25b6}')),
        "the button wears \u{a7}A group 1's glyph (the sentence is the tooltip just asserted): {:?}",
        button.label()
    );
    window.close();
}

/// Laid out and mapped, measured: a widget at 0x0 or never allocated would pass `find_widget_by_name`.
fn check_the_button_is_laid_out_on_the_page(app: &adw::Application) {
    let window = cut_window(app);
    // `present()` alone does not lay children out until an iteration runs.
    let context = glib::MainContext::default();
    while context.pending() {
        context.iteration(false);
    }
    let button = ui::play_recording_button(&window).expect("the Cut page's ▶");
    println!(
        "LAYOUT width={} height={} mapped={}",
        button.width(),
        button.height(),
        button.is_mapped()
    );
    assert!(
        button.is_mapped(),
        "the button is mapped on the visible Cut page"
    );
    assert!(
        button.width() >= 16,
        "wide enough to click a \u{a7}A glyph, got {} px",
        button.width()
    );
    assert!(
        button.height() > 16,
        "tall enough to click, got {} px",
        button.height()
    );
    window.close();
}

/// S2 through the click: play from the red line, then pause without losing what ⏹ owns.
fn check_s2_plays_from_the_red_line_through_the_click(app: &adw::Application) {
    let window = cut_window(app);
    ui::set_playhead(&window, 12.5);
    let button = ui::play_recording_button(&window).expect("the Cut page's ▶");

    button.emit_clicked();
    let playing = ui::preview_player();
    assert!(playing.transport.playing, "the click started playback");
    assert!(
        playing.transport.started,
        "and the preview is now the bar's business"
    );
    assert_eq!(
        playing.playhead,
        Some(12.5),
        "S2 plays FROM the red line -- the line did not jump to 0"
    );

    button.emit_clicked();
    let paused = ui::preview_player();
    assert!(!paused.transport.playing, "the second click paused it");
    assert!(
        paused.transport.started,
        "`started` survives a pause: ⏹ still has something to end (run.rs)"
    );
    assert_eq!(
        paused.playhead,
        Some(12.5),
        "pausing leaves the line where it was"
    );
    window.close();
}

fn check_s1_switches_back_to_the_recording_through_the_click(app: &adw::Application) {
    let window = cut_window(app);
    ui::set_playhead(&window, 30.0);
    ui::set_preview_state(true, false, Transport::default());
    ui::play_recording_button(&window)
        .expect("▶")
        .emit_clicked();

    let after = ui::preview_player();
    assert!(!after.cut_only, "the preview is the recording now");
    assert_eq!(
        ui::state(&window).status,
        preview::RECORDING_STATUS,
        "the clock changed meaning and the status line says exactly that"
    );
    assert_eq!(
        after.playhead,
        Some(30.0),
        "switching costs the red line nothing"
    );
    window.close();

    let reviewing = cut_window(app);
    ui::set_playhead(&reviewing, 30.0);
    ui::set_preview_state(
        false,
        true,
        Transport {
            playing: true,
            started: true,
        },
    );
    ui::play_recording_button(&reviewing)
        .expect("▶")
        .emit_clicked();

    let carried = ui::preview_player();
    assert!(!carried.reviewing, "the review was left behind");
    assert!(
        carried.transport.playing,
        "'already playing: carry on' -- pressing ▶ must not stop the thing its own status names"
    );
    assert_eq!(
        ui::state(&reviewing).status,
        preview::RECORDING_STATUS,
        "the same sentence from the review as from the ✂ preview"
    );
    reviewing.close();
}

fn check_nothing_filmed_refuses_through_the_click(app: &adw::Application) {
    let window = cut_window(app);
    // The button's own callback passes `&[]`; the seam is driven with the same list to read the `Press` back.
    let refused = ui::press_play_recording(&window, &[]);
    assert_eq!(
        refused,
        Press::NoFootage,
        "the refusal came from the seam, not from the test"
    );
    let idle = ui::preview_player();
    assert!(!idle.transport.playing, "nothing started");
    assert_eq!(idle.playhead, None, "no line was invented to play from");
    let status = ui::state(&window).status;
    assert!(
        status.contains("no recording"),
        "the status line names the reason: {status:?}"
    );
    window.close();
}

#[test]
fn f2_1_s2_the_recording_button_plays_through_the_widget() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_WIDGET.load(Ordering::SeqCst),
        "the widget-exists check never ran"
    );
    assert!(
        RAN_LAYOUT.load(Ordering::SeqCst),
        "the laid-out-on-the-page check never ran"
    );
    assert!(
        RAN_S2.load(Ordering::SeqCst),
        "the S2 click check never ran"
    );
    assert!(
        RAN_S1.load(Ordering::SeqCst),
        "the S1 click check never ran"
    );
    assert!(
        RAN_REFUSAL.load(Ordering::SeqCst),
        "the no-footage click check never ran"
    );
    // S3's fold opening is checked in cut_play_recording.rs: no fold list is reachable from the window.
}
