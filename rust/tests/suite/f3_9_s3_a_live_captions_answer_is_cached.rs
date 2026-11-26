//! F3.9 over a socket: a reply that was read is kept, and the next identical ask is answered from that slot with no
//! wire and no second `requests.tsv` row. One scenario per binary.

use crate::suite::captions_wire_harness as harness;

use harness::*;
use naivepost::captions_ask;
use naivepost::requests;

/// The cache folder this step writes into, keyed on the exact request (§09 §4: a changed prompt misses).
fn cache_dir(fixture: &Fixture) -> std::path::PathBuf {
    fixture.root.join("session.naivepost/cache/llm/captions")
}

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
fn f3_9_s3_a_live_captions_answer_is_cached_so_the_next_identical_ask_opens_no_socket() {
    let fixture = fixture("cached");
    let clips = vec![(1u32, 10.0), (2u32, 10.0)];
    let answer = add_captions_json(&[(1, 0.5, 3.5, "The network is live")]);
    // One scripted reply, so the row count is what proves the second ask did not reach the server.
    let llm = FakeLlm::start(vec![answer.clone()]);
    point_at(&llm.url());

    let first = captions_ask::ask(
        &fixture.tree,
        "Caption every spoken line.",
        &clips,
        &[],
        0,
        &|| false,
    );
    assert!(!first.failed, "the ask was answered: {:?}", first.reason);
    assert_eq!(
        first.calls.len(),
        1,
        "one caption came back over the socket"
    );
    assert_eq!(
        first.calls[0].clip, 1,
        "and it was clip 1's, as the wire said"
    );
    let _ = llm.next_seen();
    assert!(
        kept(&fixture, "The network is live"),
        "a readable answer is kept"
    );
    // The slot holds the answering round's envelope carrying `add_caption`, not the tool answer's prose.
    assert!(
        kept(&fixture, "add_caption"),
        "the call is what got cached: {:?}",
        cache_dir(&fixture)
    );

    // Same settings, prompt and attempt: the slot answers; §09 §10 logs one `cache` line and no second wire line.
    let second = captions_ask::ask(
        &fixture.tree,
        "Caption every spoken line.",
        &clips,
        &[],
        0,
        &|| false,
    );
    assert!(
        !second.failed,
        "the cached answer is a whole answer: {:?}",
        second.reason
    );
    assert_eq!(
        second.calls, first.calls,
        "the cache handed back the same answer, word for word"
    );
    let rows = requests::read(&fixture.tree).expect("requests.tsv reads back");
    let wire = rows
        .iter()
        .filter(|row| row.outcome != requests::Outcome::Cache)
        .count();
    let hits = rows
        .iter()
        .filter(|row| row.outcome == requests::Outcome::Cache)
        .count();
    assert_eq!(
        wire, 1,
        "the identical ask dialled nobody, so the wire count did not grow: {rows:?}"
    );
    assert_eq!(
        hits, 1,
        "§10: the cache hit is a line of its own, marked as such: {rows:?}"
    );
    let hit = rows
        .iter()
        .find(|row| row.outcome == requests::Outcome::Cache)
        .expect("the cache row");
    assert_eq!(hit.on_wire_s, None, "a hit never was on the wire");
}
