//! §04 F1.10 / §09 §2 S8: the first join no answer reached ends the asking: the joins after it stay as recorded, are
//! not dialled, and are asked on the next run. First rewrite: every later join dialled the same dead server again.

#![allow(dead_code)]

#[allow(clippy::duplicate_mod)]
#[path = "join_live_harness.rs"]
mod harness;

use harness::*;

#[test]
fn f1_10_s3_a_dead_server_is_asked_one_join_only() {
    let mut fixture = fixture("gone");
    // A third take, so there are two joins to ask about.
    seed_words(
        &fixture.tree,
        "take-c",
        &["the", "network", "went", "live", "then"],
    );
    fixture.project.sources.push(naivepost::project::Source {
        path: "project:sources/take-c.mkv".into(),
        footage: true,
        ..Default::default()
    });
    let dead = FakeLlm::dead_listener()
        .local_addr()
        .expect("a port")
        .port();
    naivepost::llm_retry_leg::forget_answer_for_test(&format!("http://127.0.0.1:{dead}"));
    point_at(&format!("http://127.0.0.1:{dead}"));
    let lines = press(&fixture.tree, &fixture.project);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("join 1") && line.contains("not answering")),
        "join 1 was asked, and the server's fault named: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("no answer reached join 1") && line.contains("joins 2 to 2")),
        "the joins left are said to wait for the next run: {lines:?}"
    );
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("join 2") && line.contains("not answering")),
        "join 2 was never dialled: {lines:?}"
    );
}
