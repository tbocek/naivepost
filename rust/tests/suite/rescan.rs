//! §03-shell F0.11 Rescan — sources whose files are gone drop out, every tab's readouts are re-read, the run
//! says "rescanned"; all decided by [`naivepost::rescan`].

use std::fs;
use std::path::{Path, PathBuf};

use crate::common;
use common::temp_dir_created as temp_dir;
use naivepost::cut::{self, Cut, Seg};
use naivepost::layout::Tree;
use naivepost::narrate_screen;
use naivepost::narration::{self, Entry, Narration};
use naivepost::project::{Project, Source};
use naivepost::rescan::{self, Refreshed, RESCANNED};
use naivepost::shell::{Page, Shell};

fn project_folder(tag: &str) -> (PathBuf, Tree) {
    let root = temp_dir(tag);
    let dir = root.join("talk.naivepost");
    fs::create_dir_all(dir.join("sources")).unwrap();
    for name in ["mic.wav", "second.wav", "cam.mp4"] {
        fs::write(dir.join("sources").join(name), b"audio").unwrap();
    }
    let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
    (root, tree)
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

fn session() -> Project {
    Project {
        sources: vec![
            source("project:sources/mic.wav", false, 1),
            source("project:sources/cam.mp4", true, 0),
        ],
        ..Default::default()
    }
}

fn run(root: &Path, tree: Option<&Tree>, project: &mut Project) -> rescan::Rescan {
    let dir = tree
        .map(|t| t.dir().to_path_buf())
        .unwrap_or_else(|| root.join("talk.naivepost"));
    rescan::rescan(project, root, &dir, tree)
}

#[test]
fn f0_11_s1_a_source_whose_file_is_gone_is_dropped_by_name() {
    // The drop is logged with the stored path, not the absolute one it resolved to.
    let (root, tree) = project_folder("s1-drop");
    let mut project = session();
    fs::remove_file(tree.dir().join("sources/mic.wav")).unwrap();

    let found = run(&root, Some(&tree), &mut project);

    assert_eq!(found.dropped, vec!["project:sources/mic.wav".to_string()]);
    assert_eq!(
        found.logs,
        vec!["!!! dropped project:sources/mic.wav -- it is no longer there".to_string()]
    );
    assert_eq!(project.sources.len(), 1);
    assert_eq!(project.sources[0].path, "project:sources/cam.mp4");

    fs::remove_dir_all(&root).ok();
}

#[test]
fn f0_11_s1_a_scan_that_finds_everything_there_drops_and_says_nothing() {
    let (root, tree) = project_folder("s1-intact");
    let mut project = session();

    let found = run(&root, Some(&tree), &mut project);

    assert!(found.dropped.is_empty());
    assert!(found.logs.is_empty());
    assert_eq!(project.sources.len(), 2);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn f0_11_s1_a_dropped_row_hands_its_voice_to_nobody() {
    // Voices are shared, not slots: a dropped recording frees nothing and every survivor keeps its voice.
    let (root, tree) = project_folder("s1-slot1");
    let mut project = Project {
        sources: vec![
            source("project:sources/mic.wav", false, 1),
            source("project:sources/cam.mp4", true, 0),
            source("project:sources/second.wav", false, 0),
        ],
        ..Default::default()
    };
    fs::remove_file(tree.dir().join("sources/mic.wav")).unwrap();

    let found = run(&root, Some(&tree), &mut project);

    assert_eq!(found.reassigned, None);
    assert!(
        project.sources.iter().all(|s| s.narrator == 0),
        "{:?}",
        project.sources
    );

    fs::remove_dir_all(&root).ok();
}

#[test]
fn f0_11_s1_slot_1_is_left_alone_when_its_holder_stayed() {
    // Re-assignment is only for a slot that lost its holder: untagging the narrator must not refill it.
    let (root, tree) = project_folder("s1-slot1-kept");
    let mut project = Project {
        sources: vec![
            source("project:sources/mic.wav", false, 0),
            source("project:sources/cam.mp4", true, 0),
        ],
        ..Default::default()
    };

    let found = run(&root, Some(&tree), &mut project);

    assert_eq!(found.reassigned, None);
    assert!(project.sources.iter().all(|s| s.narrator == 0));

    fs::remove_dir_all(&root).ok();
}

#[test]
fn f0_11_s2_the_readouts_cut_and_narration_are_all_refreshed() {
    // The two files are re-read from disk, not remembered.
    let (root, tree) = project_folder("s2-refresh");
    let mut project = session();
    fs::remove_file(tree.dir().join("sources/mic.wav")).unwrap();

    let found = run(&root, Some(&tree), &mut project);

    assert_eq!(
        found.refreshed,
        vec![
            Refreshed::Readouts,
            Refreshed::CutRebuild,
            Refreshed::NarrateReRead,
        ]
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn f0_11_s2_cut_and_narrate_re_read_what_is_on_disk_now() {
    let (root, tree) = project_folder("s2-files");
    let mut project = session();
    cut::save(
        &Cut {
            segs: vec![Seg {
                s: 0.0,
                e: 12.5,
                ..Default::default()
            }],
            ..Default::default()
        },
        &tree,
    )
    .unwrap();
    narration::save(
        &Narration {
            entries: vec![Entry {
                s: 0.0,
                e: 12.5,
                text: "the line on disk".to_string(),
                ..Default::default()
            }],
            silent: vec![],
        },
        &tree,
    )
    .unwrap();

    let found = run(&root, Some(&tree), &mut project);

    let cut = found.cut.expect("the cut on disk is re-read");
    assert_eq!(cut.segs.len(), 1);
    assert_eq!(cut.segs[0].e, 12.5);
    let narration_file = found.narration.expect("narration's file is re-read");
    assert_eq!(narration_file.entries[0].text, "the line on disk");

    fs::remove_file(tree.narration_json()).unwrap();
    let after = run(&root, Some(&tree), &mut project);
    assert_eq!(after.narration, Some(Narration::default()));

    fs::remove_dir_all(&root).ok();
}

#[test]
fn f0_11_s2_the_refreshed_files_drive_the_tabs_readouts() {
    let (root, tree) = project_folder("s2-readouts");
    let mut project = session();
    cut::save(
        &Cut {
            segs: vec![Seg {
                s: 0.0,
                e: 4.0,
                ..Default::default()
            }],
            ..Default::default()
        },
        &tree,
    )
    .unwrap();
    narration::save(
        &Narration {
            entries: vec![Entry {
                s: 0.0,
                e: 4.0,
                text: "a line".to_string(),
                ..Default::default()
            }],
            silent: vec![],
        },
        &tree,
    )
    .unwrap();
    fs::remove_file(tree.dir().join("sources/mic.wav")).unwrap();

    let found = run(&root, Some(&tree), &mut project);

    // Prepare counts the surviving rows; Cut and Narrate count what the scan re-read (this fixture wrote neither).
    let cut = found.cut.clone().unwrap();
    let narration_file = found.narration.clone().unwrap();
    let on = |page: Page| Shell {
        page,
        ..Default::default()
    };
    assert_eq!(
        on(Page::Prepare).inputs(Some(&tree), &project, &cut, &narration_file),
        "0 frames \u{2192} 0 vision \u{b7} 0 lines \u{2192} 0 fixer"
    );
    assert_eq!(
        on(Page::Cut).inputs(Some(&tree), &project, &cut, &Narration::default()),
        "1 clip(s)"
    );
    assert_eq!(
        on(Page::Narrate).inputs(Some(&tree), &project, &cut, &narration_file),
        narrate_screen::inputs_readout(
            1,
            naivepost::cut_screen::cut_seconds(&cut),
            0,
            0,
            false,
            true
        )
    );

    fs::remove_dir_all(&root).ok();
}

#[test]
fn f0_11_s2_a_session_with_no_project_folder_reads_back_no_files() {
    let root = temp_dir("s2-nofolder");
    let mut project = session();

    let found = run(&root, None, &mut project);

    assert_eq!(found.refreshed, vec![Refreshed::Readouts]);
    assert_eq!(found.cut, None);
    assert_eq!(found.narration, None);
    assert_eq!(found.dropped.len(), 2);

    fs::remove_dir_all(&root).ok();
}

#[test]
fn f0_11_s3_the_status_is_rescanned_whatever_the_scan_found() {
    let (root, tree) = project_folder("s3-status");
    let mut project = session();
    assert_eq!(run(&root, Some(&tree), &mut project).status, RESCANNED);

    fs::remove_file(tree.dir().join("sources/cam.mp4")).unwrap();
    assert_eq!(run(&root, Some(&tree), &mut project).status, RESCANNED);
    assert_eq!(RESCANNED, "rescanned");

    fs::remove_dir_all(&root).ok();
}
