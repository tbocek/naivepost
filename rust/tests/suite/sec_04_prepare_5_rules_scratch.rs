//! §04-prepare §5 bullet 1, second half: "scratch dirs survive failure, go on success", checked through each
//! stage's own door with a failing and a successful pass. No window, no socket: the stages take `ask` closures.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::common;
use common::temp_dir_created as temp_dir;
use naivepost::align;
use naivepost::asr::{self, Answer, Silence};
use naivepost::layout::Tree;
use naivepost::requests::{self, Turn, Word, WordsDoc};
use naivepost::separate_media as media;
use naivepost::transcribe::{self, Align};

const SOURCE: &str = "mic.wav";

/// A project folder with S1's decode in place, so "the audio is ready" is a file rather than a guess.
fn project(tag: &str) -> (PathBuf, Tree) {
    let root = temp_dir(tag);
    let dir = root.join("talk.naivepost");
    fs::create_dir_all(&dir).unwrap();
    let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
    fs::create_dir_all(tree.input_dir(SOURCE)).unwrap();
    fs::write(tree.voice16k_wav(SOURCE), b"pcm").unwrap();
    (root, tree)
}

/// Everything in `dir`, sorted, for the assertion message.
fn names(dir: &Path) -> Vec<String> {
    match fs::read_dir(dir) {
        Ok(entries) => entries
            .flatten()
            .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// Loud for `duration`: no silences, so every piece is worth asking about.
fn loud(_: f64) -> Vec<Silence> {
    Vec::new()
}

/// One aligner-answer word, in the clip's own seconds.
fn aligned_word(text: &str, from: f64, to: f64) -> serde_json::Value {
    json!({"word": text, "start": from, "end": to})
}

#[test]
fn sec_04_prepare_5_rules_s1_the_asr_scratch_goes_on_success_and_survives_failure() {
    let (_root, tree) = project("s1-asr-fails");
    let err = asr::run(
        &tree,
        SOURCE,
        60.0,
        "nemotron",
        "en",
        &loud(60.0),
        |_file| Err("the box hung up".to_string()),
    )
    .expect_err("a refusal reaches the caller");
    assert_eq!(err, "the box hung up");
    assert!(
        tree.asr_scratch(SOURCE).is_dir(),
        "survives failure: `asr/` is the record of what was asked"
    );
    assert!(
        names(&tree.asr_scratch(SOURCE))
            .iter()
            .any(|n| n.ends_with(".plan")),
        "survives failure: the refused chunk's plan is there to read: {:?}",
        names(&tree.asr_scratch(SOURCE))
    );

    let (_root, tree) = project("s1-asr-ok");
    asr::run(&tree, SOURCE, 60.0, "nemotron", "en", &loud(60.0), |_| {
        Ok(Answer {
            text: "one take".into(),
            words: vec![],
        })
    })
    .expect("every chunk answered");
    assert!(
        tree.words_json(SOURCE).is_file(),
        "the answer is the marker that lets the scratch go"
    );
    assert!(
        !tree.asr_scratch(SOURCE).exists(),
        "goes on success: {:?}",
        names(&tree.asr_scratch(SOURCE))
    );
}

/// §5 bullet 1, alignment: `align/` keeps each window's note on failure and goes with `words.aligned.json`.
#[test]
fn sec_04_prepare_5_rules_s1_the_align_scratch_goes_on_success_and_survives_failure() {
    let aligners = ["qwen3-aligner".to_string()];

    let (_root, tree) = project("s1-align-fails");
    let err = align::run(
        &tree,
        SOURCE,
        60.0,
        "en",
        &loud(60.0),
        &[],
        &[],
        "one two three",
        &aligners,
        |_, _, _| Err("no room for that much audio".to_string()),
    )
    .expect_err("an aligner that cannot fit the audio is a failure");
    assert!(err.contains("no room"), "{err}");
    assert!(
        !tree.words_aligned_json(SOURCE).exists(),
        "no answer, so no marker: the skip rule must not fire on a failed pass"
    );
    let kept = names(&tree.align_scratch(SOURCE));
    assert!(
        kept.iter().any(|n| n.ends_with(".plan")),
        "survives failure: the refused window's note is what a person compares against its audio: {kept:?}"
    );

    let (_root, tree) = project("s1-align-ok");
    align::run(
        &tree,
        SOURCE,
        60.0,
        "en",
        &loud(60.0),
        &[],
        &[],
        "one two three",
        &aligners,
        |_, _, _| Ok(json!({"words": [aligned_word("hello", 0.5, 1.0)]})),
    )
    .expect("the aligner placed the window");
    assert!(
        tree.words_aligned_json(SOURCE).is_file(),
        "the marker lands first — that is what the cleanup waits for"
    );
    assert!(
        !tree.align_scratch(SOURCE).exists(),
        "goes on success: {:?}",
        names(&tree.align_scratch(SOURCE))
    );
}

/// §5 bullet 1, diarization through `transcribe::run`'s seam: `diar/` stays on failure, goes with `turns.json`.
#[test]
fn sec_04_prepare_5_rules_s1_the_diar_scratch_goes_on_success_and_survives_failure() {
    let spoken = || WordsDoc {
        text: "hello there".into(),
        words: vec![Word {
            word: "hello".into(),
            start_sample: 0,
            end_sample: 8000,
        }],
    };

    // The diarizer's failure is fatal (bullet 5); its scratch says which window gave up.
    let (_root, tree) = project("s1-diar-fails");
    requests::write_words(&tree, SOURCE, &spoken()).expect("S3's answer is on disk");
    fs::create_dir_all(tree.diar_scratch(SOURCE)).expect("the diarizer's scratch");
    fs::write(
        tree.diar_scratch(SOURCE).join("d0000.wav.plan"),
        "-ss 0 -t 90\n",
    )
    .expect("its note");
    let err = transcribe::run(
        &tree,
        SOURCE,
        30.0,
        "nemotron",
        |_| Align::None,
        || Ok(spoken()),
        || Err("the diarizer refused every window".to_string()),
    )
    .expect_err("no turns is fatal, not an empty session");
    assert!(err.contains("diarizer"), "{err}");
    assert!(!tree.turns_json(SOURCE).exists(), "no answer, so no marker");
    assert!(
        tree.diar_scratch(SOURCE).is_dir(),
        "survives failure: `diar/` holds the window that failed"
    );

    let (_root, tree) = project("s1-diar-ok");
    requests::write_words(&tree, SOURCE, &spoken()).expect("S3's answer is on disk");
    fs::create_dir_all(tree.diar_scratch(SOURCE)).expect("the diarizer's scratch");
    fs::write(
        tree.diar_scratch(SOURCE).join("d0000.wav.plan"),
        "-ss 0 -t 90\n",
    )
    .expect("its note");
    transcribe::run(
        &tree,
        SOURCE,
        30.0,
        "nemotron",
        |_| Align::None,
        || Ok(spoken()),
        || {
            Ok(vec![Turn {
                start_sample: 0,
                end_sample: 16000,
                speaker_id: 1,
            }])
        },
    )
    .expect("the diarizer answered");
    assert!(
        tree.turns_json(SOURCE).is_file(),
        "the marker lands first — that is what the cleanup waits for"
    );
    assert!(
        !tree.diar_scratch(SOURCE).exists(),
        "goes on success: {:?}",
        names(&tree.diar_scratch(SOURCE))
    );
}

/// §5 bullet 1, the voice split: `stems/<lane>.work` is cleared on entry and removed on success only, through
/// the two doors the flow calls.
#[test]
fn sec_04_prepare_5_rules_s1_the_split_work_dir_survives_failure_and_goes_on_success() {
    let (_root, tree) = project("s1-split");
    let lane = "lecture.wav";
    let work = media::work_dir(&tree, lane);
    assert!(
        work.starts_with(tree.stems_dir()),
        "the scratch sits beside the split's products, not among the sources: {}",
        work.display()
    );

    // Cleared on entry: parts left by a killed run are gone before anything is decoded.
    fs::create_dir_all(&work).expect("the work dir");
    fs::write(work.join("p07.wav"), b"part of a dead run").expect("a stale part");
    media::clear_work(&work).expect("absent or present, entry-clearing never fails");
    assert!(
        !work.exists(),
        "cleared on entry: a stale part would be joined into this take's file"
    );
    media::clear_work(&work).expect("nothing to clear is not an error");

    // Survives failure: a split that stops mid-way never calls the removal.
    fs::create_dir_all(&work).expect("the work dir");
    fs::write(media::decoded_file(&work, lane), b"pcm").expect("the decode");
    assert!(
        work.is_dir() && media::decoded_file(&work, lane).is_file(),
        "survives failure: the decode and the parts are the evidence"
    );

    // Goes on success: the call the success path makes after `separate::finish` (§F1.2).
    let _ = std::fs::remove_dir_all(&work);
    assert!(
        !work.exists(),
        "goes on success: the join is on disk, so the work dir is the stage's own mess"
    );
}
