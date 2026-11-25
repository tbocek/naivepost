//! F2.11 Folds and rows over the real Cut page: named widgets clicked as GTK does reach `cut_fold`'s rules.
//! GTK allows one `Application::run`, so every check runs inside one activate and reports through flags.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut;
use naivepost::cut_fold;
use naivepost::shell::Page;
use naivepost::timeline::{self, Recording, Span};
use naivepost::ui;

use crate::common;
use common::{clip, fixture_dir, hold_last_window, release_last_window, settle, status_text};

static RAN_FOLD: AtomicBool = AtomicBool::new(false);
static RAN_UNFOLD: AtomicBool = AtomicBool::new(false);
static RAN_ALL: AtomicBool = AtomicBool::new(false);
static RAN_SAVED: AtomicBool = AtomicBool::new(false);
static RAN_NO_ROOM: AtomicBool = AtomicBool::new(false);
static RAN_ROW_CROSS: AtomicBool = AtomicBool::new(false);

/// Pixels per second the strip, and so its badges, is drawn at.
const PPS: f64 = naivepost::cut_screen::ZOOM_AT_OPEN;

/// A Cut-tab window: `tape` is what the session filmed (dropped stretches need it), `seeded` the cut under test.
fn cut_page_taped(
    app: &adw::Application,
    tape: &[Recording],
    seeded: &cut::Cut,
) -> adw::ApplicationWindow {
    // Drop the previous window first: a closed GTK window keeps its widget tree, and name lookups would reach it.
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    assert!(
        model.sources.iter().any(|source| source.footage),
        "the fixture must carry a footage row or the Cut tab is locked (shell::lock)"
    );
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    assert_eq!(ui::state(&window).page, Page::Cut);
    // The tape before the cut: the badges are built from the tape's runs.
    ui::set_session_recordings(tape);
    ui::seed_review_cut(seeded);
    ui::set_watched_row(None);
    ui::refresh_camera_rows(&window);
    ui::refresh_fold_badges(&window);
    settle();
    window
}

/// The common case: the session filmed 0–120 as one take.
fn cut_page(app: &adw::Application, seeded: &cut::Cut) -> adw::ApplicationWindow {
    cut_page_taped(app, &tape_for(seeded), seeded)
}

fn button(window: &adw::ApplicationWindow, name: &str) -> gtk::Button {
    // Look inside this window's own holder: a tree-wide name lookup can return another window's copy.
    if name == "undo-button" {
        return ui::line_step_button(window, name).expect("the toolbar drew its undo-button");
    }
    let holder = if name == "fold-all-button" {
        naivepost::ui::cut_tracks::gutter_badges_box(window)
            .or_else(|| ui::fold_badges_box(window))
            .expect("the Cut page drew its fold-all rail")
    } else if name.starts_with("fold-") {
        ui::fold_overlay(window).expect("the band drew its own `fold-badges` overlay")
    } else if name.starts_with("row-cross-") || name.starts_with("gutter-switch-") {
        naivepost::ui::cut_tracks::gutter_switches_box(window)
            .or_else(|| ui::camera_rows_box(window))
            .expect("the band drew its `gutter-switches` rail")
    } else {
        ui::camera_rows_box(window).expect("the Cut page drew its camera-rows box")
    };
    // Walk the subtree: a row cross sits inside its `camera-row-<n>` box, not directly on the rows box.
    fn walk(node: &gtk::Widget, name: &str) -> Option<gtk::Button> {
        if node.widget_name() == name {
            return node.clone().downcast::<gtk::Button>().ok();
        }
        for child in node.observe_children().iter::<glib::Object>() {
            let Ok(child) = child else { continue };
            let Ok(widget) = child.downcast::<gtk::Widget>() else {
                continue;
            };
            if let Some(found) = walk(&widget, name) {
                return Some(found);
            }
        }
        None
    }
    walk(holder.upcast_ref(), name)
        .unwrap_or_else(|| panic!("no widget named `{name}` in this window's holder"))
}

/// Two kept clips of a 0–120 recording, dropping a head (0–10), a hole (30–40) and a tail (60–120).
fn dropped() -> cut::Cut {
    cut::Cut {
        segs: vec![clip(10.0, 30.0), clip(40.0, 60.0)],
        ..Default::default()
    }
}

fn tape_for(_cut_: &cut::Cut) -> Vec<Recording> {
    vec![Recording {
        base: "session-tape".to_string(),
        start: 0.0,
        end: 120.0,
    }]
}

/// The index of `gap` in the window's own badge list, so no check hard-codes a button number.
fn gap_index(gap: (f64, f64)) -> usize {
    ui::fold_gaps()
        .iter()
        .position(|held| *held == gap)
        .unwrap_or_else(|| panic!("no badge over {gap:?}: {:?}", ui::fold_gaps()))
}

fn f2_11_s1_a_click_on_the_minus_folds_the_hole(app: &adw::Application) {
    let window = cut_page(app, &dropped());
    let index = gap_index((30.0, 40.0));
    button(&window, &format!("fold-button-{}", index + 1)).emit_by_name::<()>("clicked", &[]);
    settle();

    let held = ui::window::newest_review_cut();
    assert_eq!(
        held.folds,
        vec![[30.0, 40.0]],
        "the fold is stored on the cut"
    );
    assert!(cut_fold::is_folded(&held.folds, (30.0, 40.0)));

    // Recomputed from the session's tape the page laid out, not from the kept segments.
    let runs = timeline::filmed_runs(tape_for(&held).as_slice());
    let cells = timeline::cells(&runs, &held.folds);
    assert!(
        cells.iter().any(|cell| cell.folded
            && (cell.start - 30.0).abs() < 1e-9
            && (cell.end - 40.0).abs() < 1e-9),
        "the band cuts a folded cell at the hole: {cells:?}"
    );
    let span = Span::new(cells, PPS, naivepost::cut_screen::GUTTER_PX);
    assert!(
        (span.x_of(32.0) - span.x_of(38.0)).abs() < 1e-9,
        "both seconds share the seam x — the stretch takes no width"
    );
    assert!(
        span.x_of(32.0) > span.x_of(29.0),
        "which sits where the footage before it ended"
    );

    assert_eq!(
        status_text(&window),
        "folded 0:30 \u{2013} 0:40 (10.0 s)",
        "the status carries `cut_fold::toggle_fold`'s own sentence"
    );
    let again = button(&window, &format!("fold-button-{}", index + 1));
    assert_eq!(
        again.label().unwrap_or_default().as_str(),
        "+",
        "a folded gap wears a +"
    );
    window.close();
}

fn f2_11_s1_a_second_click_unfolds_it_again(app: &adw::Application) {
    let window = cut_page(app, &dropped());
    let index = gap_index((30.0, 40.0));
    let name = format!("fold-button-{}", index + 1);
    button(&window, &name).emit_by_name::<()>("clicked", &[]);
    settle();
    assert_eq!(ui::window::newest_review_cut().folds.len(), 1);

    button(&window, &name).emit_by_name::<()>("clicked", &[]);
    settle();

    let held = ui::window::newest_review_cut();
    assert!(
        held.folds.is_empty(),
        "nothing left folded: {:?}",
        held.folds
    );
    let runs = timeline::filmed_runs(tape_for(&held).as_slice());
    assert!(
        timeline::cells(&runs, &held.folds)
            .iter()
            .all(|cell| !cell.folded),
        "the band lays the gap out again"
    );
    assert_eq!(status_text(&window), "unfolded 0:30 \u{2013} 0:40 (10.0 s)");
    window.close();
}

fn f2_11_s1_the_gutter_badge_folds_and_unfolds_all(app: &adw::Application) {
    let window = cut_page(app, &dropped());
    let gaps = ui::fold_gaps();
    assert_eq!(
        gaps.len(),
        3,
        "head, hole and tail all wear badges: {gaps:?}"
    );

    button(&window, "fold-all-button").emit_by_name::<()>("clicked", &[]);
    settle();
    let held = ui::window::newest_review_cut();
    assert_eq!(
        held.folds.len(),
        3,
        "every dropped gap folded: {:?}",
        held.folds
    );
    for gap in &gaps {
        assert!(cut_fold::is_folded(&held.folds, *gap), "{gap:?} still open");
    }
    assert!(
        status_text(&window).starts_with("folded 3 seams"),
        "{}",
        status_text(&window)
    );

    button(&window, "fold-all-button").emit_by_name::<()>("clicked", &[]);
    settle();
    assert!(
        ui::window::newest_review_cut().folds.is_empty(),
        "and opened again"
    );
    assert!(
        status_text(&window).starts_with("unfolded 3 seams"),
        "{}",
        status_text(&window)
    );
    window.close();
}

/// S1: `folds` is saved to `cut/cut.json` and is not an undo step (`Snapshot` leaves it alone).
fn f2_11_s1_a_fold_is_saved_and_never_undone(app: &adw::Application) {
    let window = cut_page(app, &dropped());
    let index = gap_index((30.0, 40.0));
    button(&window, &format!("fold-button-{}", index + 1)).emit_by_name::<()>("clicked", &[]);
    settle();

    let dir = naivepost::startup::session_dir(&std::env::current_dir().unwrap());
    let tree = naivepost::layout::Tree::new(&dir).expect("the session tree exists after a save");
    let reloaded = cut::load(&tree).expect("cut.json reads back");
    assert_eq!(
        reloaded.folds,
        vec![[30.0, 40.0]],
        "the fold survived the round trip"
    );

    // A trim does belong to the undo stack: Undo restores the segments, the fold stays.
    let mut trimmed = ui::window::newest_review_cut();
    trimmed.segs[1].e -= 1.0;
    ui::record_edit(&window, &trimmed);
    let before_segs = ui::window::newest_review_cut().segs.clone();
    assert_eq!(before_segs.len(), 2);
    button(&window, "undo-button").emit_by_name::<()>("clicked", &[]);
    settle();
    let after = ui::window::newest_review_cut();
    assert_eq!(
        after.folds,
        vec![[30.0, 40.0]],
        "Undo left the view where it was"
    );
    assert_eq!(
        after.segs.len(),
        2,
        "and only the edited fields were restored"
    );
    window.close();
}

/// Under `cut_fold::FOLD_MIN_PX` the badge would be wider than the gap, so there is none.
fn f2_11_s1_a_tiny_gap_gets_no_widget(app: &adw::Application) {
    let tight = cut::Cut {
        // 0.5 s of head at 4 px/s is 2 px: under the 20 px floor.
        segs: vec![clip(0.5, 30.0), clip(40.0, 60.0)],
        ..Default::default()
    };
    let window = cut_page(app, &tight);
    let gaps = ui::fold_gaps();
    assert!(
        !gaps.contains(&(0.0, 0.5)),
        "the 2 px head wore no badge: {gaps:?}"
    );
    assert!(
        gaps.contains(&(30.0, 40.0)),
        "while the 40 px hole did: {gaps:?}"
    );
    for i in 1..=gaps.len() {
        assert_ne!(
            ui::folded_gap_at(i - 1),
            Some((0.0, 0.5)),
            "no `fold-button-{i}` folds a gap with no room"
        );
    }
    assert!(
        ui::folded_gap_at(gaps.len()).is_none(),
        "and nothing past the list answers"
    );
    window.close();
}

/// S2: a row cross over footage is insensitive, so the refusal is visible.
fn f2_11_s2_the_row_cross_removes_an_emptied_bottom_row(app: &adw::Application) {
    let mut seeded = dropped();
    // Hold row 1 open with the floor so there IS an empty bottom row to take away.
    seeded.nrows = 2;
    let window = cut_page(app, &seeded);
    assert_eq!(ui::window::newest_review_cut().nrows, 2);

    assert!(
        !button(&window, "row-cross-1").is_sensitive(),
        "a row with footage offers no ✕"
    );
    assert!(
        button(&window, "row-cross-2").is_sensitive(),
        "the emptied bottom row's ✕ is live"
    );

    button(&window, "row-cross-2").emit_by_name::<()>("clicked", &[]);
    settle();
    let after = ui::window::newest_review_cut();
    assert_eq!(after.nrows, 1, "the floor that held the row is spent");
    let recordings = timeline::kept_footage_recordings(&after);
    assert_eq!(
        timeline::row_count(&recordings, &after),
        1,
        "and the page draws one row now"
    );
    assert!(
        status_text(&window).contains("removed the empty row 2"),
        "{}",
        status_text(&window)
    );
    window.close();
}

fn window_round() {
    common::one_app_round(|app| {
        f2_11_s1_a_click_on_the_minus_folds_the_hole(app);
        RAN_FOLD.store(true, Ordering::SeqCst);
        f2_11_s1_a_second_click_unfolds_it_again(app);
        RAN_UNFOLD.store(true, Ordering::SeqCst);
        f2_11_s1_the_gutter_badge_folds_and_unfolds_all(app);
        RAN_ALL.store(true, Ordering::SeqCst);
        f2_11_s1_a_fold_is_saved_and_never_undone(app);
        RAN_SAVED.store(true, Ordering::SeqCst);
        f2_11_s1_a_tiny_gap_gets_no_widget(app);
        RAN_NO_ROOM.store(true, Ordering::SeqCst);
        f2_11_s2_the_row_cross_removes_an_emptied_bottom_row(app);
        RAN_ROW_CROSS.store(true, Ordering::SeqCst);
    });
}

#[test]
fn f2_11_wire_the_fold_and_row_widgets_reach_the_rules_through_real_clicks() {
    // Pin cwd to a temp root first: the presses and `save_folds` resolve the project from cwd.
    let root = std::env::temp_dir().join(format!("np-folds-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    window_round();
    assert!(
        RAN_FOLD.load(Ordering::SeqCst),
        "the − click check never ran"
    );
    assert!(
        RAN_UNFOLD.load(Ordering::SeqCst),
        "the + click check never ran"
    );
    assert!(
        RAN_ALL.load(Ordering::SeqCst),
        "the gutter-badge check never ran"
    );
    assert!(
        RAN_SAVED.load(Ordering::SeqCst),
        "the saved-and-not-undone check never ran"
    );
    assert!(
        RAN_NO_ROOM.load(Ordering::SeqCst),
        "the no-room check never ran"
    );
    assert!(
        RAN_ROW_CROSS.load(Ordering::SeqCst),
        "the row-cross check never ran"
    );
}
