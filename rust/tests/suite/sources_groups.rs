//! §03-shell §4 groups: a name typed beside "Add source files…" tags the files added at that press; the list
//! draws a group under one header whose controls set every file of it.

use crate::common;
use adw::prelude::*;
use common::source_row as row;
use gtk4 as gtk;
use naivepost::project::{Project, Source};
use naivepost::sources::{self, Line};
use naivepost::ui;

fn grouped(path: &str, footage: bool, group: &str) -> Source {
    Source {
        groups: vec![group.to_string()],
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
        source.groups.clear();
    }
    assert_eq!(
        sources::lines(&flat),
        (0..5).map(Line::Row).collect::<Vec<_>>()
    );
}

#[test]
fn sec_03_shell_4_groups_a_header_press_sets_every_file_that_has_the_control() {
    let mut project = session();
    // What a file is used as is a video's: the sound recording of the group is left alone, the loose row too.
    assert_eq!(
        sources::group_kind(&project, "cam A"),
        Some(sources::Kind::Recording)
    );
    assert_eq!(
        sources::group_cycle_kind(&mut project, "cam A"),
        Some((sources::Kind::Broll, 2))
    );
    assert_eq!(
        sources::group_cycle_kind(&mut project, "cam A"),
        Some((sources::Kind::SoundOnly, 2))
    );
    assert!(!project.sources[0].footage && !project.sources[2].footage);
    // Videos that differ are "mixed", and a click gives them all the use after the first one's.
    project.sources[2].footage = true;
    assert_eq!(sources::group_kind(&project, "cam A"), None);
    assert_eq!(
        sources::group_cycle_kind(&mut project, "cam A"),
        Some((sources::Kind::Recording, 2))
    );
    sources::group_cycle_kind(&mut project, "cam A");
    sources::group_cycle_kind(&mut project, "cam A");
    assert!(!project.sources[0].footage && !project.sources[2].footage);
    assert!(!project.sources[3].footage && project.sources[1].footage);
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
    assert_eq!(project.sources[0].groups, ["day 2"]);
    let json = serde_json::to_string(&project).unwrap();
    assert!(
        json.contains("\"group\":\"day 2\""),
        "one group is written as it always was: {json}"
    );
    let plain = serde_json::to_string(&Project {
        sources: vec![row("a.mkv", true, 1)],
        ..Default::default()
    })
    .unwrap();
    assert!(!plain.contains("group"), "no group, no field: {plain}");
    let back: Project = serde_json::from_str(&json).unwrap();
    assert_eq!(back.sources[0].groups, ["day 2"]);

    // Added again into another group: a sound recording is in that one too, a video moves (a camera is in one group).
    let mic = project_dir.join("sources/mic.flac");
    std::fs::write(&mic, b"x").unwrap();
    let add = |project: &mut Project, file: &std::path::Path, group: &str| {
        naivepost::add_sources::add_rows_grouped(
            project,
            &dir,
            &project_dir,
            &[file.to_path_buf()],
            true,
            group,
        )
    };
    add(&mut project, &mic, "day 2");
    let again = add(&mut project, &mic, "day 3");
    assert_eq!(project.sources[1].groups, ["day 2", "day 3"]);
    assert_eq!(project.sources.len(), 2, "no second row for the same file");
    assert_eq!(again.status, "added 1 source(s)");
    let twice = add(&mut project, &mic, "day 3");
    assert_eq!(
        twice.status,
        "already in the session \u{2014} nothing added"
    );
    add(&mut project, &file, "day 3");
    assert_eq!(
        project.sources[0].groups,
        ["day 3"],
        "a camera is in one group"
    );
    let json = serde_json::to_string(&project).unwrap();
    assert!(
        json.contains("\"group\":[\"day 2\",\"day 3\"]"),
        "several are a list: {json}"
    );
    let back: Project = serde_json::from_str(&json).unwrap();
    assert_eq!(back.sources[1].groups, ["day 2", "day 3"]);
}

/// 04 F1.15 S1: a video hears its group's sound recordings, else those in no group, else its own sound.
#[test]
fn f1_15_s1_a_video_hears_its_groups_recordings_else_those_in_no_group() {
    let mut project = Project {
        sources: vec![
            grouped("project:sources/a.mkv", true, "A"),
            grouped("project:sources/mic-a.wav", false, "A"),
            grouped("project:sources/b.mkv", true, "B"),
            row("project:sources/room.flac", false, 1),
            row("project:sources/loose.mkv", true, 1),
            Source {
                clip: true,
                ..grouped("project:sources/broll.mkv", true, "B")
            },
            grouped("project:sources/c.mkv", true, "C"),
            grouped("project:sources/a.split-novoice.mkv", true, "A"),
            grouped("project:sources/b.split-voice.wav", false, "B"),
        ],
        ..Default::default()
    };
    assert_eq!(
        sources::heard_by(&project, 0),
        [1],
        "its group's microphone"
    );
    assert_eq!(
        sources::heard_by(&project, 2),
        [3],
        "B holds no recording of its own: the one in no group"
    );
    assert_eq!(
        sources::heard_by(&project, 4),
        [3],
        "a flat video hears the one in no group"
    );
    assert!(
        sources::heard_by(&project, 5).is_empty(),
        "B-roll hears nothing"
    );
    assert!(
        sources::heard_by(&project, 1).is_empty(),
        "a recording is no video"
    );
    assert!(
        sources::heard_by(&project, 7).is_empty(),
        "the rest of a split keeps its own sound"
    );
    assert_eq!(
        sources::group_sound(&project, "A").as_deref(),
        Some("mic-a.wav")
    );
    assert_eq!(
        sources::group_sound(&project, "B").as_deref(),
        Some("room.flac"),
        "the voice split off a recording of B is no microphone of B's"
    );
    // The speaker on each file: muted on a video that plays a recording, loud on a recording that is played.
    let mark = |index: usize| sources::sound_mark(&project, index);
    assert_eq!(
        mark(0),
        Some((
            sources::MUTED_ICON,
            "Own sound muted \u{2014} plays mic-a.wav".to_string()
        ))
    );
    assert_eq!(
        mark(1),
        Some((sources::HEARD_ICON, sources::HEARD_TIP.to_string()))
    );
    assert_eq!(mark(3).map(|(icon, _)| icon), Some(sources::HEARD_ICON));
    assert_eq!(mark(4).map(|(icon, _)| icon), Some(sources::MUTED_ICON));
    for quiet in [5, 7, 8] {
        assert_eq!(
            mark(quiet),
            None,
            "B-roll and the halves of a split take no part"
        );
    }

    // The microphone put into C as well (the bar's Group): C hears it, A still does.
    assert!(sources::put_into_group(&mut project, 1, "C"));
    assert_eq!(sources::heard_by(&project, 6), [1]);
    assert_eq!(sources::heard_by(&project, 0), [1]);
    // With nothing in no group, B plays its own sound, which is said nowhere: it is what a video does.
    sources::remove(&mut project, 3);
    assert!(sources::heard_by(&project, 2).is_empty());
    assert_eq!(sources::group_sound(&project, "B"), None);
    assert_eq!(sources::sound_mark(&project, 2), None);
    assert_eq!(
        sources::heard_names(&project, &[0, 2]).as_deref(),
        Some("a.mkv + b.mkv")
    );
}

/// §4 Groups: a sound recording in two groups stands under both, is nobody's one voice, and outlives one of them.
#[test]
fn sec_03_shell_4_groups_a_recording_of_two_groups_stands_under_both() {
    let mut project = Project {
        sources: vec![
            grouped("project:sources/a.mkv", true, "A"),
            Source {
                groups: vec!["A".into(), "B".into()],
                ..row("project:sources/room.flac", false, 3)
            },
            grouped("project:sources/b.mkv", true, "B"),
        ],
        ..Default::default()
    };
    assert_eq!(
        sources::lines(&project),
        vec![
            Line::Group {
                name: "A".into(),
                members: vec![0, 1]
            },
            Line::Group {
                name: "B".into(),
                members: vec![1, 2]
            },
        ]
    );
    assert_eq!(
        sources::group_voice(&project, "A"),
        Some(1),
        "the shared recording's 3 is not A's"
    );
    assert_eq!(sources::group_cycle_voice(&mut project, "A"), 2);
    assert_eq!(
        project.sources[1].narrator, 3,
        "a shared recording keeps its voice"
    );
    // The bar's Group: a recording joins and stays in its others; a camera moves, being in one group.
    assert!(sources::leave_group(&mut project, 1, "B"));
    assert!(sources::put_into_group(&mut project, 1, "B"));
    assert_eq!(project.sources[1].groups, ["A", "B"]);
    assert!(
        !sources::put_into_group(&mut project, 1, "B"),
        "already in it"
    );
    // 🗑 on A: its camera goes, the recording stays in B.
    assert_eq!(sources::group_remove(&mut project, "A"), 1);
    let left: Vec<&str> = project.sources.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(left, ["project:sources/room.flac", "project:sources/b.mkv"]);
    assert_eq!(project.sources[0].groups, ["B"]);
    assert!(sources::put_into_group(&mut project, 1, "C"));
    assert_eq!(project.sources[1].groups, ["C"], "a camera moves");
}

#[test]
fn sec_03_shell_4_groups_a_file_leaves_and_joins_and_the_fold_is_the_projects() {
    let mut project = session();
    assert_eq!(sources::groups(&project), ["cam A", "cam B"]);

    // The bar's Group names a group, standing or new, and puts a flat file into it.
    assert!(
        !sources::put_into_group(&mut project, 1, "   "),
        "a group needs a name"
    );
    assert!(sources::put_into_group(&mut project, 1, " cam B "));
    assert_eq!(project.sources[1].groups, ["cam B"]);

    // The fold is kept in the project file, and only while it is set.
    sources::set_folded(&mut project, "cam B", true);
    assert!(sources::is_folded(&project, "cam B"));
    let json = serde_json::to_string(&project).unwrap();
    assert!(json.contains("\"folded_groups\":[\"cam B\"]"), "{json}");
    assert!(!serde_json::to_string(&session())
        .unwrap()
        .contains("folded_groups"));

    // − on a row: flat again; the last file to leave takes the group's fold with it.
    assert!(sources::leave_group(&mut project, 1, "cam B"));
    assert!(sources::is_folded(&project, "cam B"));
    assert!(sources::leave_group(&mut project, 4, "cam B"));
    assert!(
        !sources::leave_group(&mut project, 4, "cam B"),
        "already flat"
    );
    assert!(project.folded_groups.is_empty());
    assert_eq!(sources::groups(&project), ["cam A"]);
}

/// §4 the header's name: a double click renames the group, every file and the fold with it.
#[test]
fn sec_03_shell_4_groups_a_group_is_renamed_with_its_files_and_fold() {
    let mut project = session();
    sources::set_folded(&mut project, "cam A", true);
    assert_eq!(
        sources::rename_group(&mut project, "cam A", "cam B"),
        Err("a group named cam B is already in the list".to_string())
    );
    assert_eq!(
        sources::rename_group(&mut project, "cam A", "  "),
        Err("a group needs a name".to_string())
    );
    assert_eq!(
        sources::rename_group(&mut project, "cam A", " Host "),
        Ok("group cam A is now Host".to_string())
    );
    assert_eq!(sources::groups(&project), ["Host", "cam B"]);
    assert_eq!(sources::group_members(&project, "Host"), [0, 2, 3]);
    assert_eq!(project.folded_groups, ["Host"]);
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

    assert!(
        widget::<gtk::Entry>(&window, "add-sources-group").is_none(),
        "no group box beside Add: files are grouped on the list"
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
    assert_eq!(name.text(), "cam A");
    assert_eq!(
        name.tooltip_text(),
        None,
        "no bubble over the rows below: Rename is in the header's ⋯"
    );
    let count: gtk::Label = widget(&window, "group-files-cam A").unwrap();
    assert_eq!(count.text(), "3 files");
    assert!(count.has_css_class("dim-label"));
    let member: gtk::ListBoxRow = widget(&window, "source-row-2").unwrap();
    let loose: gtk::ListBoxRow = widget(&window, "source-row-1").unwrap();
    assert!(member.margin_start() > loose.margin_start());

    // The header's line has a file's shape: check, fold, name, a dim count, the sound its videos play, ⋯, 🗑; its
    // voice and B-roll are in ⋯.
    let header: gtk::ListBoxRow = widget(&window, "source-group-cam A").unwrap();
    let mut on_line = Vec::new();
    let mut child = header.child().and_then(|line| line.first_child());
    while let Some(each) = child {
        on_line.push(each.widget_name().to_string());
        child = each.next_sibling();
    }
    assert_eq!(
        on_line,
        [
            "pick-group-cam A",
            "group-fold-cam A",
            "group-name-cam A",
            "group-files-cam A",
            "group-sound-cam A",
            "group-hears-cam A",
            "group-more-cam A",
            "group-remove-cam A"
        ]
    );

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

    // The header names the recording its videos play, behind a speaker; the recording's row has the speaker, the
    // videos' rows the muted one.
    let hears: gtk::Label = widget(&window, "group-hears-cam A").unwrap();
    assert_eq!(hears.text(), "a.wav");
    let icon = |name: &str| widget::<gtk::Image>(&window, name).and_then(|image| image.icon_name());
    assert_eq!(
        icon("group-sound-cam A").as_deref(),
        Some(sources::HEARD_ICON)
    );
    assert_eq!(icon("sound-3").as_deref(), Some(sources::HEARD_ICON));
    for video in [0, 2] {
        assert_eq!(
            icon(&format!("sound-{video}")).as_deref(),
            Some(sources::MUTED_ICON)
        );
    }
    assert_eq!(
        widget::<gtk::Image>(&window, "sound-0")
            .unwrap()
            .tooltip_text()
            .as_deref(),
        Some("Own sound muted \u{2014} plays a.wav")
    );
    // A video that plays its own sound says nothing, and neither does its group: it is what a video does.
    for silent in ["group-hears-cam B", "group-sound-cam B"] {
        assert!(
            ui::find_source_widget(&window, silent).is_none(),
            "cam B holds no recording, and none is in no group: {silent}"
        );
    }
    for own in [1, 4] {
        assert!(ui::find_source_widget(&window, &format!("sound-{own}")).is_none());
    }

    // "Use as" in the header's ⋯ rolls every video of the group on, as a file's does one: B-roll, then sound only.
    let roll = |group: &str| {
        widget::<gtk::Button>(&window, &format!("group-kind-{group}"))
            .unwrap()
            .emit_clicked()
    };
    let face = |name: &str| {
        widget::<gtk::Label>(&window, name)
            .unwrap()
            .text()
            .to_string()
    };
    assert_eq!(face("group-kind-cam A-face"), "Recording");
    roll("cam A");
    roll("cam A");
    assert_eq!(face("group-kind-cam A-face"), "Sound only");
    assert!(!session.borrow().sources[0].footage && !session.borrow().sources[2].footage);
    assert_eq!(
        ui::state(&window).status,
        "group cam A: 2 video(s), Sound only \u{2014} only its sound is used"
    );
    assert_eq!(
        face("kind-2-face"),
        "Sound only",
        "the file's own ⋯ says it too"
    );
    // And each video's line carries the mark, under its header as it would flat.
    for video in [0, 2] {
        assert_eq!(
            widget::<gtk::Image>(&window, &format!("kind-mark-{video}"))
                .and_then(|icon| icon.icon_name())
                .as_deref(),
            Some(sources::Kind::SoundOnly.icon())
        );
    }
    assert!(ui::find_source_widget(&window, "kind-mark-3").is_none());

    // A group of B-roll says so on its header, and its file on its own line: nothing is hidden behind the ⋯.
    roll("cam B");
    assert!(session.borrow().sources[4].clip);
    let word: gtk::Label = widget(&window, "group-broll-cam B").unwrap();
    assert_eq!(word.text(), "B-roll");
    for mark in ["group-kind-mark-cam B", "kind-mark-4"] {
        assert_eq!(
            widget::<gtk::Image>(&window, mark)
                .and_then(|icon| icon.icon_name())
                .as_deref(),
            Some(sources::Kind::Broll.icon()),
            "{mark}"
        );
    }
    roll("cam B");
    roll("cam B");
    assert!(!session.borrow().sources[4].clip && session.borrow().sources[4].footage);
    assert!(ui::find_source_widget(&window, "kind-mark-4").is_none());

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

    let fold: gtk::Button = widget(&window, "group-fold-cam B").unwrap();
    fold.emit_clicked();
    assert_eq!(session.borrow().folded_groups, ["cam B"]);
    let fold: gtk::Button = widget(&window, "group-fold-cam B").unwrap();
    fold.emit_clicked();
    assert!(session.borrow().folded_groups.is_empty());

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

    // The selection bar: absent while nothing is selected, and no + or − on any row.
    let list: gtk::ListBox = widget(&window, "sources-list").unwrap();
    let bar: gtk::Box = widget(&window, "selection-bar").unwrap();
    assert!(!bar.is_visible());
    assert!(widget::<gtk::Button>(&window, "ungroup-3").is_none());
    assert!(widget::<gtk::MenuButton>(&window, "to-group-1").is_none());
    // Only this file checked: the others' checks off, by name ("source-row-3" checks "pick-3").
    let pick = |name: &str| {
        let wanted = name.trim_start_matches("source-row-").to_string();
        for index in 0..5 {
            if let Some(check) = widget::<gtk::CheckButton>(&window, &format!("pick-{index}")) {
                check.set_active(index.to_string() == wanted);
            }
        }
    };
    let face = || -> String {
        widget::<gtk::Button>(&window, "selection-clear")
            .unwrap()
            .label()
            .unwrap_or_default()
            .to_string()
    };

    // A header's check checks its files, each under that group.
    widget::<gtk::CheckButton>(&window, "pick-group-cam A")
        .unwrap()
        .set_active(true);
    let cam_a = Some("cam A".to_string());
    assert_eq!(
        ui::source_rows::selected(&list),
        [(0, cam_a.clone()), (2, cam_a.clone()), (3, cam_a.clone())]
    );
    assert!(bar.is_visible());
    assert_eq!(face(), "\u{2715} 3");
    widget::<gtk::Button>(&window, "selection-clear")
        .unwrap()
        .emit_clicked();
    assert!(!bar.is_visible(), "✕ unchecks everything");

    // Ungroup takes the recording out of the group it is shown under.
    pick("source-row-3");
    widget::<gtk::Button>(&window, "selection-ungroup")
        .unwrap()
        .emit_clicked();
    assert!(session.borrow().sources[3].groups.is_empty());
    assert_eq!(ui::state(&window).status, "1 file(s) out of their group");
    assert!(!bar.is_visible(), "the redraw selects nothing");
    // Flat, the recording is in no group, so every video whose group holds none hears it.
    let muted: gtk::Image = widget(&window, "sound-1").unwrap();
    assert_eq!(muted.icon_name().as_deref(), Some(sources::MUTED_ICON));
    let count: gtk::Label = widget(&window, "group-files-cam A").unwrap();
    assert_eq!(count.text(), "2 files");
    pick("source-row-3");
    assert!(
        !widget::<gtk::Button>(&window, "selection-ungroup")
            .unwrap()
            .is_sensitive(),
        "a flat file is in no group to leave"
    );

    // Group ▾ offers the groups that stand: the recording goes into cam A, then into cam B as well.
    widget::<gtk::Button>(&window, "selection-group-cam A")
        .unwrap()
        .emit_clicked();
    assert_eq!(session.borrow().sources[3].groups, ["cam A"]);
    assert_eq!(ui::state(&window).status, "1 file(s) in group cam A");
    pick("source-row-3");
    widget::<gtk::Button>(&window, "selection-group-cam B")
        .unwrap()
        .emit_clicked();
    assert_eq!(session.borrow().sources[3].groups, ["cam A", "cam B"]);
    let hears: gtk::Label = widget(&window, "group-hears-cam B").unwrap();
    assert_eq!(hears.text(), "a.wav");
    let drawn = (0..12)
        .filter_map(|at| list.row_at_index(at))
        .filter(|each| each.widget_name() == "source-row-3")
        .count();
    assert_eq!(drawn, 2, "under each of its groups");

    // A new name makes the group.
    pick("source-row-1");
    let name: gtk::Entry = widget(&window, "selection-new-group").unwrap();
    assert_eq!(
        name.placeholder_text().as_deref(),
        Some(sources::NEW_GROUP_PLACEHOLDER)
    );
    name.set_text(" Extras ");
    name.emit_activate();
    assert_eq!(session.borrow().sources[1].groups, ["Extras"]);
    assert!(widget::<gtk::ListBoxRow>(&window, "source-group-Extras").is_some());
    assert_eq!(ui::state(&window).status, "1 file(s) in group Extras");

    // Remove takes the selection off the list.
    pick("source-row-4");
    widget::<gtk::Button>(&window, "selection-remove")
        .unwrap()
        .emit_clicked();
    assert_eq!(
        ui::state(&window).status,
        "removed 1 source(s) -- 4 source(s) left"
    );

    // The header's ⋯ adds files straight into the group.
    let add: gtk::Button = widget(&window, "group-add-cam A").unwrap();
    assert_eq!(add.label().as_deref(), Some(sources::ADD_TO_GROUP_LABEL));

    // 🗑 on the header: the group leaves, the rest moves up; the recording also in cam B stays there.
    let remove: gtk::Button = widget(&window, "group-remove-cam A").unwrap();
    remove.emit_clicked();
    assert_eq!(session.borrow().sources.len(), 2);
    assert!(widget::<gtk::ListBoxRow>(&window, "source-group-cam A").is_none());
    assert_eq!(
        ui::state(&window).status,
        "removed group cam A (2 file(s)) -- 2 source(s) left"
    );
    window.close();
}

#[test]
fn sec_03_shell_4_groups_the_list_draws_headers_and_a_press_reaches_the_group() {
    common::pin_private_cwd();
    common::one_app_round(check_the_list);
}
