//! §03-shell F0.11 Rescan, the refresh half through the real ⟳ button: on a press where the page stays put, the
//! readouts refresh, Cut rebuilds and Narrate re-reads its file (S2).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use gtk4 as gtk;
use naivepost::cut::{self, Cut, Seg};
use naivepost::layout::Tree;
use naivepost::narration::{self, Entry, Narration};
use naivepost::project::{self, Project, Source};
use naivepost::rescan::RESCANNED;
use naivepost::shell::Page;
use naivepost::ui;

/// One application entered once (GTK allows one `g_application_run` per process); the checks run inside it.
fn window_round() {
    common::one_app_round(|app| {
        check_readouts_refreshed(app);
        RAN_READOUTS.store(true, Ordering::SeqCst);
        check_cut_rebuilt(app);
        RAN_CUT.store(true, Ordering::SeqCst);
        check_narrate_reread(app);
        RAN_NARRATE.store(true, Ordering::SeqCst);
        check_pruned_list_written_back(app);
        RAN_WRITEBACK.store(true, Ordering::SeqCst);
        check_slot_1_persisted(app);
        RAN_SLOT1.store(true, Ordering::SeqCst);
        check_a_file_gone_while_open_leaves_the_list(app);
        RAN_REDRAWN.store(true, Ordering::SeqCst);
    });
}

static RAN_READOUTS: AtomicBool = AtomicBool::new(false);
static RAN_CUT: AtomicBool = AtomicBool::new(false);
static RAN_NARRATE: AtomicBool = AtomicBool::new(false);
static RAN_WRITEBACK: AtomicBool = AtomicBool::new(false);
static RAN_SLOT1: AtomicBool = AtomicBool::new(false);
static RAN_REDRAWN: AtomicBool = AtomicBool::new(false);

/// A root named after the check: a pid-only name is shared, and F0.10's Save As renames cwd's folder.
fn session_folder(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("np-f11-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("temp root");
    std::env::set_current_dir(&root).expect("cwd pinned to this check's root");
    naivepost::startup::session_dir(&root)
}

fn source(path: &str, footage: bool, narrator: u32) -> Source {
    Source {
        path: path.to_string(),
        footage,
        narrator,
        sepvoice: true,
        tracks: vec![],
        sound_off: false,
        sound_from: Vec::new(),
        group: String::new(),
        clip: false,
    }
}

/// Two footage rows (one file already deleted), a cut and a narration: with footage no page locks on the drop.
fn plant(name: &str) -> (PathBuf, Tree) {
    let dir = session_folder(name);
    fs::create_dir_all(dir.join("sources")).expect("sources/");
    fs::write(dir.join("sources/talk.mkv"), b"video").expect("the surviving file is real");
    // `gone.mkv` is NOT written: it is the row the scan must drop, and its frames and transcript make the count move.
    let inputs = dir.join("prepare").join("inputs");
    let frames = inputs.join("frames").join("gone");
    fs::create_dir_all(&frames).expect("frames/");
    for index in 0..3 {
        fs::write(frames.join(format!("frame{index}.png")), b"png").expect("a counted frame");
    }
    let lane = inputs.join("gone");
    fs::create_dir_all(&lane).expect("the lane's input folder");
    fs::write(lane.join("transcript.tsv"), "one\ntwo\n").expect("a counted transcript");
    project::save(
        &Project {
            sources: vec![
                source("project:sources/talk.mkv", true, 1),
                source("project:sources/gone.mkv", true, 0),
            ],
            ..Default::default()
        },
        &dir,
    )
    .expect("session written");
    let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
    cut::save(
        &Cut {
            segs: vec![
                Seg {
                    s: 0.0,
                    e: 4.0,
                    ..Default::default()
                },
                Seg {
                    s: 4.0,
                    e: 9.0,
                    cam: 1,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        &tree,
    )
    .expect("cut on disk");
    narration::save(
        &Narration {
            entries: vec![
                Entry {
                    s: 0.0,
                    e: 4.0,
                    text: "line one".into(),
                    ..Default::default()
                },
                Entry {
                    s: 4.0,
                    e: 9.0,
                    text: "line two".into(),
                    ..Default::default()
                },
            ],
            silent: vec![],
        },
        &tree,
    )
    .expect("narration on disk");
    (dir, tree)
}

/// A window on the Cut tab, which stays there through the press.
fn cut_window(app: &adw::Application, dir: &Path) -> adw::ApplicationWindow {
    let window = prepare_window(app, dir);
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_by_name::<()>("clicked", &[]);
    assert_eq!(
        ui::state(&window).page,
        Page::Cut,
        "the check starts on Cut"
    );
    window
}

/// The same, left on Prepare -- the page whose readout row counts the session's own rows.
fn prepare_window(app: &adw::Application, dir: &Path) -> adw::ApplicationWindow {
    let model = project::load(dir).expect("the planted session loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    ui::window::clear_logs_for_test();
    window
}

fn press_rescan(window: &adw::ApplicationWindow) {
    ui::rescan_button(window)
        .expect("the header bar has a Rescan button")
        .emit_clicked();
}

fn inputs_text(window: &adw::ApplicationWindow) -> String {
    common::settle_workers();
    ui::inputs_readout(window)
        .expect("the bottom row carries the Inputs readout")
        .text()
        .to_string()
}

/// Closes the window before its folder goes: its close hook flushes the session beside the cwd (F0.5 §2 S6).
fn retire(window: adw::ApplicationWindow) {
    window.close();
    glib::MainContext::default().iteration(false);
}

/// Lines in the Narrate list, the empty-state placeholder excluded.
fn narrate_row_count(window: &adw::ApplicationWindow) -> usize {
    let list = common::widget_in(window, "narrate-lines")
        .and_then(|w| w.downcast::<gtk::ListBox>().ok())
        .expect("the Narrate page carries its line list");
    (0..)
        .take_while(|i| list.row_at_index(*i).is_some())
        .count()
}

/// S2 clause 1: the readouts come off the refreshed session, on a press where nothing vanished.
fn check_readouts_refreshed(app: &adw::Application) {
    let (dir, _tree) = plant("f11-readouts");
    // Prepare, not Cut: Cut's row counts clips, which a scan does not change.
    let window = prepare_window(app, &dir);
    assert_eq!(
        inputs_text(&window),
        "Inputs: 3 frames \u{2192} 1 vision \u{b7} 2 lines \u{2192} 1 fixer",
        "before: the dropped row's frames and lines are counted"
    );

    press_rescan(&window);

    assert_eq!(
        ui::state(&window).status,
        RESCANNED,
        "S3 said it whatever the scan found"
    );
    assert_eq!(
        ui::state(&window).page,
        Page::Prepare,
        "the page stayed: this was no vanished-bounce"
    );
    assert!(
        ui::window_logs()
            .iter()
            .any(|line| line == "!!! dropped project:sources/gone.mkv -- it is no longer there"),
        "S1 named the dropped row: {:?}",
        ui::window_logs()
    );
    assert_eq!(
        inputs_text(&window),
        "Inputs: 0 frames \u{2192} 0 vision \u{b7} 0 lines \u{2192} 0 fixer",
        "the readout followed the drop"
    );
    retire(window);
    fs::remove_dir_all(naivepost::startup::session_dir(
        &std::env::current_dir().unwrap(),
    ))
    .ok();
}

/// S2 clause 2: the Cut page shows the cut on disk, not the stale one the window held.
fn check_cut_rebuilt(app: &adw::Application) {
    let (dir, _tree) = plant("f11-cut");
    let window = cut_window(app, &dir);
    // Stale state the way a review press leaves it: three segs no file on disk has.
    ui::seed_review_cut(&Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 1.0,
                ..Default::default()
            },
            Seg {
                s: 1.0,
                e: 2.0,
                ..Default::default()
            },
            Seg {
                s: 2.0,
                e: 3.0,
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    assert_eq!(
        ui::review_cut_segs_count(),
        3,
        "the stale cut is what the window holds"
    );

    press_rescan(&window);

    let held = ui::review_cut_segs();
    assert_eq!(
        held.len(),
        2,
        "the strip now paints the cut that is on disk"
    );
    assert_eq!((held[0].s, held[0].e), (0.0, 4.0));
    assert_eq!((held[1].s, held[1].e), (4.0, 9.0));
    retire(window);
    fs::remove_dir_all(naivepost::startup::session_dir(
        &std::env::current_dir().unwrap(),
    ))
    .ok();
}

/// S2 clause 3: Narrate's rows come from the file it just re-read, not from what was published before.
fn check_narrate_reread(app: &adw::Application) {
    let (dir, tree) = plant("f11-narrate");
    let window = cut_window(app, &dir);
    ui::tab_button(&window, Page::Narrate)
        .expect("the shell has a Narrate tab")
        .emit_by_name::<()>("clicked", &[]);
    // Publish a DIFFERENT number of lines than the file holds, so stale rows are observable.
    let mut stale = ui::read_state();
    stale.entries = vec![Entry {
        s: 0.0,
        e: 1.0,
        text: "a line the file does not have".into(),
        ..Default::default()
    }];
    ui::set_state(stale);
    ui::refresh(&window);
    assert_eq!(
        narrate_row_count(&window),
        1,
        "the page shows the stale publication"
    );

    press_rescan(&window);

    let on_disk = narration::load(&tree).expect("the record reads back");
    assert_eq!(on_disk.entries.len(), 2, "the file has two lines");
    assert_eq!(
        narrate_row_count(&window),
        on_disk.entries.len(),
        "the page re-read its file instead of keeping what was published"
    );
    // The rows are the file's words, not merely two of them: a rebuild that appended would pass the count.
    let mut texts: Vec<String> = Vec::new();
    for index in 0.. {
        let Some(box_) = common::widget_in(&window, &format!("line-text-{index}")) else {
            break;
        };
        texts.push(naivepost::ui::narrate_row::box_text(
            box_.downcast::<gtk::TextView>()
                .expect("a line's text box is a wrapped TextView")
                .as_ref(),
        ));
    }
    for entry in &on_disk.entries {
        assert!(
            texts.iter().any(|t| t.contains(&entry.text)),
            "the line {:?} from the file is on the page: {texts:?}",
            entry.text
        );
    }
    assert!(
        !texts
            .iter()
            .any(|t| t.contains("a line the file does not have")),
        "the stale line is off the page: {texts:?}"
    );
    retire(window);
    fs::remove_dir_all(naivepost::startup::session_dir(
        &std::env::current_dir().unwrap(),
    ))
    .ok();
}

/// S1: the pruned list reaches `naivepost.json`, or the next launch shows the dead row again.
fn check_pruned_list_written_back(app: &adw::Application) {
    let (dir, _tree) = plant("f11-writeback");
    let window = cut_window(app, &dir);

    press_rescan(&window);

    let saved = project::load(&dir).expect("the session file reads back");
    let paths: Vec<&str> = saved
        .sources
        .iter()
        .map(|source| source.path.as_str())
        .collect();
    assert_eq!(
        paths,
        vec!["project:sources/talk.mkv"],
        "only the survivor is stored"
    );
    retire(window);
    fs::remove_dir_all(naivepost::startup::session_dir(
        &std::env::current_dir().unwrap(),
    ))
    .ok();
}

/// A row left drawn for a gone file would send every row button below it to the wrong source.
fn check_a_file_gone_while_open_leaves_the_list(app: &adw::Application) {
    let (dir, _tree) = plant("f11-redrawn");
    fs::write(dir.join("sources/gone.mkv"), b"video").expect("there when the window opens");
    let window = prepare_window(app, &dir);
    common::settle();
    let before = naivepost::ui::source_rows_refresh::drawn_rows(&window);
    assert_eq!(before, 2, "both rows drawn at the start");
    fs::remove_file(dir.join("sources/gone.mkv")).expect("gone while the window is open");
    press_rescan(&window);
    common::settle();
    assert_eq!(
        naivepost::ui::source_rows_refresh::drawn_rows(&window),
        1,
        "the list on screen is the pruned one"
    );
    retire(window);
    fs::remove_dir_all(naivepost::startup::session_dir(
        &std::env::current_dir().unwrap(),
    ))
    .ok();
}

/// S1 through the button: the row on voice 1 is dropped and the survivor lands on disk as it was.
fn check_slot_1_persisted(app: &adw::Application) {
    let dir = session_folder("f11-slot1");
    fs::create_dir_all(dir.join("sources")).expect("sources/");
    fs::write(dir.join("sources/mic.wav"), b"audio").expect("the surviving recording is real");
    project::save(
        &Project {
            sources: vec![
                source("project:sources/dead.wav", false, 1),
                source("project:sources/mic.wav", false, 0),
            ],
            ..Default::default()
        },
        &dir,
    )
    .expect("session written");
    let model = project::load(&dir).expect("the planted session loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    ui::window::clear_logs_for_test();

    press_rescan(&window);

    let saved = project::load(&dir).expect("the session file reads back");
    // Voices are not exclusive: a dropped row frees nothing, and the survivor keeps the number it had.
    assert!(
        saved.sources.iter().all(|source| source.narrator == 0),
        "nobody was moved into the dropped row's voice: {:?}",
        saved.sources
    );
    assert_eq!(
        saved.sources.len(),
        1,
        "the dead row did not survive either"
    );
    retire(window);
    fs::remove_dir_all(naivepost::startup::session_dir(
        &std::env::current_dir().unwrap(),
    ))
    .ok();
}

#[test]
fn f0_11_s2_a_rescan_refreshes_the_readouts_without_the_page_being_locked() {
    window_round();
    assert!(
        RAN_READOUTS.load(Ordering::SeqCst),
        "the readouts check never ran"
    );
}

#[test]
fn f0_11_s2_a_rescan_rebuilds_the_cut_page_from_what_is_on_disk() {
    window_round();
    assert!(
        RAN_CUT.load(Ordering::SeqCst),
        "the Cut-rebuild check never ran"
    );
}

#[test]
fn f0_11_s2_a_rescan_makes_narrate_re_read_its_file() {
    window_round();
    assert!(
        RAN_NARRATE.load(Ordering::SeqCst),
        "the Narrate re-read check never ran"
    );
}

#[test]
fn f0_11_s1_the_pruned_list_is_written_back() {
    window_round();
    assert!(
        RAN_WRITEBACK.load(Ordering::SeqCst),
        "the write-back check never ran"
    );
}

#[test]
fn f0_11_s1_a_rescan_reassigns_slot_1_and_persists_it() {
    window_round();
    assert!(
        RAN_SLOT1.load(Ordering::SeqCst),
        "the slot-1 check never ran"
    );
}

#[test]
fn f0_11_a_rescan_redraws_the_sources_list() {
    window_round();
    assert!(
        RAN_REDRAWN.load(Ordering::SeqCst),
        "the redraw check never ran"
    );
}
