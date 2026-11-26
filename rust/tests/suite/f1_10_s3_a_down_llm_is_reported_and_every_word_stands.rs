//! F1.10 S3's live half over a socket: a down LLM is reported and every word stands.

use crate::suite::join_live_harness as harness;

use crate::common::Reply;
use harness::*;

#[test]
fn f1_10_s3_a_down_llm_is_reported_and_every_word_stands() {
    // Held and hanging up unanswered: a released port could go to an answering fake, and the death would then read
    // as "gone away mid-call" and spend §3's ladder.
    let dead = FakeLlm::answering(|_| Reply::hang_up());
    let dead_port = dead.port();
    // `has_answered` is process-wide and keyed by URL, and another scenario may have been answered on this port.
    naivepost::llm_retry_leg::forget_answer_for_test(&format!("http://127.0.0.1:{dead_port}"));
    point_at(&format!("http://127.0.0.1:{dead_port}"));
    let fixture = fixture("down");
    let lines = press(&fixture.tree, &fixture.project);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("llm") && line.contains("not answering")),
        "the failure names the server that is down: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("nothing removed there")),
        "the join ends with nothing removed: {lines:?}"
    );
    // §3 (F6.2): a wire that never answered gets one retry, so two dials for this seam, never a third.
    let rows = read(&fixture.tree.requests_tsv())
        .lines()
        .filter(|line| line.contains("chat"))
        .count();
    assert_eq!(
        rows, 2,
        "§3's short patience is one retry after 2 s: two asks, no ladder, no storm: {rows}"
    );
    let text = read(&fixture.tree.final_txt());
    assert!(
        text.contains("today") && text.contains("now"),
        "a down server takes no words out: {text}"
    );
    assert!(
        fixture.tree.retakes_tsv().exists(),
        "retakes.tsv still written"
    );
}
