//! F3.10 S2 over a socket: a fast rate the model asked for over a captioned clip is REFUSED, per call,
//! and the refusal is said. One scenario per binary -- see `captions_wire_harness.rs`.

use crate::suite::captions_wire_harness as harness;

use crate::common;
use common::three_clips;
use harness::*;
use naivepost::cut_speed_pass::Call;
use naivepost::speeds_ask;
use serde_json::json;

/// Clip 3 carries one caption.
fn captioned() -> Vec<(u32, usize)> {
    vec![(3, 1)]
}

/// Three 20 s clips at their session seconds, one caption on clip 3.
fn captioned_batch() -> naivepost::tools::clips::Clips {
    let mut batch =
        naivepost::tools::clips::Clips::new(&[(1, 0.0, 20.0), (2, 20.0, 20.0), (3, 40.0, 20.0)]);
    batch.add_caption(3, 1.0, 6.0, "a line already on screen");
    batch
}

/// The chat envelope a real server answers a tool conversation with, its `message` carrying the call.
fn tool_answer(clip: u32, rate: f64) -> String {
    json!({
        "choices": [{"message": {"content": null, "tool_calls": [{
            "id": "call_1",
            "type": "function",
            "function": {"name": "set_clip_speed", "arguments": json!({"clip": clip, "rate": rate}).to_string()}
        }]}}]
    })
    .to_string()
}

/// S2: the tool's own sentence answers a `set_clip_speed` over a captioned clip, not a silent drop.
#[test]
fn f3_10_s2_live_speeds_reply_refused_on_a_captioned_clip_is_said() {
    let fixture = fixture("s2-refused");
    // §1 reads only `choices[0].message.tool_calls`, so the call goes in a server's envelope.
    let llm = FakeLlm::start(vec![tool_answer(3, 2.0)]);
    point_at(&llm.url());

    let asked = speeds_ask::ask_named(
        &fixture.tree,
        "Run the dull stretches fast.",
        &three_clips(),
        &captioned(),
        &[],
        1,
        &|| false,
    );
    let seen_reply = llm.next_seen().reply;
    assert!(!asked.failed, "the ask was answered: {:?}", asked.reason);
    // The ask reports what the model asked for: `cut_speed_pass::place` refuses, not a filter on the wire.
    assert_eq!(
        asked.calls,
        vec![Call { clip: 3, rate: 2.0 }],
        "the ask reports the model's own call -- the server answered {seen_reply}"
    );

    let batch = captioned_batch();
    let reply = naivepost::cut_speed_pass::place(&batch, &asked.calls);
    assert!(
        reply.fault.is_none(),
        "a per-call refusal does not cost the round: {:?}",
        reply.fault
    );
    assert!(
        reply.effects.is_empty(),
        "nothing lands over a captioned clip, got {:?}",
        reply.effects
    );
    let said: Vec<String> = reply
        .answers
        .iter()
        .filter_map(|answer| match answer {
            naivepost::cut_speed_pass::Answer::Refused(reason) => Some(reason.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(said.len(), 1, "one refusal, said aloud: {said:?}");
    assert!(
        said[0].contains("cannot be sped up"),
        "the tool names the rule it refused: {said:?}"
    );
    assert!(
        said[0].contains("clip 3"),
        "and names the clip it refused: {said:?}"
    );
}
