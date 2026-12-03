//! F1.10 S3's live half over a socket, one scenario per binary (the fixture re-points process-wide env).

use crate::suite::join_live_harness as harness;

use crate::suite::joined_answer;
use harness::*;
use joined_answer::chat;

#[test]
fn f1_10_s3_a_live_answer_is_matched_back_and_both_files_are_written() {
    let fixture = fixture("applied");
    // Answered in text, as a model may and a profile's older wording asks: read like the call (§3.5).
    // "is live today": three words off BEFORE; dedupe then takes the earlier "the network" too, emptying
    // take-a, so the join carries the whole-take marker.
    let llm = FakeLlm::start(vec![chat("is live today", "")]);
    let addr = point_at(&llm.url());
    let lines = press(&fixture.tree, &fixture.project);
    let seen = llm.next_seen();
    assert_eq!(
        seen.reply,
        chat("is live today", ""),
        "the ask was answered with this scenario's own reply over HTTP at {addr}"
    );
    assert!(
        seen.body.contains("\"name\":\"remove_at_join\"") && !seen.body.contains("tool_choice"),
        "the ask offers remove_at_join and does not force it (§3.5): {}",
        clip(&seen.body)
    );
    assert!(
        seen.body.contains("\"enable_thinking\":true"),
        "thinking stayed on: {}",
        clip(&seen.body)
    );
    assert!(
        seen.body.contains(&TAKE_A.join(" ")) && seen.body.contains(&TAKE_B.join(" ")),
        "the request carried the take before and the take after the seam"
    );
    let text = read(&fixture.tree.final_txt());
    assert_eq!(
        text.trim(),
        TAKE_B.join(" "),
        "only take-b's words survive the seam repair plus the dedupe"
    );
    assert!(!text.contains("today"), "the dropped word is gone: {text}");
    let marks = read(&fixture.tree.retakes_tsv());
    assert!(
        !marks.trim().is_empty(),
        "the dropped run is a mark: {marks}"
    );
    assert!(
        lines.iter().any(|line| line.contains("off BEFORE")),
        "the applied seam said what it took: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with(">>> text edit: 5 of 10 words removed in 1 stretch(es)")),
        "S6's completion line states the count for {addr}: {lines:?}"
    );
}
