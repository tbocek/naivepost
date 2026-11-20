//! F1.10's second look over a socket: an answer that is none of the ways offered does not stand. The first way does,
//! said once and filed, so the next run asks nothing. One scenario per binary (the harness re-points process-wide env).
#![allow(dead_code)]

#[allow(clippy::duplicate_mod)]
#[path = "join_live_harness.rs"]
mod harness;

use crate::suite::joined_answer;
use harness::*;
use joined_answer::chat;

#[test]
fn f1_10_s3_a_second_look_off_the_offer_leaves_the_first_way() {
    let fixture = fixture("off-the-offer");
    // Offered: from "the network is" up to [CUT] (5 off BEFORE), or "the network is" alone. Answered: "today".
    let llm = FakeLlm::start(vec![chat("", "the network goes"), chat("today", "")]);
    point_at(&llm.url());
    let lines = press(&fixture.tree, &fixture.project);
    assert!(
        lines.contains(&naivepost::joins::unpicked_line(1)),
        "said once: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.ends_with("join 1 of 1: 5 word(s) off BEFORE, 0 off AFTER")),
        "the first way stands, not the answer off the offer: {lines:?}"
    );
    let quiet = FakeLlm::start(vec![chat("", "")]);
    point_at(&quiet.url());
    let again = press(&fixture.tree, &fixture.project);
    assert_eq!(
        quiet.drained(),
        0,
        "filed: the next run asks nothing: {again:?}"
    );
    assert!(
        again
            .iter()
            .any(|line| line.ends_with("join 1 of 1: 5 word(s) off BEFORE, 0 off AFTER")),
        "{again:?}"
    );
}
