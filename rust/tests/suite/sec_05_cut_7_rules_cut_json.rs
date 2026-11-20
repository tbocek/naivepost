//! §05-cut#7-rules bullet 7 — `cut.json is written by ONE function`, from every edit: the WIRE.
//!
//! `rust/tests/suite/cut_rules.rs` proves the sentences inside [`naivepost::cut_rules`]; this file proves the file
//! on disk follows the page. Two of its checks:
//!
//! * **s7_a** — a － Remove through the real widget leaves a `cut.json` whose `segs` are the ones on screen,
//!   read back with [`naivepost::cut::load`] rather than trusted from memory.
//! * **s7_c** — [`naivepost::cut_save::exists`] answers false before the first edit and true after, which is the
//!   gate §7 says unlocks Narrate and Produce.
//!
//! Everything runs in ONE application round against a temp `.naivepost` folder pinned as the process working
//! directory, because `startup::session_dir(current_dir())` is where every write lands (§1's working copy).

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk4 as gtk;
use gtk4::gio;
use naivepost::cut::{self, Cut, Seg};
use naivepost::cut_select::Surface;
use naivepost::{cut_save, layout, ui};

use crate::common;
use common::{cut_page, release_last_window, settle};

static RAN_REMOVE: AtomicBool = AtomicBool::new(false);
static RAN_EXISTS: AtomicBool = AtomicBool::new(false);
static RAN_NOT_A_SEAM: AtomicBool = AtomicBool::new(false);

/// A footage scene from `s` to `e` on camera row `cam`.
fn seg(s: f64, e: f64) -> Seg {
    Seg {
        s,
        e,
        cam: 0,
        ..Default::default()
    }
}

/// Three kept runs of ten seconds each, so a Remove and a trim each have a neighbour to be measured against.
fn three_clips() -> Cut {
    Cut {
        segs: vec![seg(0.0, 10.0), seg(10.0, 20.0), seg(20.0, 30.0)],
        ..Default::default()
    }
}

/// The session folder every write in this run goes to: `session_dir(current_dir())`, §1's working copy.
fn tree() -> layout::Tree {
    let root = std::env::current_dir().expect("the process has a working directory");
    layout::Tree::new(naivepost::startup::session_dir(&root))
        .expect("the working copy is a .naivepost folder")
}

/// Remove the 20–30 clip with the REAL widget, the same door a click uses.
fn fire_remove_over(window: &adw::ApplicationWindow, from: f64, to: f64) {
    ui::draw_selection(window, Surface::PictureRow(0), None, from, to)
        .expect("a drag on a picture row selects that row's footage");
    let button: gtk::Button = ui::line_step_button(window, "remove-button")
        .expect("－ Remove is on the Cut toolbar (cut_verbs::BUTTONS)");
    button.emit_by_name::<()>("clicked", &[]);
    settle();
}

fn round(app: &adw::Application) {
    // --- (a) a Remove's file matches the screen ---------------------------------------------------------
    {
        let window = cut_page(app, &three_clips());
        fire_remove_over(&window, 20.0, 30.0);

        let on_screen = ui::window_preview::newest_review_cut();
        assert_eq!(
            on_screen.segs.len(),
            2,
            "－ Remove took the 20–30 clip out of the cut on screen: {:?}",
            on_screen.segs
        );
        let on_disk = cut::load(&tree()).expect("the Remove wrote a cut.json");
        assert_eq!(
            on_disk.segs, on_screen.segs,
            "the file holds the SAME segments the page shows — a write that lags the screen is an edit lost \
             on reopen: disk={:?} screen={:?}",
            on_disk.segs, on_screen.segs
        );
        // And `exists` says the file is there now, from the same resolution the writer used.
        assert!(
            cut_save::exists(),
            "the gate is the FILE: an edit that wrote nothing would leave Narrate and Produce greyed forever"
        );
        RAN_REMOVE.store(true, Ordering::Relaxed);
        release_last_window();
    }

    // --- (c) the gate: false before an edit, true after ---------------------------------------------------
    {
        // A cut already on disk is overwritten by the edit; what §7 gates on is the file BEING there, so this
        // check asks the question at the moment the file is absent — planted empty of cuts is not possible (no
        // tree without a folder), so the absence is taken from a folder that has never been written: the
        // session's own `cut/` is removed here, which is safe because nothing but this check reads it.
        let cut_dir = tree()
            .cut_json()
            .parent()
            .expect("cut/ has a parent")
            .to_path_buf();
        std::fs::remove_dir_all(&cut_dir).expect("the cut folder is this run's to remove");
        let untouched = cut_save::exists();
        let window = cut_page(app, &three_clips());
        fire_remove_over(&window, 10.0, 20.0);
        let after = cut_save::exists();
        assert!(
                !untouched && after,
                "Narrate and Produce grey from the file being there: false in a session nobody has cut yet, \
                 true as soon as one edit has been written (untouched={untouched} after={after})"
            );
        RAN_EXISTS.store(true, Ordering::Relaxed);
    }

    // --- (d) the writer resolves the session itself; it is not a seam a check fills -------------------
    {
        let before_cwd = std::env::current_dir().expect("cwd readable");
        crate::suite::sec_05_cut_7_rules_cut_json::cut_save::write_cut(&three_clips())
            .expect("the one writer wrote");
        let written_then_exists = tree().cut_json().is_file() && cut_save::exists();
        std::fs::remove_dir_all(tree().cut_json().parent().expect("cut/ has a parent"))
            .expect("cut/ removed");
        let gone = cut_save::exists();
        let after_cwd = std::env::current_dir().expect("cwd readable again");
        assert!(
                written_then_exists && !gone,
                "§7's writer answers from the program's OWN resolution: write_cut put the file where `exists` \
                 looks ({written_then_exists}) and taking the folder away makes the gate say no again ({gone})"
            );
        assert_eq!(
            before_cwd, after_cwd,
            "neither call moved the working directory — nothing was handed in from outside"
        );
        RAN_NOT_A_SEAM.store(true, Ordering::Relaxed);
    }
}

/// The test's own name carries §7 bullet 7 and its `s7` case; the checks inside are labelled (a), (c) and (d) ((b), the right-drag's mid-drag write gate, went with the right-drag on 2026-11-19).
#[test]
fn sec_05_cut_7_rules_s7_cut_json_written_by_one_function() {
    // Pin cwd BEFORE anything builds: `startup::session_dir(current_dir())` is where every write lands, and
    // leaving it at rust/ writes a stray `rust/session.naivepost/` into the repo.
    let root = std::env::temp_dir().join(format!("np-cut-json-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            round(app);
            // The round must END the loop it ran in: `app.run()` otherwise waits for a window that was already
            // released, and the test hangs (this file's earlier 10-minute stall).
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
    settle();

    assert!(
        RAN_REMOVE.load(Ordering::Relaxed)
            && RAN_EXISTS.load(Ordering::Relaxed)
            && RAN_NOT_A_SEAM.load(Ordering::Relaxed),
        "all three checks run in one round: remove={:?} exists={:?} not_a_seam={:?}",
        RAN_REMOVE.load(Ordering::Relaxed),
        RAN_EXISTS.load(Ordering::Relaxed),
        RAN_NOT_A_SEAM.load(Ordering::Relaxed)
    );
}
