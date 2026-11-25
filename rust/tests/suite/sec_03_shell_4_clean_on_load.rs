//! §03-shell §4 Sources list, the load side: both doors that take a project on (Open, launch) clear the
//! contradictory flags and auto-fill slot 1 after a strip.

use std::fs;
use std::path::{Path, PathBuf};

use crate::common;
use adw::prelude::*;
use common::source_row as row;
use gtk4 as gtk;
use naivepost::project::Project;
use naivepost::{open_project, ui};

const ITEM: &str =
    "sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it";

/// A real `.naivepost` folder listing `rows`, each with a file on disk, so only the flags are wrong.
fn dirty_folder(dir: &Path, rows: &[naivepost::project::Source]) -> PathBuf {
    let folder = dir.join("dirty.naivepost");
    fs::create_dir_all(folder.join("sources")).expect("sources folder");
    for source in rows {
        let name = source.path.rsplit('/').next().unwrap_or(&source.path);
        fs::write(folder.join("sources").join(name), "bytes").expect("source file");
    }
    let project = Project {
        sources: rows.to_vec(),
        ..Default::default()
    };
    naivepost::project::save(&project, &folder).expect("the project writes");
    folder
}

/// Two rows on voice 1 (allowed), a voice past the last one, and footage on an audio file.
fn contradictory_rows() -> Vec<naivepost::project::Source> {
    vec![
        row("project:sources/cam.wav", false, 1),
        row("project:sources/second.wav", false, 1),
        row("project:sources/wild.mkv", false, 9),
        row("project:sources/mic.wav", true, 0),
    ]
}

/// A clean load is not talked to and keeps what the user left in slot 1: the auto-fill answers a strip only.
#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_a_clean_load_keeps_what_the_user_left_in_slot_1(
) {
    common::pin_private_cwd();
    let root = common::temp_dir_created("clean-quiet");
    let rows = vec![
        row("project:sources/cam.mkv", true, 1),
        row("project:sources/mic.wav", false, 2),
    ];
    let folder = dirty_folder(&root, &rows);

    let applied =
        open_project::apply(&folder, |path| path.is_file()).expect("a good project opens");

    assert_eq!(
        applied.project.sources[0].narrator, 1,
        "{ITEM}: the holder stays"
    );
    assert_eq!(
        applied.project.sources[1].narrator, 2,
        "{ITEM}: the second slot stays"
    );
    assert!(
        applied.lines.is_empty(),
        "{ITEM}: a clean load has nothing to report: {:?}",
        applied.lines
    );
    fs::remove_dir_all(&root).ok();
}

/// A load that drops a missing recording seats nobody in its place; every other row keeps its voice.
#[test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_a_load_that_dropped_a_voice_moves_nobody(
) {
    common::pin_private_cwd();
    let root = common::temp_dir_created("clean-dropped-slot1");
    let folder = root.join("gone.naivepost");
    fs::create_dir_all(folder.join("sources")).expect("sources folder");
    for name in ["mic.wav", "cam.mkv"] {
        fs::write(folder.join("sources").join(name), "bytes").expect("source file");
    }
    let project = Project {
        sources: vec![
            row("project:sources/old.wav", false, 1),
            row("project:sources/mic.wav", false, 2),
            row("project:sources/cam.mkv", true, 3),
        ],
        ..Default::default()
    };
    naivepost::project::save(&project, &folder).expect("the project writes");

    let applied = open_project::apply(&folder, |path| path.is_file())
        .expect("a project with one missing source still opens");
    assert_eq!(
        applied.dropped,
        ["project:sources/old.wav"],
        "{ITEM}: only the missing row goes"
    );
    let voices = |sources: &[naivepost::project::Source]| -> Vec<u32> {
        sources.iter().map(|source| source.narrator).collect()
    };
    assert_eq!(
        voices(&applied.project.sources),
        [2, 3],
        "{ITEM}: nobody was moved into the dropped row's voice"
    );
    let (launched, _) = ui::launch::load_for_launch(&folder);
    assert_eq!(voices(&launched.sources), [2, 3]);
    fs::remove_dir_all(&root).ok();
}

static RAN_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[gtk::test]
fn sec_03_shell_4_sources_list_lives_on_prepare_specified_here_because_the_shell_snapshots_it_the_open_button_clears_what_the_file_could_not_mean(
) {
    let app = adw::Application::builder()
        .application_id(format!("org_naivepost.clean_load_{}", std::process::id()))
        .build();
    app.register(None::<&gio::Cancellable>).expect("register");
    open_through_the_open_button(&app);
    assert!(
        RAN_OPEN.load(std::sync::atomic::Ordering::SeqCst),
        "the Open-button check never ran"
    );
}

/// Press the real Open button, then hand the same folder to the chooser's callback (`ui::open_folder`): the
/// desktop's sheet cannot be typed into headlessly.
fn open_through_the_open_button(app: &adw::Application) {
    let root = common::temp_dir_created("clean-open");
    let folder = dirty_folder(&root, &contradictory_rows());
    let model = Project::default();
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    ui::open_button(&window)
        .expect("the header bar has an Open button")
        .emit_clicked();
    assert!(
        ui::window::last_open_ask_for_test().is_some(),
        "{ITEM}: the Open press did not put up its chooser"
    );

    let bar = ui::run_bar(&window).expect("the window carries a run bar");
    let status = ui::find_status(window.upcast_ref()).expect("the window has a status line");
    let session = ui::session_handle();

    let opened = ui::open_folder(&bar, &status, &session, &folder);
    assert!(
        opened,
        "{ITEM}: opening a hand-edited project still succeeds"
    );
    // F0.9 S4 builds the window again on the opened folder, so its session is the one the open filled.
    let session = ui::session_handle();

    let held = session.borrow();
    assert_eq!(
        held.sources.len(),
        4,
        "{ITEM}: nothing was dropped, only flagged wrong"
    );
    assert_eq!(
        held.sources[1].narrator, 1,
        "{ITEM}: a shared voice is kept on the open"
    );
    assert_eq!(
        held.sources[2].narrator, 1,
        "{ITEM}: the out-of-range voice is voice 1 after the open"
    );
    assert!(
        !held.sources[3].footage,
        "{ITEM}: footage survived on an audio file"
    );
    drop(held);
    let log = ui::window_logs();
    assert!(
        log.iter()
            .any(|line| line.contains("voice 9 is past the last one -- voice 1")),
        "{ITEM}: the open never logged the strip: {log:?}"
    );

    fs::remove_dir_all(&root).ok();
    window.close();
    RAN_OPEN.store(true, std::sync::atomic::Ordering::SeqCst);
}
