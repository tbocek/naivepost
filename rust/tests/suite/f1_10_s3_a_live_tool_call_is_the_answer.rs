//! F1.10 S3's live half over a socket, one scenario per binary (the fixture re-points process-wide env).

use crate::suite::join_live_harness as harness;

use crate::suite::joined_answer;
use harness::*;
use joined_answer::called;

/// §3.5: the join is answered by calling `remove_at_join`; its two arguments are the quotes, and no text comes with it.
#[test]
fn f1_10_s3_a_live_tool_call_is_the_answer() {
    let fixture = fixture("called");
    let llm = FakeLlm::start(vec![called("is live today", "")]);
    point_at(&llm.url());
    let lines = press(&fixture.tree, &fixture.project);
    assert_eq!(llm.next_seen().reply, called("is live today", ""));
    let text = read(&fixture.tree.final_txt());
    assert_eq!(
        text.trim(),
        TAKE_B.join(" "),
        "the call's quote came off BEFORE as a text answer's does: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("off BEFORE")),
        "the applied join said what it took: {lines:?}"
    );
    // The cache holds the arguments, the shape a text answer is filed in, so a rerun reads either the same way.
    let again = press(&fixture.tree, &fixture.project);
    assert!(
        llm.seen().len() == 1,
        "the second press asked nothing: {again:?}"
    );
}
