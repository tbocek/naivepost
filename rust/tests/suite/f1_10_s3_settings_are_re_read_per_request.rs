//! F1.10 S3's live half over a socket: settings are re-read per request (§02-services #1).

use crate::suite::join_live_harness as harness;

use crate::suite::joined_answer;
use harness::*;
use joined_answer::raw;

#[test]
fn f1_10_s3_settings_are_re_read_per_request() {
    // The first ask is refused on purpose: an applied answer would end the seam, leaving nothing to ask again.
    let fixture = fixture("reread");
    let live = FakeLlm::start(vec![raw("not an answer at all")]);
    point_at(&live.url());
    let first = press(&fixture.tree, &fixture.project);
    let _ = live.next_seen();
    assert!(
        first.iter().any(|line| line.contains("asking once more")),
        "the first ask went out and was refused: {first:?}"
    );
    // Never bound, so a dial is refused at once; a held listener would park the seam for the 10-minute ceiling.
    let dead = crate::common::dead_port();
    // `answered_once` is process-wide and keyed by URL; this half means "the server went away".
    naivepost::llm_retry_leg::forget_answer_for_test(&format!("http://127.0.0.1:{dead}"));
    point_at(&format!("http://127.0.0.1:{dead}"));
    // The refused join was filed for good: without this the second press is answered from the cache.
    let _ = std::fs::remove_dir_all(fixture.root.join("session.naivepost/cache/llm/textedit"));
    let lines = press(&fixture.tree, &fixture.project);
    assert!(
        lines
            .iter()
            .any(|line| line.contains(&dead.to_string()) && line.contains("not answering")),
        "the second ask dialled the address now in the settings: {lines:?}"
    );
}
