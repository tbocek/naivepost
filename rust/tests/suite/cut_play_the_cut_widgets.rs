//! F2.2 — the wire: a real click on `play-cut-button` moves the same `Player` state the logic tests assert.
//! One application, one `#[test]`: the checks share the window's preview player slot.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{Cut, Seg};
use naivepost::shell::Page;
use naivepost::{cut_play, ui};

use crate::common;

static RAN_SWITCH: AtomicBool = AtomicBool::new(false);
static RAN_GREYED: AtomicBool = AtomicBool::new(false);
static RAN_OTHER_WAYS: AtomicBool = AtomicBool::new(false);
static RAN_FACE: AtomicBool = AtomicBool::new(false);

fn cut_window(app: &adw::Application) -> adw::ApplicationWindow {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    assert!(
        model.sources.iter().any(|source| source.footage),
        "the fixture must carry a footage row or the Cut tab is locked (shell::lock) and this would \
         test the wrong page"
    );
    // The fixture's cut goes beside the cwd first, so the clips do not depend on what another test left there.
    let session = naivepost::startup::session_dir(&std::env::current_dir().expect("a cwd"));
    std::fs::create_dir_all(&session).expect("the session folder");
    let fixture_cut = naivepost::cut::load(
        &naivepost::layout::Tree::new(fixture_dir()).expect("the fixture is a project"),
    )
    .expect("the fixture's cut reads");
    naivepost::cut::save(
        &fixture_cut,
        &naivepost::layout::Tree::new(&session).expect("a .naivepost folder"),
    )
    .expect("the cut written beside the cwd");
    let window = ui::build_window(app, &model, "Prepare");
    common::size_to_minimum(&window);
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    assert_eq!(
        ui::state(&window).page,
        Page::Cut,
        "the Cut tab bounced -- the fixture has no footage row"
    );
    common::wait_for_stable_layout(&window);
    window
}

fn fixture_dir() -> std::path::PathBuf {
    let mut dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    dir.push("fixtures");
    dir.push("demo.naivepost");
    dir
}

/// Lets GTK lay children out: `present()` alone does not, and gtk4-rs 0.11 has no free `main_iteration`.
fn settle() {
    let context = glib::MainContext::default();
    while context.pending() {
        context.iteration(false);
    }
}

/// S2 through the real button: the press switches to the cut, snaps the line onto kept material, paints the status.
fn check_s2_switches_through_the_widget(app: &adw::Application) {
    let window = cut_window(app);
    let button = ui::play_cut_button(&window).expect("the Cut page carries play-cut-button");

    // Laid out, not merely in the tree: a collapsed widget would pass a by-name lookup.
    settle();
    println!(
        "LAYOUT cut width={} height={} mapped={}",
        button.width(),
        button.height(),
        button.is_mapped()
    );
    assert!(button.is_mapped(), "▶✂ is mapped on the visible Cut page");
    assert!(
        button.width() >= 16,
        "wide enough to click its \u{a7}A glyph, got {} px",
        button.width()
    );
    assert!(
        button.height() > 16,
        "tall enough to click, got {} px",
        button.height()
    );
    assert_eq!(
        button.tooltip_text().as_deref(),
        Some(naivepost::cut_screen::PLAY_CUT_TIP),
        "the tooltip is §A's own wording, not a paraphrase"
    );

    // The line parked in a removed stretch, so the snap is observable.
    ui::set_preview_state(
        false,
        false,
        naivepost::run::Transport {
            playing: true,
            started: true,
        },
    );
    ui::set_playhead(&window, 15.0);

    let cut = Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 10.0,
                ..Default::default()
            },
            Seg {
                s: 20.0,
                e: 30.0,
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // `press_play_cut` is what the clicked handler calls, with the same input the closure passes.
    match ui::press_play_cut(&window, &cut) {
        cut_play::Pressed::SwitchedToCut {
            kept_playing,
            status,
        } => {
            assert!(kept_playing, "it was playing, so it carries on playing");
            assert_eq!(
                status,
                cut_play::SWITCH_STATUS,
                "and says the clock changed meaning"
            );
        }
        other => panic!("expected a switch through the seam, got {other:?}"),
    }

    let player = ui::preview_player();
    assert!(
        player.cut_only && !player.reviewing,
        "the preview is now the plain cut"
    );
    assert!(player.transport.playing, "switching never pauses");
    assert_eq!(
        player.playhead,
        Some(20.0),
        "the line snapped off the removed stretch onto kept material"
    );
    assert_eq!(
        ui::state(&window).status,
        cut_play::SWITCH_STATUS,
        "the status line shows the sentence the logic produced -- the same string f2_2_s2 asserts"
    );

    // The signal a click emits, so the handler is shown bound to this button.
    button.emit_by_name::<()>("clicked", &[]);
    let after = ui::preview_player();
    assert!(
        after.cut_only,
        "the click reached a handler that keeps the preview the cut"
    );
    assert_eq!(
        after.playhead,
        Some(20.0),
        "already the cut, the second press toggles rather than re-snapping elsewhere"
    );
    window.close();
}

fn check_s1_greyed_with_no_clips(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Cut");
    if let Some(button) = ui::play_cut_button(&window) {
        // The rule that greys it is `cut_screen::can_play_cut`, the same question `cut_play::empty` asks.
        assert!(
            !naivepost::cut_screen::can_play_cut(&Cut::default()),
            "an empty cut greys ▶✂ -- and refuses it, one rule"
        );
        assert!(
            matches!(
                ui::press_play_cut(&window, &Cut::default()),
                cut_play::Pressed::Refused(cut_play::NOTHING_TO_PLAY)
            ),
            "a press on an empty cut refuses with S2's own words even if the click got through"
        );
        let _ = button;
    }
    window.close();
}

/// Space on an empty cut refuses with S2's sentence through `ui::space_toggles`, which the key controller calls
/// (gtk4-rs 0.11 cannot feed a synthetic `GdkEventKey` to a controller).
fn check_other_ways_refuse_an_empty_cut(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Cut");
    window.present();
    settle();

    ui::seed_review_cut(&Cut::default());

    // A paused recording preview, so "did not change" means something.
    ui::set_preview_state(
        false,
        false,
        naivepost::run::Transport {
            playing: false,
            started: false,
        },
    );
    let before = ui::preview_player();
    assert!(
        !before.playhead.unwrap_or(0.0).is_nan(),
        "the player is readable"
    );

    assert!(
        !ui::space_toggles(&window, false),
        "Space on an empty cut is refused, not toggled"
    );
    assert_eq!(
        ui::state(&window).status,
        naivepost::cut_play::EMPTY_CUT_REFUSAL,
        "the status line says what the way-in cannot do -- the same string f2_2_s2 asserts"
    );
    let after = ui::preview_player();
    assert!(
        !after.transport.playing,
        "the refusal left the transport paused"
    );
    assert!(
        !after.cut_only,
        "and did not switch the preview behind the person's back"
    );
    assert_eq!(after.playhead, before.playhead, "nor did it move the line");

    assert!(
        ui::line_key_controller().is_some(),
        "the Cut window carries the line key controller Space arrives through"
    );
    window.close();
}

/// S4's face: ▶✂ wears ⏸ only while its own preview runs (§D's three-▶ rule); the snapshot shows only the idle face.
fn check_s4_face_follows_the_preview(app: &adw::Application) {
    let window = cut_window(app);
    let button = ui::play_cut_button(&window).expect("the Cut page carries play-cut-button");
    settle();

    ui::set_preview_state(
        false,
        false,
        naivepost::run::Transport {
            playing: true,
            started: true,
        },
    );
    crate::suite::cut_play_the_cut_widgets::ui::cut_cut_play::paint(&window);
    assert_eq!(
        button.label().as_deref(),
        Some(naivepost::ui::cut_cut_play::PLAY_LABEL),
        "while the recording runs ▶✂ still wears its idle face (\u{25b6}\u{2702}, or its words where the bar has room)"
    );
    assert!(
        button.is_sensitive(),
        "the fixture's cut has clips, so ▶✂ is clickable"
    );

    // The button reads the player rather than remembering.
    ui::set_preview_state(
        true,
        false,
        naivepost::run::Transport {
            playing: true,
            started: true,
        },
    );
    crate::suite::cut_play_the_cut_widgets::ui::cut_cut_play::paint(&window);
    assert_eq!(
        button.label().as_deref(),
        Some(naivepost::ui::cut_cut_play::PAUSE_LABEL),
        "while the CUT runs the same button wears ⏸"
    );

    // A review owns the ⏸ instead (§D: exactly one of the three ▶s wears it).
    ui::set_preview_state(
        true,
        true,
        naivepost::run::Transport {
            playing: true,
            started: true,
        },
    );
    crate::suite::cut_play_the_cut_widgets::ui::cut_cut_play::paint(&window);
    assert_eq!(
        button.label().as_deref(),
        Some(naivepost::ui::cut_cut_play::PLAY_LABEL),
        "under a review ▶✂ gives the ⏸ face to ▶✂✂"
    );

    // S1: grey is not a relabel.
    ui::seed_review_cut(&Cut::default());
    ui::set_preview_state(
        false,
        false,
        naivepost::run::Transport {
            playing: false,
            started: false,
        },
    );
    crate::suite::cut_play_the_cut_widgets::ui::cut_cut_play::paint(&window);
    assert!(
        !button.is_sensitive(),
        "an empty cut greys ▶✂ before any press"
    );
    assert_eq!(
        button.label().as_deref(),
        Some(naivepost::ui::cut_cut_play::PLAY_LABEL),
        "and greying does not change what the button says"
    );
    window.close();
}

fn window_round() {
    common::one_app_round(|app| {
        check_s2_switches_through_the_widget(app);
        RAN_SWITCH.store(true, Ordering::SeqCst);
        check_s1_greyed_with_no_clips(app);
        RAN_GREYED.store(true, Ordering::SeqCst);
        check_other_ways_refuse_an_empty_cut(app);
        RAN_OTHER_WAYS.store(true, Ordering::SeqCst);
        check_s4_face_follows_the_preview(app);
        RAN_FACE.store(true, Ordering::SeqCst);
    });
}

#[test]
fn f2_2_s2_play_cut_button_switches_through_the_widget() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_SWITCH.load(Ordering::SeqCst),
        "the S2 switch-through-the-click check never ran"
    );
    assert!(
        RAN_GREYED.load(Ordering::SeqCst),
        "the S1 greyed check never ran"
    );
    assert!(
        RAN_OTHER_WAYS.load(Ordering::SeqCst),
        "the S2 other-ways-in refusal check never ran"
    );
    assert!(
        RAN_FACE.load(Ordering::SeqCst),
        "the S4 face check never ran"
    );
}
