//! §05 F2.11 / §1 scrollbar: the scroll's extent is the tape as the band lays it out, folds taking no width. First
//! rewrite: the folded seconds still counted, so the view scrolled on past the end of a folded tape.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut;
use naivepost::shell::Page;
use naivepost::timeline::Recording;
use naivepost::ui;

use crate::common::{self, clip, fixture_dir, hold_last_window, release_last_window, settle};

static RAN: AtomicBool = AtomicBool::new(false);

fn round(app: &adw::Application) {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    hold_last_window(window.clone());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("a Cut tab")
        .emit_clicked();
    ui::set_session_recordings(&[Recording {
        base: "tape".into(),
        start: 0.0,
        end: 120.0,
    }]);
    ui::seed_review_cut(&cut::Cut {
        segs: vec![clip(10.0, 30.0), clip(40.0, 60.0)],
        folds: vec![[0.0, 10.0], [60.0, 120.0]],
        ..Default::default()
    });
    settle();
    let laid = ui::cut_view::filmed_seconds();
    assert!(
        (laid - 50.0).abs() < 1e-9,
        "120 s filmed, 70 folded: {laid}"
    );
    let pps = ui::cut_view::pps();
    let painted = ui::cut_tracks::band_span(&ui::cut_view::band_scene_for()).total_px();
    assert!(
        (ui::cut_view::total_px(laid, pps) - painted).abs() < 1.0,
        "the scroll's width is the painter's: {} against {painted}",
        ui::cut_view::total_px(laid, pps)
    );
    window.close();
}

#[test]
fn f2_11_the_scroll_ends_where_the_folded_tape_does() {
    let root = std::env::temp_dir().join(format!("np-fold-scroll-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root");
    std::env::set_current_dir(&root).expect("cwd pinned");
    common::one_app_round(|app| {
        round(app);
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst));
}
