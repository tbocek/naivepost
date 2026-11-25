//! F3.9 S4/S6 over a socket: a reply that could not be read is never cached, so the retry goes to the wire. One
//! scenario per binary.

use crate::suite::captions_wire_harness as harness;

use harness::*;
use naivepost::captions_ask;

/// The cache folder this step writes into, keyed on the exact request (§09 §4: a changed prompt misses).
fn cache_dir(fixture: &Fixture) -> std::path::PathBuf {
    fixture.root.join("session.naivepost/cache/llm/captions")
}

/// Walked: the claim is about this scenario's answer, not how many slots the folder holds.
fn kept(fixture: &Fixture, needle: &str) -> bool {
    let mut stack = vec![cache_dir(fixture)];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if std::fs::read_to_string(&path).is_ok_and(|text| text.contains(needle)) {
                return true;
            }
        }
    }
    false
}

#[test]
fn f3_9_s4_a_live_unreadable_captions_reply_is_never_cached_so_the_retry_asks_for_real() {
    let fixture = fixture("unreadable");
    let clips = vec![(1u32, 10.0), (2u32, 10.0)];
    // A JSON document, not a call: unreadable for this pass, and the same for every ask.
    let junk = envelope_of("{\"not\":\"the captions shape\"}");
    let llm = FakeLlm::start(vec![junk.clone(), junk]);
    point_at(&llm.url());

    let first = captions_ask::ask(
        &fixture.tree,
        "Caption every spoken line.",
        &clips,
        &[],
        0,
        &|| false,
    );
    assert!(
        first.failed,
        "an unreadable answer is a failure, not an empty request"
    );
    assert_eq!(
        first.reason,
        naivepost::clip_rules_tools_leg::no_calls_reason("captions", "add_caption"),
        "the reason names the step and the call the model never made"
    );
    // A `{}` with no `clips` list is unreadable, not an empty answer; only the cache reader still parses one.
    assert!(
        captions_ask::parse_captions("{\"not\":\"the captions shape\"}").is_err(),
        "a document with no \"clips\" list is still not a whole answer"
    );
    let first_ask = llm.next_seen();
    assert_eq!(first_ask.method, "POST", "the ask really went out");
    assert!(
        !kept(&fixture, "captions shape"),
        "an unreadable answer leaves nothing in the cache"
    );

    // The retry: same junk, and it must be READ live again rather than replayed from the failed slot.
    let second = captions_ask::ask(
        &fixture.tree,
        "Caption every spoken line.",
        &clips,
        &[],
        1,
        &|| false,
    );
    assert!(
        second.failed,
        "the retry was refused too, as it must have been read live"
    );
    assert_eq!(
        second.reason,
        naivepost::clip_rules_tools_leg::no_calls_reason("captions", "add_caption"),
        "and by the same rule: {}",
        second.reason
    );
    let retry = llm.next_seen();
    assert_eq!(
        retry.method, "POST",
        "the retry went out over the wire rather than being replayed from the failed slot"
    );
    assert!(
        !kept(&fixture, "captions shape"),
        "still nothing cached from two refused answers"
    );
    // §09 §10 counts requests: each ask costs two here, the ask and the one content-repair round.
    let rows = read(&fixture.tree.requests_tsv());
    let data_rows = rows
        .lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .count();
    assert_eq!(data_rows, 4, "two asks, each with its repair round: {rows}");
}
