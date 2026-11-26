//! F1.10 S3 over a socket: a refused reply is never cached, so the retry asks the server again.

use crate::suite::join_live_harness as harness;

use crate::suite::joined_answer;
use harness::*;
use joined_answer::chat;

#[test]
fn f1_10_s3_a_refused_reply_is_never_cached_so_the_retry_asks_for_real() {
    // Refused ("network goes" is not how BEFORE ends) and served to every ask, so a retry must reach the wire.
    let refused = chat("network goes", "");
    let fixture = fixture("nocache");
    let llm = FakeLlm::start(vec![refused]);
    point_at(&llm.url());
    let _ = press(&fixture.tree, &fixture.project);
    let arrived = 1 + llm.drained();
    assert!(
        arrived >= 2,
        "the refused reply was not served back from cache: {arrived} request(s) arrived"
    );
    let cache = fixture.root.join("session.naivepost/cache/llm/textedit");
    let stored = std::fs::read_dir(&cache).map(|d| d.count()).unwrap_or(0);
    // Refused on every try: filed as "nothing removed" under its own input, never as the refused words.
    assert_eq!(
        stored, 1,
        "the give-up is filed once, under the join's input"
    );
    let lines = press(&fixture.tree, &fixture.project);
    assert_eq!(
        llm.drained(),
        0,
        "the same join asks nothing on the next run: {lines:?}"
    );
}
