//! §03-shell.md F0.12 Add sources (from Prepare) — through the widgets. Prepare's "Add source files…"
//! decides nothing: it asks [`naivepost::add_sources`] and forwards the chooser's answer, so what
//! these checks assert is that a click either opened the chooser or was refused, never that anything
//! was copied (spec/00-principles.md §5).

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::fixture_dir;
use naivepost::add_sources;
use naivepost::ui;

/// One running GTK application for this test binary — the same single-main-loop arrangement
/// `tests/suite/rescan_widgets.rs` needs for the same reason: both checks run in one `connect_activate`,
/// and each records that it got that far, so a check that never happened is a failure rather than a
/// quiet pass. The `Once` makes the pair run once for the binary; GTK's main loop may only be started
/// by the thread that will run it, which is why both checks share one application.
fn window_round() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            check_offers_the_chooser(app);
            RAN_OFFER.store(true, Ordering::SeqCst);
            check_refused_during_a_run(app);
            RAN_REFUSED.store(true, Ordering::SeqCst);
            check_a_pick_lands_rows(app);
            RAN_PICK.store(true, Ordering::SeqCst);
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
}

use std::fs;

static RAN_OFFER: AtomicBool = AtomicBool::new(false);
static RAN_REFUSED: AtomicBool = AtomicBool::new(false);
static RAN_PICK: AtomicBool = AtomicBool::new(false);

/// S1 through the page: both widgets are there with §1's labels, and pressing the button opens the
/// chooser — which a headless test never answers — so nothing is added and the status stays quiet.
fn check_offers_the_chooser(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    let button = ui::add_sources_button(&window).expect("Prepare has an Add source files button");
    assert_eq!(
        button.label().as_deref(),
        Some("Files\u{2026}"),
        "§1's wording for badge 9's own row"
    );
    assert!(
        ui::find_source_widget(&window, "copy-into-project").is_none(),
        "F0.12 S2: every added file is copied in, so there is no tick to choose with"
    );

    // "The press opened the chooser" is all a headless test can ever check, and the chooser is never
    // answered, so nothing may have been added. The count is this thread's own, so the delta belongs to
    // this click alone.
    let before = ui::add_chooser_shown_count();
    button.emit_clicked();
    assert_eq!(
        ui::add_chooser_shown_count() - before,
        1,
        "§F0.12 S1: the press raises the chooser — the bug was that it was built but never shown"
    );
    assert_eq!(
        ui::state(&window).status,
        "",
        "opening a dialog says nothing"
    );
    // A modal chooser with no parent can sit behind the window it blocks, which then takes no click and
    // cannot be closed (10-htlc, 2026-11-13: the window "froze" on close).
    assert!(
        naivepost::ui::chooser_hold::newest_for_test()
            .is_some_and(|chooser| chooser.transient_for().is_some()),
        "the chooser is tied to the window it was opened from"
    );
}

/// S0 through the widgets: ▶ starts a run (F0.2), and Add then says why it will not go ahead — no
/// chooser, because a copy is a run of its own.
fn check_refused_during_a_run(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    ui::play_button(&window)
        .expect("the run bar has a ▶")
        .emit_clicked();
    // F0.5 S4 closes what a single-step press opens, so the busy state is stood up as an open run --
    // `start_run`, the call ▶ itself makes before it walks the step.
    if let (Some(bar), Some(queue)) = (ui::run_bar(&window), ui::run_queue(&window)) {
        naivepost::runqueue::start_run(
            &mut bar.borrow_mut(),
            &mut queue.borrow_mut(),
            &mut naivepost::exchanges::RunLog::new(),
            naivepost::run::Step::Prepare,
            naivepost::run::snapshot_sources(&model),
        );
    }
    // ▶ is one button that becomes ⏸ (F0.2): the press above started the run and had nothing to say,
    // so what this asserts is the Add button's own sentence, not the run bar's.
    ui::add_sources_button(&window)
        .expect("Prepare has an Add source files button")
        .emit_clicked();
    assert_eq!(ui::state(&window).status, add_sources::RUN_REFUSAL);
}

#[test]
fn f0_12_s1_the_add_button_and_the_copy_tick_are_on_prepare() {
    // A working directory of its own: the app keeps `session.naivepost` there, and test files run side by side.
    common::pin_private_cwd();
    window_round();
    assert!(RAN_OFFER.load(Ordering::SeqCst), "the Add check never ran");
}

/// S0 through the same widgets: refused during a run, with §1's sentence on the status line.
#[test]
fn f0_12_s0_adding_is_refused_while_a_run_is_on() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_REFUSED.load(Ordering::SeqCst),
        "the refusal check never ran"
    );
}

/// S2/S3/S4/S5 through the widgets: a pick copies into `sources/`, lands rows in the visible list,
/// skips the non-media file and the duplicate, moves F0.5's bar, and says what it did. The seam is
/// `ui::add_files` — the same body the chooser's response calls.
fn check_a_pick_lands_rows(app: &adw::Application) {
    // The window is built ON a throwaway project folder: `add_files` copies into the folder the window has
    // open (`startup::open_dir`), so the copies stay out of `rust/`.
    let root = std::env::temp_dir().join(format!("naivepost-f012w-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let card = root.join("card");
    fs::create_dir_all(&card).unwrap();
    let dir = naivepost::startup::session_dir(&root);
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::window::build_window_at(app, &model, "Prepare", &dir);
    window.present();
    let cam = card.join("cam.mkv");
    let wav = card.join("mic.wav");
    let txt = card.join("notes.txt");
    // Same name as the fixture's existing row, so it must count as already in the session.
    let dup = card.join("lecture.mkv");
    fs::write(&cam, vec![b'x'; 5]).unwrap();
    fs::write(&wav, vec![b'x'; 3]).unwrap();
    fs::write(&txt, vec![b'x'; 3]).unwrap();
    fs::write(&dup, vec![b'x'; 5]).unwrap();

    assert!(
        ui::add_files(
            &window,
            &[cam.clone(), wav.clone(), txt.clone(), dup.clone()]
        ),
        "two rows should go in"
    );
    // The copy runs on a worker (§03-shell §1): its rows and sentence land on the window thread's poll.
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(60)),
        "the copy landed"
    );

    let rows = ui::session_sources();
    assert!(
        rows.contains(&"project:sources/cam.mkv".to_string()),
        "the video row: {rows:?}"
    );
    assert!(
        rows.contains(&"project:sources/mic.wav".to_string()),
        "the audio row: {rows:?}"
    );
    assert!(
        !rows.iter().any(|path| path.ends_with("notes.txt")),
        "non-media never becomes a row: {rows:?}"
    );
    assert_eq!(
        rows.iter()
            .filter(|path| *path == "project:sources/lecture.mkv")
            .count(),
        1,
        "the duplicate is not added twice: {rows:?}"
    );
    // S5, the same sentence `tests/suite/add_sources.rs` pins for this 2-of-4 mix.
    assert_eq!(
        ui::state(&window).status,
        "added 2 of 4 \u{2014} the rest were already in"
    );
    // S2 on disk: the copy landed under `sources/`, no `.part` left behind.
    let copied = dir.join("sources").join("cam.mkv");
    assert_eq!(
        fs::metadata(&copied).map(|meta| meta.len()).unwrap_or(0),
        5u64,
        "copied into the project folder"
    );
    let parts = fs::read_dir(dir.join("sources"))
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .filter(|entry| entry.path().to_string_lossy().ends_with(".part"))
                .count()
        })
        .unwrap_or(usize::MAX);
    assert_eq!(parts, 0, "a finished copy leaves no .part behind");
    // The visible list, not just the model: the fixture draws row 0, two went in.
    assert!(
        ui::find_source_widget(&window, "source-row-1").is_some(),
        "row 2 drawn"
    );
    assert!(
        ui::find_source_widget(&window, "source-row-2").is_some(),
        "row 3 drawn"
    );
    assert!(
        ui::find_source_widget(&window, "source-row-3").is_none(),
        "no row beyond what was added"
    );
    // S3's footage default through the widget: `sources::row_controls` offers `Control::Footage`
    // only for a video ("on an audio file the control is not off — it does not exist"), so the new
    // video row carries `footage-1` and the new audio row carries no `footage-2` at all.
    assert!(
        ui::find_source_widget(&window, "footage-1").is_some(),
        "a new video row defaults to footage"
    );
    assert!(
        ui::find_source_widget(&window, "footage-2").is_none(),
        "an audio row has no footage control"
    );
    // F0.5's bar moved off zero while the bytes were copied.
    assert!(
        ui::progress_bar(&window).expect("run-progress").fraction() > 0.0,
        "the import drew on the bar"
    );

    // S5 again with nothing new: refused as a no-op, session untouched.
    let before = ui::session_sources();
    assert!(
        ui::add_files(&window, &[cam.clone(), wav.clone()]),
        "the copy starts; that nothing was new is its landing's sentence"
    );
    // The copy runs on a worker (§03-shell §1): its rows and sentence land on the window thread's poll.
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(60)),
        "the copy landed"
    );
    assert_eq!(
        ui::state(&window).status,
        "already in the session \u{2014} nothing added"
    );
    assert_eq!(ui::session_sources(), before, "a repeat pick adds nothing");

    // S0 on this same path: with a run on, the seam refuses before any byte moves. F0.5 S4 closes what
    // a single-step ▶ opens, so the busy state is stood up as an open run -- `start_run`, the call ▶
    // itself makes before it walks the step.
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
    assert!(
        !ui::add_files(&window, &[cam]),
        "a copy is a run of its own, so it waits"
    );
    assert_eq!(ui::state(&window).status, add_sources::RUN_REFUSAL);
    assert_eq!(
        ui::session_sources(),
        before,
        "refused before touching the session"
    );
    window.close();
}

#[test]
fn f0_12_s2_a_pick_lands_rows_in_the_list_through_the_widgets() {
    common::pin_private_cwd();
    window_round();
    assert!(RAN_PICK.load(Ordering::SeqCst), "the pick check never ran");
}
