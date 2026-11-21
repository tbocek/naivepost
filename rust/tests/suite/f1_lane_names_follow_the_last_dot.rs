//! Every Prepare stage files a recording's work under the same folder: its file name less the LAST extension
//! (`audio_task::source_lane`, which frames, ASR, retakes and the voice split use). The merge read its lanes up to the
//! FIRST dot, so a voice split's halves (`lecture.split-voice.wav`, `lecture.split-novoice.mkv`) both read the
//! original's `inputs/lecture`, and `talk.v2.mkv` read an empty `inputs/talk` and vanished from `session.tsv`.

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
