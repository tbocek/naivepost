//! F3.9 / §09 §2 S4: a captions batch that runs out of rounds keeps the captions it placed. 11-news (2026-11-21): the
//! model wrote one caption a round, never called `finish`, and the whole second batch was thrown away as "still
//! calling tools after 8 rounds -- no answer from it", logged twice, once as "captions: !!! captions: …".

#![allow(dead_code)]

#[allow(clippy::duplicate_mod)]
#[path = "captions_wire_harness.rs"]
mod harness;

use harness::*;
use naivepost::captions_ask;
use serde_json::json;

#[test]
fn f3_9_a_batch_out_of_rounds_keeps_its_captions() {
    let fixture = fixture("out-of-rounds");
    // Every round: one caption, no `finish`.
    let rounds: Vec<String> = (0..12)
        .map(|k| {
            calls_json(&[(
                "add_caption",
                json!({"clip": 1, "start": f64::from(k), "end": f64::from(k) + 0.9, "text": format!("line {k}")}),
            )])
        })
        .collect();
    let llm = FakeLlm::start(rounds);
    point_at(&llm.url());
    let clips: Vec<(u32, f64)> = vec![(1, 30.0)];
    let asked = captions_ask::ask(
        &fixture.tree,
        "Caption every sentence.",
        &clips,
        &[],
        1,
        &|| false,
    );
    assert!(
        !asked.failed,
        "the captions placed before the rounds ran out stand: {:?}",
        asked.reason
    );
    assert!(
        asked.calls.len() >= 8,
        "one a round, every round's kept: {}",
        asked.calls.len()
    );
}
