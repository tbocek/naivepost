//! §03-shell.md F0.8 New project (＋ New, emptied into a folder of its own): [`naivepost::new_project`]'s
//! decisions, S1–S6.

use std::fs;
use std::path::{Path, PathBuf};

use crate::common;
use common::temp_dir_created as temp_dir;
use naivepost::new_project::{self as new_project, Gate};
use naivepost::project::{self, Project};
use naivepost::startup;

/// A folder that is a project already, holding something recognisable so an overwrite would show.
fn project_folder(dir: &Path) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let old = Project {
        context: "the old session".to_string(),
        ..Default::default()
    };
    project::save(&old, dir).unwrap();
    dir.to_path_buf()
}

#[test]
fn f0_8_s1_a_run_under_way_is_refused() {
    // The refusal outranks every other branch, including an empty session.
    let root = temp_dir("run");
    let open = startup::session_dir(&root);

    let gate = new_project::press(true, false, &open);
    assert_eq!(
        gate,
        Gate::Refused {
            reason:
                "stop the run first \u{2014} a new project would pull its inputs out from under it"
        }
    );
    assert_eq!(
        new_project::press(true, true, &open),
        Gate::Refused {
            reason: new_project::RUN_REFUSAL
        },
        "a run is refused even when there is nothing to lose"
    );

    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn f0_8_s2_an_empty_session_goes_straight_to_naming() {
    let root = temp_dir("empty");
    for open in [startup::session_dir(&root), root.join("jan.naivepost")] {
        assert_eq!(new_project::press(false, true, &open), Gate::Name);
    }

    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn f0_8_s3_a_session_with_something_in_it_is_confirmed_first() {
    // The question names what goes back to empty and what happens to the open project ("nothing" when named).
    let root = temp_dir("confirm");
    let open = root.join("jan.naivepost");

    let gate = new_project::press(false, false, &open);
    let Gate::Confirm { detail } = &gate else {
        panic!("a session with something in it has to be asked: {gate:?}");
    };
    assert!(
        detail.starts_with(new_project::DETAIL),
        "the first paragraph is the spec's own: {detail}"
    );
    assert!(
        detail.contains("jan.naivepost stays on disk as it is, with everything it has written \u{2014} this session simply stops being it."),
        "{detail}"
    );
    assert_eq!(new_project::QUESTION, "Start a new project?");
    assert_eq!(new_project::BUTTON, "Start new\u{2026}");

    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn f0_8_s3_a_session_that_never_had_a_name_says_there_is_nothing_to_come_back_to() {
    let root = temp_dir("working");
    let open = startup::session_dir(&root);

    let detail = new_project::confirm_detail(&open);
    assert!(
        detail.contains(
            "This session has never been saved under a name of its own, so there is nothing to come back to."
        ),
        "{detail}"
    );
    assert!(!detail.contains("stays on disk as it is"), "{detail}");

    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn f0_8_s3_a_question_asks_and_writes_nothing() {
    // Refusal and question have no effect to undo: Cancel is simply not pressing on.
    let root = temp_dir("no-write");
    let open = root.join("jan.naivepost");

    for gate in [
        new_project::press(true, false, &open),
        new_project::press(false, true, &open),
        new_project::press(false, false, &open),
    ] {
        assert!(matches!(
            gate,
            Gate::Refused { .. } | Gate::Name | Gate::Confirm { .. }
        ));
    }
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);

    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn f0_8_s4_the_default_name_is_todays_date_and_the_next_free_one() {
    // Two sessions on one day are ordinary, so a taken name gets a number rather than a refusal.
    let root = temp_dir("name");

    assert_eq!(
        new_project::free_name(&root, "2026-09-19"),
        "2026-09-19.naivepost"
    );
    fs::create_dir_all(root.join("2026-09-19.naivepost")).unwrap();
    assert_eq!(
        new_project::free_name(&root, "2026-09-19"),
        "2026-09-19-2.naivepost"
    );
    fs::create_dir_all(root.join("2026-09-19-2.naivepost")).unwrap();
    assert_eq!(
        new_project::free_name(&root, "2026-09-19"),
        "2026-09-19-3.naivepost"
    );

    // Added when missing and not twice: a name typed in full is the same project.
    assert_eq!(new_project::with_suffix("talk"), "talk.naivepost");
    assert_eq!(
        new_project::with_suffix("2026-09-19.naivepost"),
        "2026-09-19.naivepost"
    );
    assert_eq!(new_project::with_suffix("talk.NAIVEPOST"), "talk.NAIVEPOST");

    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn f0_8_s4_a_typed_name_gets_the_suffix_and_the_project_written() {
    let root = temp_dir("answer-typed");
    std::fs::create_dir_all(&root).unwrap();
    // `elsewhere/talk` is what a save sheet hands back when the folder was browsed to and the name typed.
    let answer = new_project::answer(&root, Some(&root.join("elsewhere/talk")));
    let new_project::Answer::Created(created) = answer else {
        panic!("a free typed name creates: {answer:?}")
    };
    assert_eq!(
        created.path,
        root.join("elsewhere/talk.naivepost"),
        "the suffix was appended"
    );
    assert!(
        created.path.join(project::PROJECT_FILE).is_file(),
        "S6 saved it"
    );
    assert_eq!(created.base, "talk.naivepost");
    assert_eq!(
        created.status,
        format!("new project \u{2014} {}", created.base)
    );
    assert_eq!(
        created.log,
        format!(
            ">>> new project {} -- the session is empty; outputs on disk are untouched",
            created.path.display()
        )
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f0_8_s4_a_name_that_already_has_the_suffix_is_not_doubled() {
    let root = temp_dir("answer-suffix");
    std::fs::create_dir_all(&root).unwrap();
    let answer = new_project::answer(&root, Some(&root.join("talk.naivepost")));
    let new_project::Answer::Created(created) = answer else {
        panic!("a free typed name creates: {answer:?}")
    };
    assert_eq!(
        created.path,
        root.join("talk.naivepost"),
        "no doubled suffix"
    );
    assert!(created.path.join(project::PROJECT_FILE).is_file());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f0_8_s5_a_typed_name_holding_a_project_is_refused() {
    let root = temp_dir("answer-taken");
    let taken = root.join("jan.naivepost");
    project_folder(&taken);
    let before = fs::read(taken.join(project::PROJECT_FILE)).unwrap();

    let answer = new_project::answer(&root, Some(&root.join("jan")));
    let new_project::Answer::Refused(reason) = answer else {
        panic!("a name holding a project is refused: {answer:?}")
    };
    assert!(
        reason
            .contains("jan.naivepost is a project already \u{2014} open it, or pick another name"),
        "{reason}"
    );
    let after = fs::read(taken.join(project::PROJECT_FILE)).unwrap();
    assert_eq!(before, after, "the project that was there is untouched");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f0_8_s4_a_dismissed_dialog_changes_nothing() {
    let root = temp_dir("answer-dismissed");
    std::fs::create_dir_all(&root).unwrap();
    let before: Vec<std::path::PathBuf> = std::fs::read_dir(&root)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect();
    assert!(before.is_empty(), "the folder starts empty");
    assert_eq!(
        new_project::answer(&root, None),
        new_project::Answer::Dismissed
    );
    assert_eq!(
        std::fs::read_dir(&root).unwrap().count(),
        0,
        "a dismissal wrote nothing"
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f0_8_s5_a_project_already_at_that_name_is_refused_and_left_alone() {
    // "Left alone" has to mean the file, not just the intent.
    let root = temp_dir("taken");
    let taken = project_folder(&root.join("taken.naivepost"));

    let err = new_project::create(&root, &root, "taken")
        .expect_err("a project already at that name is refused");
    assert_eq!(
        err,
        "taken.naivepost is a project already \u{2014} open it, or pick another name"
    );
    assert_eq!(
        project::load(&taken).unwrap().context,
        "the old session",
        "the refusal must not have written over the project"
    );

    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn f0_8_s6_a_new_project_is_written_and_said_so() {
    // The choosers follow the folder the project was put in: that is where its footage almost certainly is.
    let root = temp_dir("created");
    let videos = root.join("Videos");
    fs::create_dir_all(&videos).unwrap();

    let created = new_project::create(&root, &videos, "2026-09-19").expect("a free name creates");
    let path = videos.join("2026-09-19.naivepost");
    assert_eq!(created.path, path);
    assert_eq!(created.base, "2026-09-19.naivepost");
    assert!(path.join(project::PROJECT_FILE).is_file());
    assert_eq!(created.project, Project::default());
    assert!(created.project.sources.is_empty());
    assert!(created.project.context.is_empty());
    assert_eq!(created.status, "new project \u{2014} 2026-09-19.naivepost");
    assert_eq!(
        created.log,
        format!(
            ">>> new project {} -- the session is empty; outputs on disk are untouched",
            path.display()
        )
    );
    assert_eq!(created.chooser, Some(videos));

    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn f0_8_s6_a_session_named_under_the_root_keeps_its_choosers() {
    // Under the root the defaults already point there; New writes the project file and no folders.
    let root = temp_dir("under-root");

    let created = new_project::create(&root, &root, "scratch").expect("a free name creates");
    assert_eq!(created.chooser, None);
    assert_eq!(fs::read_dir(&created.path).unwrap().count(), 1);
    assert!(created.path.join(project::PROJECT_FILE).is_file());

    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn f0_8_s6_the_outputs_already_on_disk_are_untouched() {
    // Going back to the old project is Open, not undo.
    let root = temp_dir("untouched");
    let old = project_folder(&root.join("old.naivepost"));
    let render = old.join("render.mp4");
    fs::write(&render, b"the whole video").unwrap();

    new_project::create(&root, &root.join("elsewhere.naivepost"), "new")
        .expect("a free name creates");

    assert_eq!(fs::read(&render).unwrap(), b"the whole video");
    assert_eq!(project::load(&old).unwrap().context, "the old session");

    fs::remove_dir_all(&root).unwrap();
}
