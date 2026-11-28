//! 03 §4 "Starts at": a group gives its files with no time in their names a place on the session clock (01 §8). Its
//! videos follow one another in the list's order; outside a group nothing changes.

use crate::common;
use common::source_row as row;
use naivepost::group_time;
use naivepost::project::{Project, Source};

fn grouped(path: &str, footage: bool, group: &str) -> Source {
    Source {
        groups: vec![group.to_string()],
        ..row(path, footage, 1)
    }
}

/// Three takes of one camera with no time in their names, and a stamped file outside the group.
fn takes() -> Project {
    Project {
        sources: vec![
            grouped("project:sources/take1.mkv", true, "A"),
            grouped("project:sources/take2.mkv", true, "A"),
            row("project:sources/2026-11-27 14-00-00.mkv", true, 1),
            grouped("project:sources/take3.mkv", true, "A"),
        ],
        ..Default::default()
    }
}

/// The lengths a probe gave: 80.2 s, 30 s, an hour, 10 s.
fn lengths(index: usize) -> Option<Option<f64>> {
    Some(Some([80.2, 30.0, 3600.0, 10.0][index]))
}

#[test]
fn sec_03_shell_4_starts_at_a_groups_untimed_videos_follow_one_another() {
    let mut project = takes();
    // Before any length is known every take starts with the group, which with no time starts where the session does.
    assert_eq!(group_time::placement(&project), [0.0, 0.0, 0.0, 0.0]);
    assert!(group_time::place(&mut project, lengths), "the takes moved");
    // Whole seconds, as a name's time is: the next take starts up to a second after the last one's end.
    assert_eq!(
        project.group_after,
        [
            ("project:sources/take1.mkv".to_string(), 0),
            ("project:sources/take2.mkv".to_string(), 81),
            ("project:sources/take3.mkv".to_string(), 112)
        ]
        .into_iter()
        .collect()
    );
    assert_eq!(group_time::placement(&project), [0.0, 81.0, 0.0, 112.0]);
    // A place once given is kept: ▶ lining a take up by its sound writes the file again, longer, and the takes
    // behind it stay where the cut already has them. A length not known yet changes nothing either.
    assert!(!group_time::place(&mut project, |_| Some(Some(500.0))));
    assert!(!group_time::place(&mut project, |_| None));
    assert_eq!(group_time::placement(&project), [0.0, 81.0, 0.0, 112.0]);

    // A take added to the group goes after the last one, once that one's length is known.
    project
        .sources
        .push(grouped("project:sources/take4.mkv", true, "A"));
    assert!(
        !group_time::place(&mut project, |_| None),
        "take3's length is not known yet: nothing is placed on a guess"
    );
    assert!(group_time::place(&mut project, lengths));
    assert_eq!(project.group_after["project:sources/take4.mkv"], 123);
    project.sources.pop();
    // A take that leaves frees its place and moves no other; back in, it goes after the take before it again.
    project.sources[1].groups.clear();
    assert!(group_time::place(&mut project, lengths));
    assert_eq!(group_time::placement(&project), [0.0, 0.0, 0.0, 112.0]);
    project.sources[1].groups = vec!["A".to_string()];
    assert!(group_time::place(&mut project, lengths));
    assert_eq!(group_time::placement(&project), [0.0, 81.0, 0.0, 112.0]);

    // The group's time moves all three; the stamped file stays where its name puts it.
    assert_eq!(
        group_time::set(&mut project, "A", " 2026-11-27 14:10:00 "),
        Ok(format!(
            "group A starts at 2026-11-27 14:10:00 {}",
            group_time::PREPARE_AGAIN
        ))
    );
    assert_eq!(group_time::placement(&project), [600.0, 681.0, 0.0, 712.0]);
    assert_eq!(
        group_time::clock_names(&project),
        [
            "2026-11-27 14:10:00",
            "2026-11-27 14:11:21",
            "2026-11-27 14-00-00.mkv",
            "2026-11-27 14:11:52"
        ]
    );
    // A time before every name's is the session's new start.
    group_time::set(&mut project, "A", "2026-11-27 13:59:00").unwrap();
    assert_eq!(group_time::placement(&project), [0.0, 81.0, 60.0, 112.0]);

    assert_eq!(
        group_time::set(&mut project, "A", "tomorrow"),
        Err(group_time::NOT_A_TIME.to_string())
    );
    assert_eq!(project.group_starts["A"], "2026-11-27 13:59:00");
    assert_eq!(
        group_time::set(&mut project, "A", ""),
        Ok("group A starts where the session does".to_string())
    );
    assert!(project.group_starts.is_empty());
    assert_eq!(group_time::placement(&project), [0.0, 81.0, 0.0, 112.0]);
}

/// With no time anywhere the session starts at 0:00: a group is one line of takes, two groups run side by side, and
/// files in no group all start together, as two cameras and a recorder with no times in their names always did.
#[test]
fn sec_03_shell_4_starts_at_nothing_stamped_groups_run_side_by_side_and_the_rest_is_as_it_was() {
    let mut project = Project {
        sources: vec![
            grouped("project:sources/a1.mkv", true, "A"),
            grouped("project:sources/a2.mkv", true, "A"),
            grouped("project:sources/b1.mkv", true, "B"),
            row("project:sources/cam1.mkv", true, 1),
            row("project:sources/cam2.mkv", true, 1),
            row("project:sources/final.flac", false, 1),
        ],
        ..Default::default()
    };
    group_time::place(&mut project, |_| Some(Some(45.0)));
    assert_eq!(
        group_time::placement(&project),
        [0.0, 46.0, 0.0, 0.0, 0.0, 0.0]
    );
    // The files in no group keep their own names on the clock.
    assert_eq!(
        group_time::clock_names(&project)[3..],
        ["cam1.mkv", "cam2.mkv", "final.flac"]
    );
    assert!(!group_time::timed_by_group(&project, 0), "A has no time");
    // A time is a moment, not a distance: the only one in the session is where the session starts, so B alone
    // set moves nothing against the rest.
    group_time::set(&mut project, "B", "2026-11-27 14:10:00").unwrap();
    assert_eq!(
        group_time::placement(&project),
        [0.0, 46.0, 0.0, 0.0, 0.0, 0.0]
    );
    assert!(group_time::timed_by_group(&project, 2));
    // A set ten minutes earlier: B's camera starts ten minutes in, and the files in no group with the session.
    group_time::set(&mut project, "A", "2026-11-27 14:00:00").unwrap();
    assert_eq!(
        group_time::placement(&project),
        [0.0, 46.0, 600.0, 0.0, 0.0, 0.0]
    );
}

#[test]
fn sec_03_shell_4_starts_at_is_filled_in_from_the_names_of_the_groups_files() {
    let mut project = Project {
        sources: vec![
            grouped("project:sources/cam 2026-11-27 15-00-00.mkv", true, "A"),
            grouped("project:sources/pickup.mkv", true, "A"),
            grouped("project:sources/cam 2026-11-27 14-30-00.mkv", true, "A"),
            grouped("project:sources/2026-11-27 14-00-00.mkv", true, "B"),
        ],
        ..Default::default()
    };
    let half_past = group_time::deduced(&project, "A").expect("two files name a time");
    assert_eq!(group_time::face(half_past), "2026-11-27 14:30:00");
    assert_eq!(group_time::start(&project, "A"), Some(half_past));
    assert!(group_time::places(&project, "A"), "pickup.mkv has no time");
    assert!(
        !group_time::places(&project, "B"),
        "every file of B names its time: nothing to place"
    );
    assert!(group_time::timed_by_group(&project, 1));
    // The file with no time starts where the group does; the named ones keep their names' places.
    assert_eq!(
        group_time::placement(&project),
        [3600.0, 1800.0, 1800.0, 0.0]
    );
    // The box opens on that time: taken as it stands it is not pinned, so it still follows the names.
    assert_eq!(
        group_time::set(&mut project, "A", "2026-11-27 14:30:00"),
        Ok(format!(
            "group A starts at 2026-11-27 14:30:00 {}",
            group_time::PREPARE_AGAIN
        ))
    );
    assert!(project.group_starts.is_empty());
    // Set by hand it wins for the file with no time, and nothing typed goes back to the names.
    group_time::set(&mut project, "A", "2026-11-27 16:00:00").unwrap();
    assert_eq!(
        group_time::placement(&project),
        [3600.0, 7200.0, 1800.0, 0.0]
    );
    assert_eq!(
        group_time::set(&mut project, "A", ""),
        Ok("group A starts at 2026-11-27 14:30:00, as its files are named".to_string())
    );
}

/// A recording for every take starts with its take; one recording for several takes starts with the group; the
/// voice split off a take starts where the rest of the take does; B-roll has no place in the session.
#[test]
fn sec_03_shell_4_starts_at_a_groups_sound_goes_with_its_takes() {
    let mut project = Project {
        sources: vec![
            grouped("project:sources/C0001.mp4", true, "A"),
            grouped("project:sources/ZOOM0001.wav", false, "A"),
            grouped("project:sources/C0002.mp4", true, "A"),
            grouped("project:sources/ZOOM0002.wav", false, "A"),
            Source {
                clip: true,
                ..grouped("project:sources/drone.mp4", true, "A")
            },
        ],
        ..Default::default()
    };
    group_time::place(&mut project, |_| Some(Some(120.0)));
    assert_eq!(
        group_time::placement(&project),
        [0.0, 0.0, 121.0, 121.0, 0.0],
        "the second recording starts with the second take"
    );
    assert_eq!(
        group_time::clock_names(&project)[4],
        "",
        "a clip names no time"
    );
    // A recorder left running past its take: the next take starts after both, so the first take's recording
    // runs over no picture but its own.
    project.group_after.clear();
    group_time::place(&mut project, |index| {
        Some(Some(if index == 1 { 130.5 } else { 120.0 }))
    });
    assert_eq!(group_time::placement(&project)[2..4], [131.0, 131.0]);
    project.group_after.clear();
    group_time::place(&mut project, |_| Some(Some(120.0)));

    // One recorder file for both takes: it starts with the group, and ▶ lines it up by its sound.
    project.sources.remove(3);
    group_time::place(&mut project, |_| Some(Some(120.0)));
    assert_eq!(group_time::placement(&project), [0.0, 0.0, 121.0, 0.0]);

    // The second take split: its voice starts where the rest of it does, and is no recording to pair.
    project.sources[2].path = "project:sources/C0002.split-novoice.mp4".into();
    project.sources.insert(
        3,
        grouped("project:sources/C0002.split-voice.wav", false, "A"),
    );
    group_time::place(&mut project, |_| Some(Some(120.0)));
    assert_eq!(
        group_time::placement(&project),
        [0.0, 0.0, 121.0, 121.0, 0.0]
    );
}

#[test]
fn sec_03_shell_4_starts_at_follows_a_rename_and_goes_with_the_group() {
    let mut project = takes();
    group_time::place(&mut project, lengths);
    group_time::set(&mut project, "A", "2026-11-27 14:10:00").unwrap();
    naivepost::sources::rename_group(&mut project, "A", "Host").unwrap();
    assert_eq!(project.group_starts["Host"], "2026-11-27 14:10:00");
    assert_eq!(group_time::placement(&project), [600.0, 681.0, 0.0, 712.0]);

    // In the project file only what is set, and read back the same.
    let json = serde_json::to_string(&project).unwrap();
    assert!(
        json.contains(r#""group_starts":{"Host":"2026-11-27 14:10:00"}"#),
        "{json}"
    );
    assert!(json.contains(r#""group_after":{"#), "{json}");
    let back: Project = serde_json::from_str(&json).unwrap();
    assert_eq!(group_time::placement(&back), [600.0, 681.0, 0.0, 712.0]);
    assert!(!serde_json::to_string(&Project::default())
        .unwrap()
        .contains("group_"));

    // The group's last file leaves: its time and its places are forgotten.
    for source in &mut project.sources {
        source.groups.clear();
    }
    assert!(group_time::place(&mut project, lengths));
    assert!(project.group_starts.is_empty() && project.group_after.is_empty());
    assert_eq!(group_time::placement(&project), [0.0, 0.0, 0.0, 0.0]);
}

/// Every reader of the clock places a group's files alike: the fixer's list, the describe pass, and a reader that
/// holds only the stored paths and the folder.
#[test]
fn sec_03_shell_4_starts_at_every_reader_places_the_takes_alike() {
    common::pin_private_cwd();
    let mut project = takes();
    group_time::place(&mut project, lengths);
    group_time::set(&mut project, "A", "2026-11-27 14:10:00").unwrap();
    let placed = naivepost::fix_session::placed_sources(&project);
    assert_eq!(
        placed.iter().map(|each| each.start).collect::<Vec<_>>(),
        [600.0, 681.0, 0.0, 712.0]
    );
    let order: Vec<&str> = naivepost::fix_session::in_clock_order(&project)
        .iter()
        .map(|source| source.path.rsplit('/').next().unwrap())
        .collect();
    assert_eq!(
        order,
        [
            "2026-11-27 14-00-00.mkv",
            "take1.mkv",
            "take2.mkv",
            "take3.mkv"
        ]
    );
    assert_eq!(
        naivepost::describe_scale::clock_start(Some(&project), 3),
        712.0
    );
    assert_eq!(
        naivepost::describe_scale::lane_clock(Some(&project), "take2"),
        681.0
    );

    let dir = common::temp_dir_created("group-time-readers").join("takes.naivepost");
    std::fs::create_dir_all(&dir).unwrap();
    naivepost::project::save(&project, &dir).unwrap();
    let tree = naivepost::layout::Tree::new(&dir).unwrap();
    let talk = project.talk_paths();
    assert_eq!(
        group_time::placement_of(&tree, &talk),
        [600.0, 681.0, 0.0, 712.0]
    );
    // A path the project does not list: the names alone, as before.
    assert_eq!(
        group_time::placement_of(
            &tree,
            &[
                "project:sources/2026-11-27 14-00-10.mkv".to_string(),
                "project:sources/other.mkv".to_string()
            ]
        ),
        [0.0, 0.0]
    );
    assert_eq!(naivepost::frames_run::session_zero(&tree), {
        naivepost::clock::name_stamp("2026-11-27 14-00-00").unwrap()
    });
}

static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Through the widgets and real files: a group's takes with no time in their names are laid out from their probed
/// lengths, the header's ⋯ takes the group's time, and the Cut page gives a line to what runs at the same time —
/// one for a group's takes, a second only for the other group that starts with it.
#[test]
fn sec_03_shell_4_starts_at_is_set_in_the_headers_menu_and_a_group_is_one_line_on_cut() {
    use adw::prelude::*;
    use gtk4 as gtk;
    use naivepost::ui;

    common::pin_private_cwd();
    let root = common::temp_dir_tagged("group-time-widgets");
    let session = root.join("takes.naivepost");
    std::fs::create_dir_all(session.join("sources")).expect("sources folder");
    for name in ["a1.mkv", "a2.mkv", "b1.mkv"] {
        let made = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg("testsrc=size=64x48:rate=5:duration=2")
            .arg(session.join("sources").join(name))
            .status()
            .expect("ffmpeg runs");
        assert!(made.success(), "{name} was written");
    }
    common::one_app_round(move |app| {
        let model = Project {
            sources: vec![
                grouped("project:sources/a1.mkv", true, "A"),
                grouped("project:sources/a2.mkv", true, "A"),
                grouped("project:sources/b1.mkv", true, "B"),
                row("project:sources/loose.mkv", true, 1),
                grouped("project:sources/2026-11-27 13-00-00.mkv", true, "C"),
            ],
            ..Default::default()
        };
        naivepost::project::save(&model, &session).expect("the project file");
        naivepost::startup::set_open_dir(&session);
        let window = ui::window::build_window_at(app, &model, "Prepare", &session);
        window.present();
        common::wait_for_stable_layout(&window);
        common::settle_workers();
        common::settle();
        let held = ui::session_handle();
        let named = |name: &str| common::find_named(&window, name);

        // The lengths landed: the second take of A starts when the first, two seconds long, has ended.
        let after = held.borrow().group_after["project:sources/a2.mkv"];
        assert!(
            (2..=3).contains(&after),
            "within a second of a1's end: {after}"
        );
        assert_eq!(held.borrow().group_after["project:sources/a1.mkv"], 0);

        // A's box is empty and says where the group starts with nothing set; C's is filled in from its file's name
        // and takes nothing, every file of C naming its time.
        let starts = |group: &str| -> gtk::Entry {
            named(&format!("group-starts-{group}"))
                .unwrap_or_else(|| panic!("{group}'s ⋯ has Starts at"))
                .downcast()
                .unwrap()
        };
        assert_eq!(starts("A").text(), "");
        assert_eq!(
            starts("A").placeholder_text().as_deref(),
            Some(group_time::UNSET)
        );
        assert!(starts("A").is_sensitive());
        assert_eq!(starts("C").text(), "2026-11-27 13:00:00");
        assert!(!starts("C").is_sensitive());
        for untimed in [0, 1, 2, 3] {
            assert!(
                named(&format!("warning-{untimed}")).is_some(),
                "row {untimed} has no time yet"
            );
        }

        // Not a time: said, and nothing kept.
        starts("A").set_text("soon");
        starts("A").emit_activate();
        assert_eq!(ui::state(&window).status, group_time::NOT_A_TIME);
        assert!(held.borrow().group_starts.is_empty());

        // A time for A and the same for B: their files have one now, the file in no group still has none.
        for group in ["A", "B"] {
            starts(group).set_text("2026-11-27 14:00:00");
            starts(group).emit_activate();
            assert_eq!(
                ui::state(&window).status,
                format!(
                    "group {group} starts at 2026-11-27 14:00:00 {}",
                    group_time::PREPARE_AGAIN
                )
            );
        }
        assert_eq!(held.borrow().group_starts["A"], "2026-11-27 14:00:00");
        assert_eq!(starts("A").text(), "2026-11-27 14:00:00");
        for timed in [0, 1, 2] {
            assert!(
                named(&format!("warning-{timed}")).is_none(),
                "row {timed}'s group says when it starts"
            );
        }
        assert!(named("warning-3").is_some());

        // On the Cut page: A's two takes one after another on one line; B, which starts with A, on a second.
        let cut = naivepost::cut::Cut::default();
        let recordings = ui::cut_session::session_recordings(
            &held.borrow(),
            &cut,
            &std::env::current_dir().unwrap(),
            &session,
        );
        let line_of = |base: &str| {
            let at = recordings
                .iter()
                .position(|each| each.base == base)
                .unwrap_or_else(|| panic!("{base} is on the Cut page: {recordings:?}"));
            (
                recordings[at].start,
                naivepost::timeline::rows_for(&recordings, &cut)[at],
            )
        };
        assert_eq!(line_of("a1"), (3600.0, 0), "an hour after C's file");
        assert_eq!(line_of("a2"), (3600.0 + f64::from(after), 0));
        assert_eq!(line_of("b1"), (3600.0, 1), "it runs while a1 does");
        window.close();
        RAN.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    assert!(
        RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the round never ran"
    );
}

/// A recording that moves on the clock takes its pictures along: frames are named by their instant, the first by
/// the recording's start, so the stored frames and their scaled copies are named again at ▶.
#[test]
fn sec_03_shell_4_starts_at_a_moved_recordings_frames_follow_it() {
    let dir = common::temp_dir_created("group-time-frames").join("takes.naivepost");
    std::fs::create_dir_all(&dir).unwrap();
    let tree = naivepost::layout::Tree::new(&dir).unwrap();
    let was = naivepost::clock::name_stamp("2026-11-27 14-00-00").unwrap();
    let names_in = |folder: &std::path::Path| -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    for folder in [tree.frames_dir("take2"), tree.llm_frames_dir("take2")] {
        std::fs::create_dir_all(&folder).unwrap();
        // A picture every two seconds, each holding its own second so a rename onto a neighbour would show.
        for second in [0.0, 2.0, 4.0] {
            let name = format!("{}.jpg", naivepost::clock::frame_name(was + second));
            std::fs::write(folder.join(name), format!("{second}")).unwrap();
        }
    }
    assert_eq!(
        naivepost::frames_run::follow_start(&tree, "take2", was),
        Ok(0),
        "where it was: nothing to rename"
    );
    // Two seconds later, onto its own neighbours' names: every file keeps its picture.
    assert_eq!(
        naivepost::frames_run::follow_start(&tree, "take2", was + 2.0),
        Ok(6)
    );
    for folder in [tree.frames_dir("take2"), tree.llm_frames_dir("take2")] {
        assert_eq!(
            names_in(&folder),
            [
                "2026-11-27_14-00-02.000.jpg",
                "2026-11-27_14-00-04.000.jpg",
                "2026-11-27_14-00-06.000.jpg"
            ]
        );
        assert_eq!(
            std::fs::read_to_string(folder.join("2026-11-27_14-00-02.000.jpg")).unwrap(),
            "0"
        );
        assert_eq!(
            std::fs::read_to_string(folder.join("2026-11-27_14-00-06.000.jpg")).unwrap(),
            "4"
        );
    }
    // And back earlier, by ten minutes less the two seconds.
    assert_eq!(
        naivepost::frames_run::follow_start(&tree, "take2", was - 600.0),
        Ok(6)
    );
    assert_eq!(
        names_in(&tree.frames_dir("take2"))[0],
        "2026-11-27_13-50-00.000.jpg"
    );
    assert_eq!(
        naivepost::frames_run::follow_start(&tree, "none", was),
        Ok(0),
        "no frames, nothing to do"
    );
}
