//! §03-shell.md F0.10 Save as — through the window: a save writes the session the window holds, into the folder
//! a rename moved it to, through the chooser callback's door (`ui::save_apply::save_named`).

use std::path::{Path, PathBuf};

use crate::common;
use adw::prelude::*;
use common::temp_dir_created as temp_dir;
use gtk4 as gtk;
use naivepost::project::{self, Project};
use naivepost::save_as::{self, SAVED};
use naivepost::ui;

/// `g_application_run` runs once per process: the checks share one `connect_activate`, each flagging it ran.
fn window_round() {
    common::one_app_round(|app| {
        check_live_session_is_what_gets_saved(app);
        RAN_LIVE.store(true, std::sync::atomic::Ordering::SeqCst);
        check_rename_moves_the_window_too(app);
        RAN_RENAME.store(true, std::sync::atomic::Ordering::SeqCst);
        check_plan_follows_a_rename(app);
        RAN_PLAN.store(true, std::sync::atomic::Ordering::SeqCst);
        check_refused_move_leaves_the_folder_alone(app);
        RAN_REFUSED_MOVE.store(true, std::sync::atomic::Ordering::SeqCst);
        check_button_refused_during_a_run(app);
        RAN_BUTTON.store(true, std::sync::atomic::Ordering::SeqCst);
    });
}

static RAN_LIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_RENAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_PLAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_REFUSED_MOVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_BUTTON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn ran(flag: &std::sync::atomic::AtomicBool) -> bool {
    flag.load(std::sync::atomic::Ordering::SeqCst)
}

/// One footage source: a page whose prerequisites are missing is bounced back to Prepare, and the checks need Cut.
fn plant(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).expect("project folder");
    project::save(
        &Project {
            sources: vec![naivepost::project::Source {
                path: "project:sources/talk.mkv".to_string(),
                footage: true,
                ..Default::default()
            }],
            ..Default::default()
        },
        dir,
    )
    .expect("project written");
    dir.to_path_buf()
}

fn status(window: &adw::ApplicationWindow) -> gtk::Label {
    ui::find_status(window.upcast_ref()).expect("the shell has a status line")
}

/// Read while the slot belongs to this check's window: it is one per process and later windows overwrite it.
fn opened_now() -> Option<PathBuf> {
    naivepost::startup::open_dir_if_set()
}

/// The launch folder is `root` and the planted project is its working copy, so "the open folder" is one path.
fn window_at(app: &adw::Application, root: &Path) -> (adw::ApplicationWindow, PathBuf) {
    let open = naivepost::startup::session_dir(root);
    std::env::set_current_dir(root).expect("cwd pinned to this check's root");
    let model = project::load(&open).expect("the planted working copy loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    ui::window::clear_logs_for_test();
    (window, open)
}

fn check_live_session_is_what_gets_saved(app: &adw::Application) {
    let root = temp_dir("f10-live");
    let folder = plant(&naivepost::startup::session_dir(&root));
    let (window, open) = window_at(app, &root);
    assert_eq!(open, folder);

    let session = ui::session_handle();
    session.borrow_mut().context = "edited after the window opened".to_string();

    // The planted folder holds only its project file, so nothing is logged as moved.
    let saved = ui::save_apply::save_named(&session, &status(&window), &folder, "jan")
        .expect("a new name saves");
    assert_eq!(saved.status, SAVED);
    assert_eq!(status(&window).text().as_str(), SAVED, "S4's sentence");
    assert_eq!(saved.path, root.join("jan.naivepost"));

    let on_disk = project::load(&saved.path).expect("the saved file reads back");
    assert_eq!(
        on_disk.context, "edited after the window opened",
        "the file holds what the window holds, not what the launch handed over"
    );

    std::fs::remove_dir_all(&root).ok();
}

fn check_rename_moves_the_window_too(app: &adw::Application) {
    let root = temp_dir("f10-rename");
    let jan = plant(&naivepost::startup::session_dir(&root));
    std::fs::write(jan.join("render.mp4"), b"the whole video").expect("an output to move");
    let (window, _open) = window_at(app, &root);
    let session = ui::session_handle();
    let was_open = opened_now().expect("a window always names a folder");
    assert_eq!(was_open, jan);

    let feb = root.join("feb.naivepost");
    let saved = ui::save_apply::save_named(&session, &status(&window), &was_open, "feb")
        .expect("a free name renames");
    assert_eq!(saved.path, feb);
    assert!(!jan.exists(), "never a copy: the old folder is gone");
    assert_eq!(
        std::fs::read(feb.join("render.mp4")).unwrap(),
        b"the whole video",
        "the outputs followed the name"
    );
    assert_eq!(
        naivepost::startup::open_dir_if_set().as_deref(),
        Some(feb.as_path()),
        "the window now believes the renamed folder is the one it has open"
    );
    assert_eq!(
        ui::line_root().as_deref(),
        Some(feb.as_path()),
        "the red line is saved under the renamed folder"
    );
    assert_eq!(
        ui::window::narrate_session_tree().map(|tree| tree.dir().to_path_buf()),
        Some(feb.clone()),
        "and the pages' session is the renamed folder"
    );
    assert!(
        ui::window_logs()
            .iter()
            .any(|line| line == &format!(">>> moved the output folder to {}", feb.display())),
        "the move is logged: {:?}",
        ui::window_logs()
    );
    assert_eq!(status(&window).text().as_str(), SAVED);
    // The next launch opens the renamed folder from this root, and the header names it now.
    let paths = naivepost::settings::from_environment().expect("the run's own settings folder");
    let conf = naivepost::settings::read(&paths).expect("the settings read back");
    let root_key = std::env::current_dir().unwrap().display().to_string();
    assert_eq!(
        conf.projects.get(&root_key).map(String::as_str),
        Some(
            feb.join(project::PROJECT_FILE)
                .display()
                .to_string()
                .as_str()
        ),
        "the remembered project for this root is the renamed one: {:?}",
        conf.projects
    );
    let title = ui::window_doors::project_title_of()
        .expect("the header's title")
        .text()
        .to_string();
    assert!(
        title.contains("feb"),
        "the header names the renamed folder: {title}"
    );

    // The second save goes to the new folder: same name, so nothing moves and no second `>>> moved` line.
    ui::window::clear_logs_for_test();
    let again = ui::save_apply::save_named(&session, &status(&window), &feb, "feb")
        .expect("saving under the name it already has just writes the file");
    assert_eq!(again.path, feb);
    assert_eq!(
        again.logs,
        Vec::<String>::new(),
        "nothing moved the second time"
    );
    assert_eq!(status(&window).text().as_str(), SAVED);
    assert!(
        !ui::window_logs()
            .iter()
            .any(|line| line.starts_with(">>> moved")),
        "no move claimed when nothing moved: {:?}",
        ui::window_logs()
    );
    assert!(feb.join(project::PROJECT_FILE).is_file());
    assert!(
        !jan.exists(),
        "and the second save did not recreate the old folder"
    );

    std::fs::remove_dir_all(&root).ok();
}

/// Plan follows a rename too: typed on Plan, saved under a new name while it shows, typed on, the plan is written
/// into the renamed folder and the old one is not made anew for it (first build: Plan kept the old folder).
fn check_plan_follows_a_rename(app: &adw::Application) {
    let root = temp_dir("f10-plan");
    let mar = plant(&naivepost::startup::session_dir(&root));
    let (window, _open) = window_at(app, &root);
    let session = ui::session_handle();
    let stack: adw::ViewStack = common::find_named(&window, "plan-page")
        .and_then(|page| page.ancestor(adw::ViewStack::static_type()))
        .and_then(|stack| stack.downcast().ok())
        .expect("Plan is a tab of the window");
    stack.set_visible_child_name(ui::plan_proto_window::TAB);
    common::settle();
    common::find_named(&window, "plan-add-topic")
        .and_then(|add| add.downcast::<gtk::Button>().ok())
        .expect("+ Topic on the overview")
        .emit_clicked();
    common::settle();
    let input = || -> gtk::TextView {
        common::find_named(&window, "plan-brief")
            .expect("the topic's input")
            .downcast()
            .unwrap()
    };
    input().buffer().set_text("Typed before the Save.");

    let apr = root.join("apr.naivepost");
    ui::save_apply::save_named(&session, &status(&window), &mar, "apr").expect("a free name renames");
    input().buffer().set_text("Typed after the Save.");
    // Leaving the tab writes what is owed.
    stack.set_visible_child_name("Prepare");
    common::settle();
    let plan = std::fs::read_to_string(apr.join(naivepost::plan_proto::PLAN_FILE)).unwrap_or_default();
    assert!(
        plan.contains("Typed after the Save."),
        "the plan is written into the renamed folder: {plan:?}"
    );
    assert!(!mar.exists(), "and the old folder is not made anew for it");
    window.close();
    std::fs::remove_dir_all(&root).ok();
}

/// The window keeps the original folder as the open one: a move that did not happen must not re-point the session.
fn check_refused_move_leaves_the_folder_alone(app: &adw::Application) {
    let root = temp_dir("f10-refused");
    let apr = plant(&naivepost::startup::session_dir(&root));
    std::fs::write(apr.join("render.mp4"), b"the whole video").expect("an output to count");
    let taken = root.join("taken.naivepost");
    std::fs::create_dir_all(&taken).expect("the taken folder");
    std::fs::write(taken.join("somebody-elses.mp4"), b"not ours").expect("work in the way");
    let (window, _open) = window_at(app, &root);
    let session = ui::session_handle();
    let before_refusal = opened_now();
    let was_open = before_refusal
        .clone()
        .expect("a window always names a folder");

    let err = ui::save_apply::save_named(&session, &status(&window), &was_open, "taken")
        .expect_err("a folder with work in it is not overwritten");
    assert!(
        err.starts_with("!!! could not move the output folder to "),
        "{err}"
    );
    assert_eq!(
        status(&window).text().as_str(),
        err,
        "the refusal is said, not swallowed"
    );
    assert!(
        ui::window_logs().iter().any(|line| line == &err),
        "and logged, because it names where the files still are: {:?}",
        ui::window_logs()
    );
    assert!(apr.join("render.mp4").is_file(), "the files stayed put");
    assert_eq!(
        fs_read_marker(&taken),
        Some(b"not ours".to_vec()),
        "nothing was written into the folder that was in the way"
    );
    assert_eq!(
        opened_now(),
        before_refusal,
        "a refused move leaves the window on the folder it was already on"
    );

    std::fs::remove_dir_all(&root).ok();
}

fn fs_read_marker(path: &Path) -> Option<Vec<u8>> {
    std::fs::read(path.join("somebody-elses.mp4")).ok()
}

fn check_button_refused_during_a_run(app: &adw::Application) {
    let root = temp_dir("f10-button");
    let folder = plant(&naivepost::startup::session_dir(&root));
    let (window, seeded) = window_at(app, &root);
    assert_eq!(
        naivepost::startup::open_dir_if_set().as_deref(),
        Some(seeded.as_path())
    );

    // A run under way, started the way ▶ starts one.
    let model = project::load(&folder).expect("the planted working copy loads");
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
    ui::save_button(&window)
        .expect("the header bar has a Save button")
        .emit_clicked();
    assert_eq!(ui::state(&window).status, save_as::RUN_REFUSAL);
    assert!(
        ui::window_logs()
            .iter()
            .any(|line| line == save_as::RUN_REFUSAL),
        "the refusal is logged too: {:?}",
        ui::window_logs()
    );
    // Read back from the build, not recomputed: earlier checks in this binary moved the slot.
    assert_eq!(
        naivepost::startup::open_dir_if_set().as_deref(),
        Some(seeded.as_path()),
        "a refused save does not move the window's folder"
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f0_10_s4_a_save_writes_the_live_session_not_the_one_the_window_opened_with() {
    window_round();
    assert!(ran(&RAN_LIVE), "the live-session check never ran");
}

#[test]
fn f0_10_s3_a_rename_moves_the_folder_and_the_window_follows_it() {
    window_round();
    assert!(ran(&RAN_RENAME), "the rename check never ran");
}

#[test]
fn f0_10_s3_plan_typed_after_a_rename_is_kept_in_the_renamed_folder() {
    window_round();
    assert!(ran(&RAN_PLAN), "the Plan rename check never ran");
}

#[test]
fn f0_10_s3_a_refused_move_says_where_the_files_stay_and_leaves_the_folder_alone() {
    window_round();
    assert!(ran(&RAN_REFUSED_MOVE), "the refused-move check never ran");
}

#[test]
fn f0_10_s1_the_save_button_is_still_refused_during_a_run() {
    window_round();
    assert!(ran(&RAN_BUTTON), "the button-refusal check never ran");
}
