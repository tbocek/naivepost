//! §03-shell.md §4 (new) **groups**: a name typed beside "Add source files…" tags the files added at that
//! press; the list draws a group under one header whose controls set every file of it, and files without a
//! group stay flat.

use crate::common;
use adw::prelude::*;
use common::source_row as row;
use gtk4 as gtk;
use naivepost::project::{Project, Source};
use naivepost::sources::{self, Line};
use naivepost::ui;

fn grouped(path: &str, footage: bool, group: &str) -> Source {
    Source {
        group: group.to_string(),
        ..row(path, footage, 1)
    }
}

/// Two takes of camera A around a loose file, then a sound recording of the same group.
fn session() -> Project {
    Project {
        sources: vec![
            grouped("project:sources/a1.mkv", true, "cam A"),
            row("project:sources/loose.mkv", true, 1),
            grouped("project:sources/a2.mkv", true, "cam A"),
            grouped("project:sources/a.wav", false, "cam A"),
            grouped("project:sources/b1.mkv", true, "cam B"),
        ],
        ..Default::default()
    }
}

#[test]
fn sec_03_shell_4_groups_a_group_stands_where_its_first_file_does() {
    assert_eq!(
        sources::lines(&session()),
        vec![
            Line::Group {
                name: "cam A".into(),
                members: vec![0, 2, 3]
            },
            Line::Row(1),
            Line::Group {
                name: "cam B".into(),
                members: vec![4]
            },
        ]
    );
    // No group anywhere: the list is the flat one it always was.
    let mut flat = session();
    for source in &mut flat.sources {
        source.group.clear();
    }
    assert_eq!(
        sources::lines(&flat),
        (0..5).map(Line::Row).collect::<Vec<_>>()
    );
}

#[test]
fn sec_03_shell_4_groups_a_header_press_sets_every_file_that_has_the_control() {
    let mut project = session();
    // 🎥 and 🔈 are a video's: the sound recording of the group is left alone, the loose row too.
    assert_eq!(sources::group_set_footage(&mut project, "cam A", false), 2);
    assert_eq!(
        sources::group_set_own_sound(&mut project, "cam A", false),
        2
    );
    assert!(!project.sources[0].footage && !project.sources[2].footage);
    assert!(project.sources[0].sound_off && project.sources[2].sound_off);
    assert!(!project.sources[3].sound_off && project.sources[1].footage);
    assert!(!sources::group_all(&project, "cam A", |s| {
        sources::is_video_row(s).then_some(s.footage)
    }));

    // 🎤: one voice for the whole group, the one after the header's.
    project.sources[2].narrator = 3;
    assert_eq!(sources::group_voice(&project, "cam A"), None);
    assert_eq!(sources::group_voice_face(None), "\u{2026}");
    assert_eq!(sources::group_cycle_voice(&mut project, "cam A"), 2);
    assert_eq!(sources::group_voice(&project, "cam A"), Some(2));
    assert_eq!(
        project.sources[1].narrator, 1,
        "the loose row keeps its voice"
    );

    assert_eq!(sources::group_set_sepvoice(&mut project, "cam A", true), 3);
    assert!(sources::group_all(&project, "cam A", |s| Some(s.sepvoice)));

    assert_eq!(sources::group_remove(&mut project, "cam A"), 3);
    let left: Vec<&str> = project.sources.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(
        left,
        ["project:sources/loose.mkv", "project:sources/b1.mkv"]
    );
    assert_eq!(
        sources::group_removal_status("cam A", 3, 2),
        "removed group cam A (3 file(s)) -- 2 source(s) left"
    );
}

#[test]
fn sec_03_shell_4_groups_an_added_file_takes_the_group_of_the_press() {
    let dir = common::temp_dir_created("sources-groups");
    let project_dir = dir.join("p.naivepost");
    std::fs::create_dir_all(project_dir.join("sources")).unwrap();
    let file = project_dir.join("sources/new.mkv");
    std::fs::write(&file, b"x").unwrap();
    let mut project = Project::default();
    naivepost::add_sources::add_rows_grouped(
        &mut project,
        &dir,
        &project_dir,
        std::slice::from_ref(&file),
        true,
        &sources::group_name("  day 2 "),
    );
    assert_eq!(project.sources[0].group, "day 2");
    // Written only when set, and read back.
    let json = serde_json::to_string(&project).unwrap();
    assert!(json.contains("\"group\":\"day 2\""));
    let plain = serde_json::to_string(&Project {
        sources: vec![row("a.mkv", true, 1)],
        ..Default::default()
    })
    .unwrap();
    assert!(!plain.contains("group"), "no group, no field: {plain}");
    let back: Project = serde_json::from_str(&json).unwrap();
    assert_eq!(back.sources[0].group, "day 2");
}

#[test]
fn sec_03_shell_4_groups_a_file_leaves_and_joins_and_the_fold_is_the_projects() {
    let mut project = session();
    assert_eq!(sources::groups(&project), ["cam A", "cam B"]);

    // The dropdown on a flat row offers the groups that stand, and nothing else.
    assert!(!sources::join_group(&mut project, 1, "nowhere"));
    assert!(sources::join_group(&mut project, 1, "cam B"));
    assert_eq!(project.sources[1].group, "cam B");

    // The fold is kept in the project file, and only while it is set.
    sources::set_folded(&mut project, "cam B", true);
    assert!(sources::is_folded(&project, "cam B"));
    let json = serde_json::to_string(&project).unwrap();
    assert!(json.contains("\"folded_groups\":[\"cam B\"]"), "{json}");
    assert!(!serde_json::to_string(&session())
        .unwrap()
        .contains("folded_groups"));

    // − on a row: flat again; the last file to leave takes the group's fold with it.
    assert_eq!(
        sources::leave_group(&mut project, 1).as_deref(),
        Some("cam B")
    );
    assert!(sources::is_folded(&project, "cam B"));
    assert_eq!(
        sources::leave_group(&mut project, 4).as_deref(),
        Some("cam B")
    );
    assert_eq!(sources::leave_group(&mut project, 4), None, "already flat");
    assert!(project.folded_groups.is_empty());
    assert_eq!(sources::groups(&project), ["cam A"]);
}

#[test]
fn sec_03_shell_4_groups_a_folder_gives_its_own_recordings_by_name() {
    let dir = common::temp_dir_created("sources-folder");
    std::fs::create_dir_all(dir.join("inner")).unwrap();
    for name in ["b.mkv", "a.wav", "notes.txt", "inner/c.mkv"] {
        std::fs::write(dir.join(name), b"x").unwrap();
    }
    assert_eq!(
        naivepost::add_sources::media_in(&dir),
        vec![dir.join("a.wav"), dir.join("b.mkv")]
    );
    assert!(naivepost::add_sources::media_in(&dir.join("gone")).is_empty());
    assert_eq!(
        naivepost::add_sources::empty_folder_status(std::path::Path::new("/x/y")),
        "no audio or video in /x/y"
    );
}

fn widget<T: IsA<gtk::Widget>>(window: &adw::ApplicationWindow, name: &str) -> Option<T> {
    ui::find_source_widget(window, name)?.downcast().ok()
}

fn check_the_list(app: &adw::Application) {
    let window = ui::build_window(app, &session(), "Prepare");
    window.present();
    let session = naivepost::ui::window::session_handle();

    let group: gtk::Entry = widget(&window, "add-sources-group").expect("the group box");
    assert_eq!(
        group.placeholder_text().as_deref(),
        Some(sources::GROUP_PLACEHOLDER)
    );

    // Header, its three files stepped in, the loose row flat, then the second group.
    let list: gtk::ListBox = widget(&window, "sources-list").unwrap();
    let names: Vec<String> = (0..8)
        .filter_map(|at| list.row_at_index(at))
        .map(|each| each.widget_name().to_string())
        .collect();
    assert_eq!(
        names,
        [
            "source-group-cam A",
            "source-row-0",
            "source-row-2",
            "source-row-3",
            "source-row-1",
            "source-group-cam B",
            "source-row-4"
        ]
    );
    let name: gtk::Label = widget(&window, "group-name-cam A").unwrap();
    assert_eq!(name.text(), "cam A \u{2014} 3 files");
    let member: gtk::ListBoxRow = widget(&window, "source-row-2").unwrap();
    let loose: gtk::ListBoxRow = widget(&window, "source-row-1").unwrap();
    assert!(member.margin_start() > loose.margin_start());

    // A header press reaches every file of the group, and the rows show it.
    let voice: gtk::Button = widget(&window, "group-narrator-cam A").unwrap();
    voice.emit_clicked();
    for index in [0, 2, 3] {
        assert_eq!(session.borrow().sources[index].narrator, 2);
        let face: gtk::Label = widget(&window, &format!("narrator-face-{index}")).unwrap();
        assert_eq!(face.text(), "2");
    }
    assert_eq!(session.borrow().sources[1].narrator, 1);
    assert_eq!(ui::state(&window).status, "group cam A: narrator 2");

    let footage: gtk::ToggleButton = widget(&window, "group-footage-cam A").unwrap();
    assert!(footage.is_active(), "every video of the group is footage");
    footage.emit_clicked();
    assert!(!session.borrow().sources[0].footage && !session.borrow().sources[2].footage);
    let on_row: gtk::ToggleButton = widget(&window, "footage-2").unwrap();
    assert!(!on_row.is_active());

    // Folded: the header stays, its files are hidden, the others are untouched.
    let fold: gtk::Button = widget(&window, "group-fold-cam A").unwrap();
    fold.emit_clicked();
    let member: gtk::ListBoxRow = widget(&window, "source-row-2").unwrap();
    assert!(!member.is_visible());
    let other: gtk::ListBoxRow = widget(&window, "source-row-4").unwrap();
    assert!(other.is_visible());
    let fold: gtk::Button = widget(&window, "group-fold-cam A").unwrap();
    fold.emit_clicked();
    let member: gtk::ListBoxRow = widget(&window, "source-row-2").unwrap();
    assert!(member.is_visible());

    // The fold is the session's, so the project file carries it.
    let fold: gtk::Button = widget(&window, "group-fold-cam B").unwrap();
    fold.emit_clicked();
    assert_eq!(session.borrow().folded_groups, ["cam B"]);
    let fold: gtk::Button = widget(&window, "group-fold-cam B").unwrap();
    fold.emit_clicked();
    assert!(session.borrow().folded_groups.is_empty());

    // One button on the row; files and folder are its two picks.
    let menu: gtk::MenuButton = widget(&window, "add-sources-menu").unwrap();
    assert_eq!(menu.label().as_deref(), Some("Add sources\u{2026}"));
    let picks = menu.popover().and_then(|p| p.child()).unwrap();
    let mut pick = picks.first_child();
    let mut offered = Vec::new();
    while let Some(each) = pick {
        offered.push(each.widget_name().to_string());
        pick = each.next_sibling();
    }
    assert_eq!(offered, ["add-sources-button", "add-folder-button"]);
    let folder: gtk::Button = widget(&window, "add-folder-button").unwrap();
    assert_eq!(folder.label().as_deref(), Some("Folder\u{2026}"));

    // − on a grouped row takes it out; the flat row's dropdown puts it into a group that stands.
    assert!(widget::<gtk::Button>(&window, "ungroup-1").is_none());
    assert!(widget::<gtk::MenuButton>(&window, "to-group-0").is_none());
    let out: gtk::Button = widget(&window, "ungroup-3").unwrap();
    out.emit_clicked();
    assert_eq!(session.borrow().sources[3].group, "");
    assert_eq!(ui::state(&window).status, "a.wav: out of group cam A");
    let name: gtk::Label = widget(&window, "group-name-cam A").unwrap();
    assert_eq!(name.text(), "cam A \u{2014} 2 files");
    let chooser: gtk::MenuButton = widget(&window, "to-group-3").unwrap();
    let picks = chooser.popover().and_then(|p| p.child()).unwrap();
    let mut pick = picks.first_child();
    let mut offered = Vec::new();
    while let Some(each) = pick {
        offered.push(each.widget_name().to_string());
        if each.widget_name() == "to-group-3-cam A" {
            each.downcast_ref::<gtk::Button>().unwrap().emit_clicked();
        }
        pick = each.next_sibling();
    }
    assert_eq!(offered, ["to-group-3-cam A", "to-group-3-cam B"]);
    assert_eq!(session.borrow().sources[3].group, "cam A");
    assert_eq!(ui::state(&window).status, "a.wav: in group cam A");

    // 🗑 on the header: the group leaves, the rest moves up.
    let remove: gtk::Button = widget(&window, "group-remove-cam A").unwrap();
    remove.emit_clicked();
    assert_eq!(session.borrow().sources.len(), 2);
    assert!(widget::<gtk::ListBoxRow>(&window, "source-group-cam A").is_none());
    assert_eq!(
        ui::state(&window).status,
        "removed group cam A (3 file(s)) -- 2 source(s) left"
    );
    window.close();
}

#[test]
fn sec_03_shell_4_groups_the_list_draws_headers_and_a_press_reaches_the_group() {
    common::pin_private_cwd();
    common::one_app_round(check_the_list);
}
