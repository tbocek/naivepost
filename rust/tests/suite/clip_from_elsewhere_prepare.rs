//! A clip from elsewhere (§03-shell §4's 🎞, 2026-11-22): a source that is not a recording of the session. It has no
//! place on the session's clock (a date in its name moves nothing), and Prepare leaves it out of the talk: no
//! transcription, no fix, no text gate or description, no sound lining up; only its frames are taken.

use naivepost::project::{Project, Source};

fn row(path: &str, footage: bool, clip: bool) -> Source {
    Source {
        path: path.to_string(),
        footage,
        clip,
        ..Default::default()
    }
}

fn session() -> Project {
    Project {
        sources: vec![
            row("project:sources/2026-11-05 10-00-00.mkv", true, false),
            row("project:sources/2026-11-05 10-01-00.mkv", true, false),
            // A phone video from a year before: its name's date is no place in this session.
            row("project:sources/VID_20251105_090000.mp4", true, true),
        ],
        ..Default::default()
    }
}

#[test]
fn a_clips_name_moves_nothing_on_the_session_clock() {
    let project = session();
    assert_eq!(
        naivepost::describe_scale::clock_start(Some(&project), 0),
        0.0,
        "the first recording is zero"
    );
    assert_eq!(
        naivepost::describe_scale::clock_start(Some(&project), 1),
        60.0
    );
    assert_eq!(
        naivepost::describe_scale::clock_start(Some(&project), 2),
        0.0,
        "the clip at the session's start"
    );
    assert_eq!(
        project.sources[2].clock_name(),
        "",
        "a clip has no name on the clock"
    );
    let placed = naivepost::fix_session::placed_sources(&project);
    assert_eq!(placed.len(), 2, "the fixer's list is the talk: {placed:?}");
    let order: Vec<&str> = naivepost::fix_session::in_clock_order(&project)
        .iter()
        .map(|source| source.path.as_str())
        .collect();
    assert_eq!(
        order,
        [
            "project:sources/2026-11-05 10-00-00.mkv",
            "project:sources/2026-11-05 10-01-00.mkv"
        ]
    );
    assert_eq!(project.talk_paths().len(), 2);
}

#[test]
fn prepare_takes_a_clips_frames_and_nothing_else() {
    let project = session();
    let plan = naivepost::run_stages::plan(naivepost::run::Step::Prepare, &project);
    let clip = "project:sources/VID_20251105_090000.mp4";
    let asks_for = |stage: &str| {
        plan.iter()
            .filter(|planned| planned.name == stage)
            .flat_map(|planned| planned.tasks.iter())
            .any(|task| task.args.first().map(String::as_str) == Some(clip))
    };
    assert!(asks_for("frames"), "its frames are taken");
    for stage in ["speech", "textgate", "describe", "fix", "smooth"] {
        assert!(!asks_for(stage), "{stage} leaves the clip out");
    }
}
