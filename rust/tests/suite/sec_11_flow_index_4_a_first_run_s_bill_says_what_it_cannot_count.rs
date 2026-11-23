// §11 §4 "Model calls at a glance" / §04 F1.1 S4: what a ▶ press says it is about to ask, before any stage runs.
//
// 11-news (2026-11-21), a first run: the log opened with "prepare: 0 frames → 0 vision · 0 lines → 0 fixer" and
// "Prepare: retake ×3 · cached", then described and fixed twelve recordings. Nothing was on disk yet, so the counts
// were zeros, describe and fix were left out as if they asked nobody, and the table's "· cached" read as answers
// already in hand.

use crate::common::CallOf;
use naivepost::layout::Tree;
use naivepost::model_calls::{self, CACHE_NOTE, COUNTED_LATER};
use naivepost::project::{MarkingPass, Project, Source};
use naivepost::{prepare, prepare_run};

use crate::common::temp_dir_tagged;

fn footage(path: &str) -> Source {
    Source {
        path: path.to_string(),
        footage: true,
        ..Source::default()
    }
}

#[test]
fn s4_a_first_run_opens_without_a_row_of_zeros() {
    let project = Project {
        sources: vec![footage("recordings/2026-11-21 14-20-54.mkv")],
        ..Project::default()
    };
    let lines = prepare_run::start_log(&project, &prepare::Counts::default());
    assert!(
        !lines.iter().any(|line| line.contains("0 frames")),
        "nothing is on disk yet, so nothing is counted: {lines:?}"
    );
    let counted = prepare::Counts {
        frames: 63,
        lines: 2,
    };
    let lines = prepare_run::start_log(&project, &counted);
    assert!(
        lines
            .iter()
            .any(|line| line == &format!(">>> prepare: {}", prepare::inputs_readout(&counted))),
        "what a rerun finds on disk is still said: {lines:?}"
    );
}

#[test]
fn s4_the_bill_says_the_cache_in_words_once() {
    let bill = model_calls::prepare(40, 100, MarkingPass::Retakes, 0);
    let line = bill.one_line();
    assert!(
        !line.contains("\u{b7} cached"),
        "no table shorthand in the log: {line}"
    );
    assert_eq!(
        line,
        format!("describe \u{d7}10 \u{b7} fix \u{d7}4 \u{b7} retake \u{d7}3 \u{2014} {CACHE_NOTE}"),
    );
    assert_eq!(
        line.matches(CACHE_NOTE).count(),
        1,
        "said once for the step: {line}"
    );
}

#[test]
fn s4_a_first_run_s_bill_names_what_it_cannot_count_yet() {
    let bill = model_calls::prepare(0, 0, MarkingPass::Retakes, 0);
    let line = bill.before_ingest().line_with(Some(COUNTED_LATER));
    assert_eq!(
        line,
        format!("retake \u{d7}3 \u{2014} {COUNTED_LATER}; {CACHE_NOTE}"),
        "describe and fix are said to come, not left out as if they asked nobody"
    );
    // Partial frames on disk are not what describe will be asked either.
    let partial = model_calls::prepare(12, 30, MarkingPass::Retakes, 0).before_ingest();
    assert!(partial.of("describe").is_none() && partial.of("fix").is_none());
    // Nothing else to ask: the note stands alone.
    let joins = model_calls::prepare(0, 0, MarkingPass::Joins, 0).before_ingest();
    assert_eq!(joins.line_with(Some(COUNTED_LATER)), COUNTED_LATER);
}

#[test]
fn s4_ingest_is_pending_until_every_source_has_its_frames_and_words() {
    let root = temp_dir_tagged("bill-ingest");
    let tree = Tree::new(naivepost::startup::session_dir(&root)).expect("a project folder");
    let project = Project {
        sources: vec![footage("recordings/a.mkv"), footage("recordings/b.mkv")],
        ..Project::default()
    };
    assert!(
        prepare::ingest_pending(&tree, &project),
        "a fresh folder has neither"
    );
    for lane in ["a", "b"] {
        let frames = tree.frames_dir(lane);
        std::fs::create_dir_all(&frames).expect("the frames folder");
        std::fs::write(frames.join("0001.jpg"), b"jpg").expect("a frame");
    }
    assert!(
        prepare::ingest_pending(&tree, &project),
        "frames without words: fix cannot be counted"
    );
    std::fs::create_dir_all(tree.transcript_tsv("a").parent().expect("a folder")).expect("folder");
    std::fs::write(tree.transcript_tsv("a"), "0.00\t1.00\tSPEAKER_00\thello\n").expect("words");
    assert!(
        prepare::ingest_pending(&tree, &project),
        "b still has no words"
    );
    std::fs::create_dir_all(tree.transcript_tsv("b").parent().expect("a folder")).expect("folder");
    std::fs::write(tree.transcript_tsv("b"), "0.00\t1.00\tSPEAKER_00\thi\n").expect("words");
    assert!(
        !prepare::ingest_pending(&tree, &project),
        "every source has both"
    );
}
