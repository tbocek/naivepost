//! F1.10's second look over a socket, one scenario per binary (the harness re-points process-wide env).
//!
//! The first answer takes the later saying out of AFTER ("the network goes", said already as "the network is" inside
//! BEFORE); the join is asked once more with the reason, the second answer lands, and it is filed marked as a second
//! look, so the next run applies it without asking anything.
#![allow(dead_code)]

#[allow(clippy::duplicate_mod)]
#[path = "join_live_harness.rs"]
mod harness;

use crate::suite::joined_answer;
use harness::*;
use joined_answer::chat;

#[test]
fn f1_10_s3_a_second_look_lands_and_is_filed() {
    let fixture = fixture("second-look");
    let llm = FakeLlm::start(vec![
        chat("", "the network goes"),
        chat("the network is live today", ""),
    ]);
    point_at(&llm.url());
    let lines = press(&fixture.tree, &fixture.project);
    let first = llm.next_seen();
    let second = llm.next_seen();
    assert!(
        !first.body.contains("previous answer"),
        "the first ask carries no reason"
    );
    let reason = naivepost::joins::later_saying_head("the network goes", "the network is");
    let escaped = serde_json::to_string(&reason).expect("a string");
    assert!(
        second.body.contains(&escaped[1..escaped.len() - 1]),
        "the second ask is told why: {}",
        clip(&second.body)
    );
    assert_eq!(llm.drained(), 0, "two asks, no third");
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with(">>> text edit: join 1: asking once more -- it removed")),
        "the second look is said once: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.ends_with("join 1 of 1: 5 word(s) off BEFORE, 0 off AFTER")),
        "the second answer lands: the earlier saying goes, AFTER stays whole: {lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.starts_with("!!!")),
        "nothing refused: {lines:?}"
    );

    // Filed marked: the next run applies it from the cache and asks nothing.
    let filed: Vec<String> = std::fs::read_dir(fixture.tree.dir().join("cache/llm/textedit"))
        .expect("the join's answer is filed")
        .filter_map(|entry| std::fs::read_to_string(entry.ok()?.path()).ok())
        .collect();
    assert!(
        filed
            .iter()
            .any(|reply| naivepost::joins::looked_again(reply)),
        "{filed:?}"
    );
    let quiet = FakeLlm::start(vec![chat("", "")]);
    point_at(&quiet.url());
    let again = press(&fixture.tree, &fixture.project);
    assert_eq!(quiet.drained(), 0, "the second run asks nothing: {again:?}");
    assert!(
        again
            .iter()
            .any(|line| line.ends_with("join 1 of 1: 5 word(s) off BEFORE, 0 off AFTER")),
        "{again:?}"
    );
}
