//! F1.10 over a socket: an answer taking out of AFTER words BEFORE already said is applied from BEFORE at once.

use crate::suite::join_live_harness as harness;

use crate::suite::joined_answer;
use harness::*;
use joined_answer::chat;

/// The later saying taken out of AFTER goes from BEFORE through [CUT] at once, with no second ask (11-cloud 33:51).
#[test]
fn f1_10_s3_the_later_saying_goes_from_before_without_asking_again() {
    let fixture = fixture("later-saying");
    let llm = FakeLlm::start(vec![chat("", "the network goes")]);
    point_at(&llm.url());
    let lines = press(&fixture.tree, &fixture.project);
    let _ = llm.next_seen();
    assert_eq!(llm.drained(), 0, "one ask, no second look");
    assert!(
        lines
            .iter()
            .any(|line| line.ends_with("join 1 of 1: 5 word(s) off BEFORE, 0 off AFTER")),
        "the earlier saying goes, AFTER stays whole: {lines:?}"
    );
}
