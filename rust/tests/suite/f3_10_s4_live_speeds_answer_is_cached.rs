//! F3.10 S4 over a socket: a speed answer that was read is kept, the next identical ask is answered from that slot
//! with no wire and no second `requests.tsv` row, and the next round is not. One scenario per binary.

use crate::suite::captions_wire_harness as harness;

use crate::common;
use common::three_clips;
use harness::*;
use naivepost::cut_speed_pass::Call;
use naivepost::requests;
use naivepost::speeds_ask;

/// The User Context every ask here uses, so the cache key the test names is the one the program computed.
const CTX: &str = "Speed the dull parts.";
const MODEL: &str = "captions-model";
const ATTEMPT: u32 = 1;

fn captioned() -> Vec<(u32, usize)> {
    vec![(3, 1)]
}

/// Where `ask` keeps the answer it just got: its own key, under its own step folder (§6, §F3.10 S4).
fn slot(fixture: &Fixture) -> std::path::PathBuf {
    speeds_ask::cache_file_for_test(
        &fixture.tree,
        CTX,
        &three_clips(),
        &captioned(),
        MODEL,
        ATTEMPT,
    )
}

/// A second identical ask is answered from its slot: the socket stays shut and `requests.tsv` gains no row.
#[test]
fn f3_10_s4_live_speeds_answer_is_cached_so_the_next_identical_ask_opens_no_socket() {
    let fixture = fixture("s4-cached");
    // One scripted reply, so the proof an ask did not go out is that the fake never saw it.
    let llm = FakeLlm::start(vec![set_speeds_json(&[(2, 3.0)])]);
    point_at(&llm.url());

    let first = speeds_ask::ask_named(
        &fixture.tree,
        CTX,
        &three_clips(),
        &captioned(),
        &[],
        ATTEMPT,
        &|| false,
    );
    assert_eq!(
        first.calls,
        vec![Call { clip: 2, rate: 3.0 }],
        "the ask went out and was answered"
    );
    let seen = llm.next_seen();
    assert_eq!(seen.method, "POST", "a chat call is a POST");
    assert_eq!(seen.path, "/v1/chat/completions", "on the LLM's chat path");

    // §6 keeps what the pass read: the answering round's envelope carrying `set_clip_speed`, in the slot its key names.
    let kept =
        std::fs::read_to_string(slot(&fixture)).expect("the answer was cached under its own key");
    assert!(
        kept.contains("set_clip_speed"),
        "the slot holds the call that answered: {kept}"
    );

    // Same settings, prompt and round: the slot answers with no wire row; §09 §10 still logs the hit as `cache`.
    let second = speeds_ask::ask_named(
        &fixture.tree,
        CTX,
        &three_clips(),
        &captioned(),
        &[],
        ATTEMPT,
        &|| false,
    );
    assert_eq!(
        second.calls, first.calls,
        "the cached answer is the same rate"
    );
    let rows = requests::read(&fixture.tree).expect("requests.tsv reads back");
    let wire = |rows: &[requests::Request]| {
        rows.iter()
            .filter(|row| row.job == "speed" && row.outcome != requests::Outcome::Cache)
            .count()
    };
    let hits = |rows: &[requests::Request]| {
        rows.iter()
            .filter(|row| row.job == "speed" && row.outcome == requests::Outcome::Cache)
            .count()
    };
    assert_eq!(wire(&rows), 1, "the identical ask dialled nobody: {rows:?}");
    assert_eq!(
        hits(&rows),
        1,
        "§10: the cache hit wrote its own line: {rows:?}"
    );

    // A different round keys elsewhere and dials again: it must not be served the reply just refused.
    let retry = speeds_ask::ask_named(
        &fixture.tree,
        CTX,
        &three_clips(),
        &captioned(),
        &[],
        2,
        &|| false,
    );
    assert_eq!(
        retry.calls, first.calls,
        "the retry is answered afresh (the fake repeats; the socket proves it)"
    );
    let rows_after_retry = requests::read(&fixture.tree).expect("requests.tsv reads back");
    assert_eq!(
        wire(&rows_after_retry),
        2,
        "the retry really dialled: one wire row per request\n{rows_after_retry:?}"
    );
    assert_eq!(
        hits(&rows_after_retry),
        1,
        "and the retry wrote no cache line of its own\n{rows_after_retry:?}"
    );
    assert_ne!(
        slot(&fixture),
        speeds_ask::cache_file_for_test(&fixture.tree, CTX, &three_clips(), &captioned(), MODEL, 2),
        "and the two rounds really do keep separate slots"
    );
}
