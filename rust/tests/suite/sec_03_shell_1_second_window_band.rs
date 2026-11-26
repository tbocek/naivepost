//! §03-shell#1 — the collapsed band keeps its height in every window. Headless GTK gives a fresh `gtk::Paned` its
//! own split (707 px) and never re-notifies it, so the shell must ask for its split once each window is allocated.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::shell::Page;
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window};

static RAN_SECOND_WINDOW: AtomicBool = AtomicBool::new(false);

fn band_height(window: &adw::ApplicationWindow) -> f64 {
    ui::window_shot::bounds_in_window_for_test(window.upcast_ref(), "bottom-bar")
        .map(|(_, _, _, h)| h)
        .unwrap_or_else(|| panic!("§1: the shell draws a bottom-band"))
}

/// A window on the Cut page whose session has footage, so the page draws the controls this measures.
fn cut_page_window(app: &adw::Application) -> adw::ApplicationWindow {
    let model = naivepost::project::load(&fixture_dir()).expect("the fixture loads");
    assert!(
        model.sources.iter().any(|source| source.footage),
        "the fixture must carry a footage row or the Cut tab is locked (shell::lock)"
    );
    let window = ui::build_window(app, &model, "Cut");
    lay_out(&window);
    assert_eq!(
        ui::state(&window).page,
        Page::Cut,
        "the Cut page is showing"
    );
    window
}

/// Open at §1's minimum and wait until GTK has laid it out there.
fn lay_out(window: &adw::ApplicationWindow) {
    hold_last_window(window.clone());
    common::size_to_minimum(window);
}

fn check_the_second_window_keeps_the_band(app: &adw::Application) {
    let first = {
        let model = naivepost::project::load(&fixture_dir()).expect("the fixture loads");
        let window = ui::build_window(app, &model, "Prepare");
        lay_out(&window);
        window
    };
    let first_band = band_height(&first);
    println!("BAND first window: {first_band:.0} px");

    // The first window stays open: a second shell built while an earlier one is alive is the case under test.
    let second = cut_page_window(app);
    let second_band = band_height(&second);
    println!(
        "BAND second window: {second_band:.0} px (window {} px tall)",
        second.height()
    );
    // A ceiling, not an exact number: the rows' heights follow the theme's font metrics.
    assert!(
        second_band < 120.0,
        "§1: every window gets the collapsed band, not GTK's own default split: {second_band:.0} px \
         drawn in a {} px window (the first window shows {first_band:.0} px)",
        second.height()
    );
    for name in ["play-cut-button", "preview-volume"] {
        assert!(
            ui::window_shot::is_on_screen_for_test(second.upcast_ref(), name),
            "§1: {name} is painted in the second window's Cut page: {:?}",
            ui::window_shot::bounds_in_window_for_test(second.upcast_ref(), name)
        );
    }
    RAN_SECOND_WINDOW.store(true, Ordering::SeqCst);
    second.close();
    first.close();
    common::release_last_window();
}

#[test]
fn sec_03_shell_1_s1h_a_second_window_gets_the_collapsed_band_too() {
    common::pin_private_cwd();
    common::one_app_round(check_the_second_window_keeps_the_band);
    assert!(
        RAN_SECOND_WINDOW.load(Ordering::SeqCst),
        "the second-window round never ran"
    );
}
