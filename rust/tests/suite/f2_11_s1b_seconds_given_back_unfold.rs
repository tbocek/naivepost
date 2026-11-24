//! §05 F2.11 S1: a fold hides only what the cut dropped. An edit that gives the folded seconds back (✚ Add over
//! the hole here; a trim, a paste and ⟲ Revert take the same door) leaves no fold over kept footage, which would
//! sit at zero width with no badge to open it. First rewrite: only ↶ and ↷ re-synced the folds.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut;
use naivepost::cut_select::Surface;
use naivepost::shell::Page;
use naivepost::timeline::Recording;
use naivepost::ui;
use naivepost::ui::cut_verb_press;

use crate::common::{self, clip, fixture_dir, hold_last_window, release_last_window, settle};

static RAN: AtomicBool = AtomicBool::new(false);

fn add_over_the_folded_hole(app: &adw::Application) {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    ui::set_session_recordings(&[Recording {
        base: "session-tape".to_string(),
        start: 0.0,
        end: 120.0,
    }]);
    // Kept 10–30 and 40–60 of a 0–120 take, the 30–40 hole folded.
    ui::seed_review_cut(&cut::Cut {
        segs: vec![clip(10.0, 30.0), clip(40.0, 60.0)],
        folds: vec![[30.0, 40.0]],
        ..Default::default()
    });
    ui::refresh_camera_rows(&window);
    ui::refresh_fold_badges(&window);
    settle();

    ui::draw_selection(&window, Surface::PictureRow(0), None, 30.0, 40.0);
    settle();
    let outcome = cut_verb_press::press_add(&window);
    assert!(
        matches!(outcome, naivepost::cut_verbs::Outcome::Applied { .. }),
        "the add went through: {outcome:?}"
    );
    settle();
    let held = ui::window::newest_review_cut();
    assert!(
        held.segs
            .iter()
            .any(|seg| seg.s <= 30.0 + 1e-9 && seg.e >= 40.0 - 1e-9),
        "30–40 is kept now: {:?}",
        held.segs
    );
    assert!(
        held.folds.is_empty(),
        "no fold is left over the seconds the add gave back: {:?}",
        held.folds
    );
    window.close();
}

#[test]
fn f2_11_s1b_seconds_given_back_unfold() {
    let root = std::env::temp_dir().join(format!("np-unfold-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
    common::one_app_round(|app| {
        add_over_the_folded_hole(app);
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst), "the check never ran");
}
