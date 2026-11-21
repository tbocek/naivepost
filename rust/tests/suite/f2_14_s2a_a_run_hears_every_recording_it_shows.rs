//! F2.14 §S2a: a filmed run is cut by the words of EVERY recording it shows, each through the sound it carries. A run
//! is merged from recordings that overlap or touch, and only the first recording under its first second was read: a
//! second camera's speech was left out of the cut, and a sound-off camera hearing the recorder (04 F1.15) cut nothing.

use naivepost::cut::Cut;
use naivepost::cut_suggest_words_run as words_run;
use naivepost::layout::Tree;
use naivepost::project::{Project, Source};
use naivepost::requests::{AlignedDoc, Word};
use naivepost::timeline::Recording;

use crate::common;

fn project(tag: &str, sources: &[&str]) -> Tree {
    let dir = common::temp_dir(tag).join(format!("{tag}.naivepost"));
    std::fs::create_dir_all(&dir).unwrap();
    let project = Project {
        sources: sources
            .iter()
            .map(|name| Source {
                path: format!("project:sources/{name}"),
                footage: name.ends_with(".mkv"),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    naivepost::project::save(&project, &dir).unwrap();
    Tree::new(&dir).unwrap()
}

/// Words spoken at these seconds of the recording's own clock, 0.3 s each, as the aligner times them.
fn said(tree: &Tree, base: &str, at: &[f64]) {
    let words = at
        .iter()
        .map(|at| Word {
            word: "word".into(),
            start_sample: (at * 16_000.0) as u64,
            end_sample: ((at + 0.3) * 16_000.0) as u64,
        })
        .collect();
    naivepost::requests::write_aligned(tree, base, &AlignedDoc { words }).unwrap();
}

fn recording(base: &str, start: f64, end: f64) -> Recording {
    Recording {
        base: base.to_string(),
        start,
        end,
    }
}

#[test]
fn f2_14_s2a_a_second_camera_s_speech_is_in_its_run() {
    let (a, b) = ("2026-10-25 10-00-00", "2026-10-25 10-00-30");
    let tree = project("two-cameras", &[&format!("{a}.mkv"), &format!("{b}.mkv")]);
    said(&tree, a, &[5.0, 10.0]);
    said(&tree, b, &[40.0, 45.0]);
    // B starts 30 s into A and runs on past it: one filmed run, 0-90 s.
    naivepost::ui::set_session_recordings(&[recording(a, 0.0, 60.0), recording(b, 30.0, 90.0)]);
    let runs = words_run::runs_of(&tree, &Cut::default());
    assert_eq!(runs.len(), 1, "one run over both cameras: {runs:?}");
    assert!((runs[0].first_spoken - 5.0).abs() < 1e-6);
    assert!(
        (runs[0].last_spoken - 75.3).abs() < 1e-6,
        "B's last word, 45 s into B, at session 75 s, ends the run's speech: {}",
        runs[0].last_spoken
    );
    assert_eq!(runs[0].words.len(), 4);
}

#[test]
fn f2_14_s2a_a_camera_that_hears_the_recorder_is_cut_by_the_recorder_s_words() {
    // The recorder started 10 s before the camera; the camera carries the recorder's sound (same_sound.tsv).
    let (cam, recorder) = ("2026-10-25 10-00-10", "2026-10-25 10-00-00");
    let tree = project(
        "hears-recorder",
        &[&format!("{cam}.mkv"), &format!("{recorder}.wav")],
    );
    said(&tree, recorder, &[15.0, 25.0]);
    let listed = naivepost::sync_sound::same_sound_path(&tree);
    std::fs::create_dir_all(listed.parent().unwrap()).unwrap();
    std::fs::write(&listed, format!("{cam}\t{recorder}\n")).unwrap();
    naivepost::ui::set_session_recordings(&[recording(cam, 10.0, 70.0)]);
    let runs = words_run::runs_of(&tree, &Cut::default());
    assert_eq!(
        runs.len(),
        1,
        "the camera's run has the recorder's words: {runs:?}"
    );
    assert!(
        (runs[0].first_spoken - 15.0).abs() < 1e-6 && (runs[0].last_spoken - 25.3).abs() < 1e-6,
        "on the session clock, where the recorder said them: {:?}",
        (runs[0].first_spoken, runs[0].last_spoken)
    );
}
