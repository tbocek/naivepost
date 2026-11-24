//! Review Prepare #15: the frames, text gate and describe stages give a footage row ONE number, its place among all
//! the project's rows, which is what the clock helpers read it as (`describe_scale::clock_start`, `alongside`). The
//! first rewrite numbered the text gate's and describe's rows among footage rows only, so a microphone listed before a
//! camera put the camera's frames and its "hearing X alongside" offset on the microphone's clock.

use naivepost::project::{Project, Source};

fn row(path: &str, footage: bool) -> Source {
    Source {
        path: path.to_string(),
        footage,
        ..Default::default()
    }
}

#[test]
fn f1_6_f1_7_every_stage_numbers_a_camera_by_its_row() {
    let project = Project {
        sources: vec![
            row("project:sources/2026-11-05 10-00-00.wav", false),
            row("project:sources/2026-11-05 10-01-00.mkv", true),
        ],
        ..Default::default()
    };
    let index_of = |stage: naivepost::run_stages::Stage| -> Vec<String> {
        stage
            .tasks
            .iter()
            .map(|task| task.args[1].clone())
            .collect()
    };
    let frames = index_of(naivepost::frames_run::stage(&project));
    assert_eq!(
        frames,
        ["1"],
        "the frames stage numbers the camera by its row"
    );
    assert_eq!(
        index_of(naivepost::text_gate::stage(&project)),
        frames,
        "the text gate too"
    );
    assert_eq!(
        index_of(naivepost::describe_call::stage(&project)),
        frames,
        "and describe"
    );
    // What that number reads: the camera's own minute on the session, not the microphone's start.
    assert_eq!(
        naivepost::describe_scale::clock_start(Some(&project), 1),
        60.0
    );
}
