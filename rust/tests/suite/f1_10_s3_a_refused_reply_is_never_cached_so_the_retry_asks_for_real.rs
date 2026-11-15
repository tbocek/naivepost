//! F1.10 S3's live half over a socket, one scenario per binary.
//!
//! `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and the working directory are process-wide, so a
//! fixture that re-points them cannot share a test binary with another: the shared env would
//! make the second pass read the first one's settings and project folder. One binary each,
//! sharing the harness in `tests/suite/join_live_harness.rs`.
#![allow(dead_code)]

#[allow(clippy::duplicate_mod)]
#[path = "join_live_harness.rs"]
mod harness;

use harness::*;
use crate::suite::joined_answer;
use joined_answer::chat;

#[test]
fn f1_10_s3_a_refused_reply_is_never_cached_so_the_retry_asks_for_real() {
    // "network goes" is not how BEFORE ends, so this reply is refused. Served over the wire to every ask,
    // because a retry must not be answered out of the slot the first refusal was refused from.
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
    // Refused on every try, the join is filed as "nothing removed" under its own input (`join_ask::keep_for_good`):
    // the refused WORDS are never what comes back, and the next run asks nothing about a join nothing changed.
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
