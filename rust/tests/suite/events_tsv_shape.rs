//! §01-project-and-files#6-text-formats — the `events.tsv` row (`start\tend\ttext`, two decimals, `same` folds
//! when read): the describe stage's writer and every live reader agree on it.

use std::fs;

use crate::common;
use common::project_tree as project;
use naivepost::describe;
use naivepost::fix_transcripts as fix;
use naivepost::layout::Tree;
use naivepost::textfmt::{self, FrameEvent};
use naivepost::tools::describe::{Batch, Event};

fn scratch(tag: &str) -> (std::path::PathBuf, Tree) {
    project(tag)
}

#[test]
fn sec_01_project_and_files_6_text_formats_s1_what_the_describe_stage_writes_the_readers_parse() {
    let (_root, tree) = scratch("s1");
    let frames = [0.0, 1.0, 4.5];
    let events = [Event {
        frame: 2,
        text: "a slide changes".into(),
        calm: false,
    }];
    let rows = describe::events_rows(&frames, &events, true, 6.0);
    describe::write_chunk(&tree, "lecture", &rows, Some("On the slide.")).expect("the chunk lands");

    assert_eq!(
        fs::read_to_string(tree.events_tsv("lecture")).unwrap(),
        "0.00\t1.00\tsame\n1.00\t4.50\ta slide changes\n4.50\t6.00\tsame\n"
    );

    // The fold keeps the end the writer gave the event, not its own second.
    let folded = textfmt::read_events(&tree.events_tsv("lecture")).unwrap();
    assert_eq!(
        folded.len(),
        1,
        "both `same` rows fold into the one real event: {folded:?}"
    );
    assert_eq!((folded[0].start, folded[0].end), (1.0, 6.0));
    assert_eq!(
        folded[0].text, "a slide changes",
        "the words arrive intact, not as a number"
    );

    let via_fix = fix::load_events(&tree, "lecture");
    assert_eq!(
        via_fix, folded,
        "the fix pass reads exactly what the fold rule says"
    );
    assert_eq!(
        via_fix[0].end, 6.0,
        "the real end, not the frame's own second"
    );
}

/// Consecutive `same` rows extend the reading in front of them; the last row ends where the batch's coverage ended.
#[test]
fn sec_01_project_and_files_6_text_formats_s2_one_row_per_frame_and_same_extends_the_previous_row_when_read(
) {
    let (_root, tree) = scratch("s2");
    let frames = [0.0, 1.0, 2.0, 3.0];
    let events = [Event {
        frame: 1,
        text: "title slide".into(),
        calm: false,
    }];
    let rows = describe::events_rows(&frames, &events, true, 4.0);
    describe::write_chunk(&tree, "lecture", &rows, None).expect("chunk written");

    assert_eq!(
        fs::read_to_string(tree.events_tsv("lecture")).unwrap(),
        "0.00\t1.00\ttitle slide\n1.00\t2.00\tsame\n2.00\t3.00\tsame\n3.00\t4.00\tsame\n",
        "one row per frame, the `same` ones included: writing folds nothing"
    );

    let read = textfmt::read_events(&tree.events_tsv("lecture")).unwrap();
    assert_eq!(
        read.len(),
        1,
        "three `same` rows extend the one event: {read:?}"
    );
    assert_eq!(
        (read[0].start, read[0].end),
        (0.0, 4.0),
        "extended to the batch's own end"
    );
    assert_eq!(read[0].text, "title slide");
}

/// F1.7 S6: a cold batch's first frame is never `same`; §6 force-writes `Calm; same view.` there.
#[test]
fn sec_01_project_and_files_6_text_formats_s3_a_cold_batch_writes_the_calm_line_for_its_first_frame(
) {
    let (_root, tree) = scratch("s3");
    let frames = [0.0, 1.0];

    let cold = describe::events_rows(&frames, &[], false, 2.0);
    assert_eq!(
        cold,
        vec![
            format!("0.00\t1.00\t{}", Batch::SAME_WITHOUT_HISTORY),
            "1.00\t2.00\tsame".to_string()
        ],
        "frame 1 gets its own reading, not a `same` about a second nobody watched"
    );
    let warm = describe::events_rows(&frames, &[], true, 2.0);
    assert_eq!(warm, vec!["0.00\t1.00\tsame", "1.00\t2.00\tsame"]);

    describe::write_chunk(&tree, "cold", &cold, None).unwrap();
    assert_eq!(
        fs::read_to_string(tree.events_tsv("cold")).unwrap(),
        format!(
            "0.00\t1.00\t{}\n1.00\t2.00\tsame\n",
            Batch::SAME_WITHOUT_HISTORY
        )
    );
    let read_back = textfmt::read_events(&tree.events_tsv("cold")).unwrap();
    assert_eq!(
        read_back,
        vec![FrameEvent {
            start: 0.0,
            end: 2.0,
            text: Batch::SAME_WITHOUT_HISTORY.to_string()
        }],
        "the calm line reaches a reader as the opening reading"
    );
    describe::write_chunk(&tree, "warm", &warm, None).unwrap();
    assert_eq!(
        textfmt::read_events(&tree.events_tsv("warm"))
            .unwrap()
            .iter()
            .map(|e| (e.start, e.end))
            .collect::<Vec<_>>(),
        // Only `same` rows: nothing real to extend, so nothing comes back (the resume reads rows unfolded).
        Vec::<(f64, f64)>::new(),
        "a `same` extends a real reading in front of it, and this file holds none"
    );
    assert_eq!(
        describe::read_events(&tree, "warm")
            .iter()
            .map(|row| (row.at, row.text.as_str()))
            .collect::<Vec<_>>(),
        vec![(0.0, "same"), (1.0, "same")],
        "the resume sees both frames: each frame's own second marks its chunk answered"
    );
}

/// Bytes planted by hand: an older version wrote `start\ttext`; such a row ends where it started.
#[test]
fn sec_01_project_and_files_6_text_formats_s4_a_legacy_two_column_file_still_reads() {
    let (_root, tree) = scratch("s4");
    let path = tree.events_tsv("lecture");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "1.0\ta slide changes\n").unwrap();

    let read = textfmt::read_events(&path).unwrap();
    assert_eq!(
        read,
        vec![FrameEvent {
            start: 1.0,
            end: 1.0,
            text: "a slide changes".into()
        }]
    );
    assert_eq!(
        fix::load_events(&tree, "lecture"),
        read,
        "and the fix pass gets it too"
    );

    fs::write(&path, "1.0\ta slide changes\n2.0\tsame\n").unwrap();
    let folded = textfmt::read_events(&path).unwrap();
    assert_eq!(folded.len(), 1);
    assert_eq!((folded[0].start, folded[0].end), (1.0, 2.0));

    let rows = describe::read_events(&tree, "lecture");
    assert_eq!(
        rows.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(),
        vec!["a slide changes", "same"]
    );

    fs::write(&path, "1.0\n").unwrap();
    let err = textfmt::read_events(&path).unwrap_err();
    assert!(err.contains("events.tsv"), "{err}");
    assert!(err.contains("expected start, end and text"), "{err}");
}

/// The resume marker is the row's start second; the model's rolling window carries text with no end number.
#[test]
fn sec_01_project_and_files_6_text_formats_s5_the_resume_skips_the_chunks_already_in_the_file() {
    let (_root, tree) = scratch("s5");
    // Eight frames, four per request: chunks start at t=0 and t=4.
    let frames: Vec<f64> = (0..8).map(|i| i as f64).collect();
    let first = describe::events_rows(
        &frames[..4],
        &[Event {
            frame: 2,
            text: "graph appears".into(),
            calm: false,
        }],
        true,
        4.0,
    );
    describe::write_chunk(&tree, "lecture", &first, Some("Graph.")).unwrap();

    let done = describe::read_events(&tree, "lecture");
    assert_eq!(
        describe::starts_already_logged(&done, &frames, describe::FRAMES_PER_REQ),
        vec![0],
        "the answered chunk is skipped, the untouched one runs again"
    );

    let second = describe::events_rows(
        &frames[4..],
        &[Event {
            frame: 1,
            text: "the speaker points left".into(),
            calm: false,
        }],
        true,
        8.0,
    );
    describe::write_chunk(&tree, "lecture", &second, Some("Still the graph.")).unwrap();
    let done = describe::read_events(&tree, "lecture");
    assert_eq!(
        describe::starts_already_logged(&done, &frames, describe::FRAMES_PER_REQ),
        vec![0, 4]
    );

    let seeded = describe::seed_history(&done);
    assert_eq!(seeded.len(), 3, "the last three rows, oldest first");
    assert!(
        seeded
            .iter()
            .all(|text| !text.starts_with(char::is_numeric)),
        "no row begins with its own end: {seeded:?}"
    );
    assert_eq!(
        seeded,
        vec!["same", "same", "same"],
        "the window is the readings verbatim, `same` ones included: {seeded:?}"
    );
    assert!(done.iter().any(|row| row.text == "graph appears"));
}
