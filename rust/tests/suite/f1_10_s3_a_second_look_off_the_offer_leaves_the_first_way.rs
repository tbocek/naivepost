//! F1.10's second look over a socket: an answer none of the offered ways does not stand; the first way does.

use crate::suite::join_live_harness as harness;

use crate::suite::joined_answer;
use harness::*;
use joined_answer::chat;

#[test]
fn f1_10_s3_a_second_look_off_the_offer_leaves_the_first_way() {
    let fixture = fixture("off-the-offer");
    // Offered: "so" kept (3 off BEFORE), or "so" with them (4). Answered: "goes".
    seed_words(
        &fixture.tree,
        "take-a",
        &["and", "so", "the", "network", "goes"],
    );
    let llm = FakeLlm::start(vec![chat("so the network goes", ""), chat("goes", "")]);
    point_at(&llm.url());
    let lines = press(&fixture.tree, &fixture.project);
    assert!(
        lines.contains(&naivepost::joins::unpicked_line(1)),
        "said once: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.ends_with("join 1 of 1: 3 word(s) off BEFORE, 0 off AFTER")),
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
            .any(|line| line.ends_with("join 1 of 1: 3 word(s) off BEFORE, 0 off AFTER")),
        "{again:?}"
    );
}
