//! §03-shell.md F0.8 New project through the widgets: ＋ New draws [`naivepost::new_project`]'s strings and
//! forwards its press, so a click asks rather than empties.

use std::path::Path;

use crate::common;
use adw::prelude::*;
use common::{fixture_dir, settle};
use naivepost::new_project;
use naivepost::ui;

/// One running GTK application for this test binary, taken in turn by the checks below.
fn window_round() {
    common::one_app_round(|app| {
        check_button_and_dialog(app);
        check_the_button_row(app);
        RAN_BUTTONS.store(true, std::sync::atomic::Ordering::SeqCst);
        check_the_run_refuses_new(app);
        RAN_S1.store(true, std::sync::atomic::Ordering::SeqCst);
        naming_dialog_carries_the_default_name(app);
        RAN_ASK.store(true, std::sync::atomic::Ordering::SeqCst);
        empty_session_goes_straight_to_naming(app);
        press_asks_for_a_name_before_anything_changes(app);
        RAN_PRESS_ASK.store(true, std::sync::atomic::Ordering::SeqCst);
        applied_new_project_moves_the_window(app);
        typed_name_is_applied(app);
        RAN_TYPED.store(true, std::sync::atomic::Ordering::SeqCst);
        already_there_is_not_applied(app);
        refused_name_is_not_applied(app);
        RAN_REFUSED.store(true, std::sync::atomic::Ordering::SeqCst);
        choosers_follow_a_project_outside_the_root(app);
        RAN_FOLLOW.store(true, std::sync::atomic::Ordering::SeqCst);
        RAN.store(true, std::sync::atomic::Ordering::SeqCst);
    });
}

static RAN_ASK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_PRESS_ASK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_REFUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_TYPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_FOLLOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_S1: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_BUTTONS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// S1: with a run standing ＋ New refuses with `new_project::press`'s sentence, and nothing else moves.
fn check_the_run_refuses_new(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    ui::window::clear_logs_for_test();
    let before = ui::session_sources();
    assert!(
        !before.is_empty(),
        "the fixture has sources a new project would take away"
    );

    // A run stands the way a real ▶ stands one: `runqueue::start_run` is what that handler calls.
    let bar = ui::run_bar(&window).expect("the window carries a run bar");
    let queue = ui::run_queue(&window).expect("the window carries a queue");
    naivepost::runqueue::start_run(
        &mut bar.borrow_mut(),
        &mut queue.borrow_mut(),
        &mut naivepost::exchanges::RunLog::new(),
        naivepost::run::Step::Prepare,
        naivepost::run::snapshot_sources(&model),
    );
    assert!(bar.borrow().running.is_some(), "a run is under way");

    ui::new_button(&window)
        .expect("the header bar has a New button")
        .emit_by_name::<()>("clicked", &[]);
    settle();

    assert_eq!(
        ui::state(&window).status,
        new_project::RUN_REFUSAL,
        "S1's sentence reaches the status line from the click"
    );
    assert_eq!(
        ui::session_sources(),
        before,
        "S1: nothing was emptied — a new project would pull the run's inputs out"
    );
    assert!(
        ui::window_logs().is_empty(),
        "a refusal writes no log line: {:?}",
        ui::window_logs()
    );

    // A run outranks even an empty session: the gate's precedence.
    assert_eq!(
        new_project::press(true, true, Path::new("/tmp/whatever.naivepost")),
        new_project::Gate::Refused {
            reason: new_project::RUN_REFUSAL
        },
        "S1 outranks S2"
    );

    // Hand the bar back to idle so the checks that follow start where a person would.
    bar.borrow_mut().stop_flag = false;
    bar.borrow_mut().running = None;
    window.close();
    settle();
}

#[test]
fn f0_8_s1_the_new_button_is_refused_while_a_run_is_on() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_S1.load(std::sync::atomic::Ordering::SeqCst),
        "the \u{25b6}-refuses-New check never ran"
    );
}

/// The response id a dialog button stands for, mapped back from its label: libadwaita 0.9 keeps the id on the
/// C side only, and every button is named `GtkButton`.
fn response_id_of(button: &gtk4::Button) -> String {
    use gtk4::prelude::*;
    let label = button.label().unwrap_or_default().to_string();
    if label == new_project::BUTTON {
        "start".to_string()
    } else if label == "Cancel" {
        "cancel".to_string()
    } else {
        format!("unknown:{label}")
    }
}

/// One widget's direct child by index (`observe_children`'s typed iterator cannot walk generic containers).
fn nth_child(widget: &gtk4::Widget, index: usize) -> Option<gtk4::Widget> {
    let mut cursor = widget.first_child();
    let mut seen = 0usize;
    while let Some(child) = cursor {
        if seen == index {
            return Some(child);
        }
        seen += 1;
        cursor = child.next_sibling();
    }
    None
}

/// Every action button's response id under `root`, depth-first, which is the order a person reads them.
fn collect_button_ids(root: &gtk4::Widget, ids: &mut Vec<String>) {
    use gtk4::prelude::*;
    if let Some(button) = root.downcast_ref::<gtk4::Button>() {
        ids.push(response_id_of(button));
    }
    for index in 0.. {
        match nth_child(root, index) {
            Some(child) => collect_button_ids(&child, ids),
            None => break,
        }
    }
}

#[test]
fn f0_8_s3_the_new_button_asks_before_it_empties_anything() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the ＋ New check never ran"
    );
}

/// S3 asks first: ＋ New on a non-empty session changes nothing yet, and the dialog uses `new_project`'s strings.
fn check_button_and_dialog(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    let new_ = ui::new_button(&window).expect("the header bar has a New button");
    assert_eq!(
        ui::new_tooltip(&window).as_deref(),
        Some("New project \u{2014} name it, put it where you want it, and start over"),
        "badge 1 of §1's header bar"
    );

    new_.emit_clicked();
    assert_eq!(
        ui::state(&window).status,
        "",
        "asking must not report anything"
    );
    // The question opens on the window the press came from, as ↺ Reset's does.
    let asked = ui::new_question().expect("＋ New asked its question");
    assert_eq!(
        asked.transient_for().as_ref(),
        Some(window.upcast_ref::<gtk4::Window>()),
        "the question has the window as its parent"
    );
    asked.close();

    let detail = new_project::confirm_detail(&naivepost::startup::session_dir(Path::new("/tmp/x")));
    let dialog = ui::new_project_confirm(None, &detail);
    assert_eq!(dialog.heading().as_deref(), Some(new_project::QUESTION));
    assert!(
        dialog.body().as_str().contains(
            "This session has never been saved under a name of its own, so there is nothing to come back to."
        ),
        "{}",
        dialog.body()
    );
    assert_eq!(
        dialog.response_appearance("start"),
        adw::ResponseAppearance::Destructive,
        "\"Start new…\" is the red button, as the spec's image draws it"
    );
    dialog.destroy();
}

/// Order matters (a destructive button left of Cancel invites a blind click); only `start` reads as dangerous.
#[test]
fn f0_8_s3_the_question_offers_cancel_then_start_new() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_BUTTONS.load(std::sync::atomic::Ordering::SeqCst),
        "the button-row check never ran"
    );
}

/// Reads the order off the widget tree: `response_label` cannot answer position and there is no `buttons()`.
fn check_the_button_row(app: &adw::Application) {
    let _ = app;
    let detail = new_project::confirm_detail(&naivepost::startup::session_dir(Path::new("/tmp/x")));
    let dialog = ui::new_project_confirm(None, &detail);
    assert_eq!(dialog.response_label("cancel"), "Cancel");
    assert_eq!(dialog.response_label("start"), new_project::BUTTON);
    assert_eq!(
        dialog.response_appearance("start"),
        adw::ResponseAppearance::Destructive,
        "\"Start new\u{2026}\" is the red button"
    );
    assert_ne!(
        dialog.response_appearance("cancel"),
        adw::ResponseAppearance::Destructive,
        "Cancel must never read as the dangerous choice"
    );
    let mut ids: Vec<String> = Vec::new();
    collect_button_ids(dialog.upcast_ref(), &mut ids);
    assert_eq!(
        ids,
        vec!["cancel".to_string(), "start".to_string()],
        "§F0.8: bottom right, left to right — Cancel then \"Start new\u{2026}\""
    );
    dialog.destroy();
}

#[test]
fn f0_8_s2_an_empty_session_is_not_asked_and_names_the_folder() {
    common::pin_private_cwd();
    window_round();
}

/// S2: no refusal, no confirmation, and the session stays empty; the folder sheet itself is not answered here.
fn empty_session_goes_straight_to_naming(app: &adw::Application) {
    let root = common::temp_dir("empty-press");
    let blank_folder = root.join("blank.naivepost");
    std::fs::create_dir_all(&blank_folder).unwrap();
    naivepost::project::save(&naivepost::project::Project::default(), &blank_folder).unwrap();
    let model = naivepost::project::load(&blank_folder).expect("the blank session loads");
    assert!(
        model.sources.is_empty(),
        "this scenario is about an empty session"
    );

    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    ui::window::clear_logs_for_test();

    ui::new_button(&window)
        .expect("the header bar has a New button")
        .emit_clicked();

    assert_eq!(
        ui::state(&window).status,
        "",
        "naming the folder says nothing yet"
    );
    assert!(ui::window_logs().is_empty(), "{:?}", ui::window_logs());
    assert!(
        ui::session_sources().is_empty(),
        "an empty session stayed empty"
    );
    std::fs::remove_dir_all(&root).ok();
}

/// S4's sheet offers `-3` when the date and `-2` are taken; the day is handed in, so midnight does not matter.
fn naming_dialog_carries_the_default_name(app: &adw::Application) {
    let _ = app;
    let root = common::temp_dir_tagged("ask-default");
    for taken in ["2026-10-20.naivepost", "2026-10-20-2.naivepost"] {
        std::fs::create_dir_all(root.join(taken)).unwrap();
    }
    let dialog = ui::window::new_project_dialog(&root, "2026-10-20");
    assert_eq!(dialog.title().as_str(), new_project::TITLE, "S4's title");
    assert_eq!(
        dialog.initial_name().map(|name| name.to_string()),
        Some("2026-10-20-3.naivepost".to_string()),
        "the free-name walk and the suffix, on the name the person edits"
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f0_8_s4_the_naming_dialog_carries_the_default_name_to_type_over() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_ASK.load(std::sync::atomic::Ordering::SeqCst),
        "the default-name-on-the-sheet check never ran"
    );
}

/// S4 through the real button: the naming sheet asks with a default that skips a taken date; nothing moves.
fn press_asks_for_a_name_before_anything_changes(app: &adw::Application) {
    let today = || {
        glib::DateTime::now_local()
            .and_then(|day| day.format("%F").map(|day| day.to_string()))
            .unwrap_or_default()
    };
    // The sheet stands in the session folder's parent, so the taken date is planted where the walk looks.
    let root = std::env::current_dir().expect("the test pins a private cwd");
    let day = today();
    let session = startup_session_of(&root);
    std::fs::create_dir_all(&session).unwrap();
    let taken = root.join(format!("{day}.naivepost"));
    std::fs::create_dir_all(&taken).unwrap();

    let blank = session.join("blank.naivepost");
    std::fs::create_dir_all(&blank).unwrap();
    naivepost::project::save(&naivepost::project::Project::default(), &blank).unwrap();
    let model = naivepost::project::load(&blank).expect("the blank session loads");
    assert!(
        model.sources.is_empty(),
        "an empty session goes straight to naming"
    );

    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    ui::window::clear_logs_for_test();

    ui::new_button(&window)
        .expect("the header bar has a New button")
        .emit_clicked();

    let asked = ui::window::last_ask().expect("the press opened the naming sheet");
    assert_eq!(asked.title().as_str(), new_project::TITLE, "S4's title");
    let offered = asked
        .initial_name()
        .map(|name| name.to_string())
        .expect("the sheet carries a name to type over");
    // A run that crosses midnight may have moved the day on by one; either day proves the walk ran.
    let days = [day.clone(), today()];
    assert!(
        offered.ends_with(".naivepost")
            && days
                .iter()
                .any(|d| !d.is_empty() && offered.starts_with(d.as_str())),
        "the default name is today's date with the suffix: {offered}"
    );
    assert_ne!(
        offered,
        format!("{day}.naivepost"),
        "the taken date was skipped"
    );
    assert_eq!(ui::state(&window).status, "", "naming says nothing yet");
    assert!(ui::session_sources().is_empty(), "the session stayed empty");
    assert!(ui::window_logs().is_empty(), "{:?}", ui::window_logs());
    window.close();
    std::fs::remove_dir_all(&blank).ok();
    std::fs::remove_dir_all(&taken).ok();
}

/// The working session folder for this root, as the window reaches it.
fn startup_session_of(root: &Path) -> std::path::PathBuf {
    naivepost::startup::session_dir(root)
}

#[test]
fn f0_8_s4_the_press_asks_for_a_name_before_anything_changes() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_PRESS_ASK.load(std::sync::atomic::Ordering::SeqCst),
        "the press-opens-the-naming-sheet check never ran"
    );
}

#[test]
fn f0_8_s5_a_name_holding_a_project_is_refused_through_the_window() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_REFUSED.load(std::sync::atomic::Ordering::SeqCst),
        "the S5 refusal-through-the-window check never ran"
    );
}

/// S5 through the window's own door: the status names the project in the way; session and log are untouched.
fn refused_name_is_not_applied(app: &adw::Application) {
    let fixture = fixture_dir();
    let model = naivepost::project::load(&fixture).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    let before = ui::session_sources();
    assert!(!before.is_empty(), "the fixture has sources to keep");

    let root = common::temp_dir_tagged("refused");
    let taken = root.join("jan.naivepost");
    std::fs::create_dir_all(&taken).unwrap();
    naivepost::project::save(&naivepost::project::Project::default(), &taken).unwrap();

    let status = ui::find_status(window.upcast_ref()).expect("the window has a status line");
    let session = ui::session_handle();
    ui::window::clear_logs_for_test();
    ui::window::name_chosen(&root, Some(&taken), &status, &session);
    // S6 rebuilds the window on the new folder (a refusal keeps it): read the one that is up.
    let window = ui::window::main_window();

    assert_eq!(
        ui::state(&window).status,
        new_project::already_there("jan.naivepost"),
        "S5's sentence reaches the status line from the answer"
    );
    assert_eq!(ui::session_sources(), before, "nothing half-applied");
    assert!(
        ui::window_logs().is_empty(),
        "a refusal writes no log line: {:?}",
        ui::window_logs()
    );
    window.close();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f0_8_s6_a_typed_name_is_applied_through_the_window() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_TYPED.load(std::sync::atomic::Ordering::SeqCst),
        "the typed-name S6 check never ran"
    );
}

/// S6 for a typed name without the suffix, in a folder not there yet: written, applied, logged and said.
fn typed_name_is_applied(app: &adw::Application) {
    let fixture = fixture_dir();
    let model = naivepost::project::load(&fixture).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    assert!(
        !ui::session_sources().is_empty(),
        "the fixture has sources to lose"
    );

    let root = common::temp_dir_tagged("typed");
    let status = ui::find_status(window.upcast_ref()).expect("the window has a status line");
    let session = ui::session_handle();
    ui::window::clear_logs_for_test();
    // Typed as `fresh`, standing in `elsewhere`: the suffix is the rule's, not the sheet's.
    let typed = root.join("elsewhere/fresh");
    ui::window::name_chosen(&root, Some(&typed), &status, &session);
    // S6 rebuilds the window on the new folder (a refusal keeps it): read the one that is up.
    let window = ui::window::main_window();

    let written = root.join("elsewhere/fresh.naivepost");
    assert!(
        written.join(naivepost::project::PROJECT_FILE).is_file(),
        "S6 wrote the blank project where the typed name pointed"
    );
    assert!(
        ui::session_sources().is_empty(),
        "the blank project became the session"
    );
    assert_eq!(
        ui::state(&window).status,
        "new project \u{2014} fresh.naivepost",
        "S6's status sentence"
    );
    assert!(
        ui::window_logs()
            .iter()
            .any(|line| line.starts_with(">>> new project ")
                && line.ends_with("-- the session is empty; outputs on disk are untouched")),
        "the log carries S6's line verbatim: {:?}",
        ui::window_logs()
    );
    window.close();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f0_8_s6_an_applied_new_project_moves_the_window() {
    common::pin_private_cwd();
    window_round();
}

#[test]
fn f0_8_s6_the_choosers_follow_a_project_created_outside_the_root() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_FOLLOW.load(std::sync::atomic::Ordering::SeqCst),
        "the chooser-folders-follow check never ran"
    );
}

/// S6: the Open and ＋ New choosers follow a project created outside the root. Runs last in `window_round`:
/// the new project becomes this window's live session.
fn choosers_follow_a_project_outside_the_root(app: &adw::Application) {
    let fixture = fixture_dir();
    let model = naivepost::project::load(&fixture).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    let session = ui::session_handle();
    let status = ui::find_status(window.upcast_ref()).expect("the window has a status line");
    let root = common::temp_dir_tagged("follow");

    // The case that moves them: created OUTSIDE the root, so its parent is the folder the person chose.
    let created =
        new_project::create(&root, &root.join("elsewhere"), "far").expect("a free name creates");
    let chosen = created
        .chooser
        .clone()
        .expect("outside the root names a folder");
    naivepost::ui::new_apply::apply(&created, &session, &status);
    // S6 rebuilds the window on the new folder (a refusal keeps it): read the one that is up.
    let window = ui::window::main_window();
    assert_eq!(
        naivepost::ui::new_apply::chooser_dir().as_deref(),
        Some(chosen.as_path())
    );

    ui::new_button(&window)
        .expect("the header bar has a New button")
        .emit_clicked();
    let asked = ui::window::last_ask().expect("the press opened the naming sheet");
    assert_eq!(
        asked.initial_folder().and_then(|f| f.path()).as_deref(),
        Some(chosen.as_path()),
        "S4's sheet follows the chosen folder"
    );
    assert!(
        asked.initial_name().is_some(),
        "the sheet still carries a name to type over"
    );

    // Open's press configures the chooser as Add's does; its answer goes through `open_folder`.
    ui::open_button(&window)
        .expect("the header bar has an Open button")
        .emit_clicked();
    let opened = ui::window::last_open_ask_for_test().expect("an Open press put up its chooser");
    assert_eq!(
        opened.initial_folder().and_then(|f| f.path()).as_deref(),
        Some(chosen.as_path()),
        "the Open chooser follows the chosen folder too"
    );
    window.close();
    std::fs::remove_dir_all(&root).ok();
}

/// S6 through `new_apply::apply`, the body the chooser's callback calls: session swapped, logged, said, remembered.
fn applied_new_project_moves_the_window(app: &adw::Application) {
    let fixture = fixture_dir();
    let model = naivepost::project::load(&fixture).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    let before = ui::session_sources();
    assert!(!before.is_empty(), "the fixture has sources to lose");

    let root = common::temp_dir("applied");
    // The chooser's answer is the folder that is the new project (01 §1).
    let created =
        new_project::create(&root, &root, "fresh.naivepost").expect("a free name creates");
    assert!(
        created
            .path
            .join(naivepost::project::PROJECT_FILE)
            .is_file(),
        "S6 saved it"
    );

    let status = ui::find_status(window.upcast_ref()).expect("the window has a status line");
    let session = ui::session_handle();
    ui::window::clear_logs_for_test();
    naivepost::ui::new_apply::apply(&created, &session, &status);
    // S6 rebuilds the window on the new folder (a refusal keeps it): read the one that is up.
    let window = ui::window::main_window();

    // The swap: the pages read this same handle, so an empty list here IS the refreshed page.
    assert!(
        ui::session_sources().is_empty(),
        "the blank project became the session"
    );
    assert_eq!(
        ui::state(&window).status,
        format!("new project \u{2014} {}", created.base),
        "S6's status sentence"
    );
    assert_eq!(
        naivepost::startup::open_dir(),
        created.path,
        "S6: the new folder is the open project folder"
    );
    assert!(
        ui::window_logs().iter().any(|line| line == &created.log),
        "the log carries S6's line verbatim: {:?}",
        ui::window_logs()
    );
    // Under the root `Created::chooser` is None: the defaults already point right.
    assert_eq!(
        created.chooser, None,
        "a project under the root moves no chooser"
    );
    assert_eq!(
        naivepost::ui::new_apply::chooser_dir(),
        None,
        "so nothing was remembered for the choosers"
    );
    // Outside the root the project lands at `elsewhere/far.naivepost` and `Created::chooser` holds `elsewhere`.
    let outside =
        new_project::create(&root, &root.join("elsewhere"), "far").expect("a free name creates");
    naivepost::ui::new_apply::apply(&outside, &session, &status);
    assert_eq!(
        naivepost::ui::new_apply::chooser_dir().as_deref(),
        outside.chooser.as_deref(),
        "the choosers open where the user chose to put the project"
    );
    assert_ne!(
        naivepost::ui::new_apply::chooser_dir(),
        None,
        "a project outside the root moves them: {:?}",
        naivepost::ui::new_apply::chooser_dir()
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f0_8_s5_a_project_already_there_is_not_applied() {
    common::pin_private_cwd();
    window_round();
}

/// S5: a name holding a project is refused; the session keeps its sources and no apply happens.
fn already_there_is_not_applied(app: &adw::Application) {
    let fixture = fixture_dir();
    let model = naivepost::project::load(&fixture).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    let before = ui::session_sources();
    assert!(!before.is_empty(), "the fixture has sources to keep");

    let root = common::temp_dir("already");
    // A project at `<root>/jan.naivepost` is refused as `dir = <root>`, `named = jan`.
    let taken = root.join("jan.naivepost");
    std::fs::create_dir_all(&taken).unwrap();
    naivepost::project::save(&naivepost::project::Project::default(), &taken).unwrap();

    let refused =
        new_project::create(&root, &root, "jan").expect_err("a project already there is refused");
    assert!(
        refused
            .contains("jan.naivepost is a project already \u{2014} open it, or pick another name"),
        "{refused}"
    );
    // The chooser callback's refusal arm, through the window's own door (`name_chosen`).
    let status = ui::find_status(window.upcast_ref()).expect("the window has a status line");
    ui::window::name_chosen(&root, Some(&taken), &status, &ui::session_handle());
    // S6 rebuilds the window on the new folder (a refusal keeps it): read the one that is up.
    let window = ui::window::main_window();
    assert_eq!(ui::state(&window).status, refused);
    assert_eq!(ui::session_sources(), before, "nothing half-applied");
    std::fs::remove_dir_all(&root).ok();
}
