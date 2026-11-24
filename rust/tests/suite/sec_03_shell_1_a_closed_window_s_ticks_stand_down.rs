//! §03 §1: each window's ticks (the recording, cut and review previews', Narrate's) end with the window: Open and New
//! close it and build another, which starts its own. What they stop on is the window leaving the app. First rewrite:
//! a closed window's ticks ran on beside the new window's, on the same shared preview state.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::ui;

use crate::common;

static RAN: AtomicBool = AtomicBool::new(false);

#[test]
fn sec_03_shell_1_a_closed_window_s_ticks_stand_down() {
    common::pin_private_cwd();
    common::one_app_round(|app| {
        let model = naivepost::project::load(&common::fixture_dir()).expect("fixture loads");
        let window = ui::build_window(app, &model, "Prepare");
        window.present();
        common::settle();
        assert!(ui::window::window_alive(&window), "an open window ticks");
        window.close();
        common::settle();
        assert!(
            !ui::window::window_alive(&window),
            "a closed one has left the app, and its ticks end"
        );
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst));
}
