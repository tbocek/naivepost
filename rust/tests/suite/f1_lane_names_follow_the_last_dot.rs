//! Every Prepare stage and the merge file a recording's work under its name less the last extension
//! (`audio_task::source_lane`), so `talk.v2.mkv` and a voice split's halves each keep their own lane.

use naivepost::project::{Project, Source};

fn source(path: &str) -> Source {
    Source {
        path: path.to_string(),
        footage: path.ends_with(".mkv"),
        ..Default::default()
    }
}

#[test]
fn f1_every_stage_names_a_recording_s_lane_alike() {
    let project = Project {
        sources: vec![
            source("project:sources/talk.v2.mkv"),
            source("project:sources/lecture.split-voice.wav"),
            source("project:sources/lecture.split-novoice.mkv"),
            source("project:sources/2026-11-20 09-10-11.mkv"),
        ],
        ..Default::default()
    };
    let merged: Vec<String> = naivepost::fix_session::placed_sources(&project)
        .into_iter()
        .map(|placed| placed.base)
        .collect();
    let filed: Vec<String> = project
        .sources
        .iter()
        .map(|source| naivepost::audio_task::source_lane(&source.path))
        .collect();
    assert_eq!(
        filed,
        [
            "talk.v2",
            "lecture.split-voice",
            "lecture.split-novoice",
            "2026-11-20 09-10-11"
        ]
    );
    assert_eq!(
        merged, filed,
        "the merge reads the folders the stages wrote"
    );
}
