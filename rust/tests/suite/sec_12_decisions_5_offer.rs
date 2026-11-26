//! §12-decisions#5: every job names its read tools as well as its write tools — the §3.7 speed pass's `tools`
//! array read off the request body a fake LLM received. One scenario per binary: XDG_* and cwd are process-wide.

use crate::suite::captions_wire_harness as harness;

use crate::common::three_clips;
use harness::*;
use naivepost::speeds_ask;
use serde_json::Value;

fn offered_names(body: &str) -> Vec<String> {
    let value: Value = serde_json::from_str(body).expect("the chat body is JSON");
    let tools = value
        .get("tools")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("the request carried no tools array: {body}"));
    tools
        .iter()
        .map(|tool| {
            tool.pointer("/function/name")
                .and_then(Value::as_str)
                .unwrap_or("<unnamed>")
                .to_string()
        })
        .collect()
}

/// s1: §3.7's read `get_frames` sits beside the pass's own write tool `set_clip_speed`.
#[test]
fn sec_12_decisions_5_gaps_this_audit_closed_s1_the_offer_names_the_read_tools() {
    let fixture = fixture("s1-speeds");
    // An empty answer is a `finish` call and nothing else (`{"speeds": []}` would spend an ask-again).
    let llm = FakeLlm::start(vec![finish_json()]);
    point_at(&llm.url());
    let asked = speeds_ask::ask_named(
        &fixture.tree,
        "Run the dull stretches fast.",
        &three_clips(),
        &[],
        &[],
        1,
        &|| false,
    );
    assert!(!asked.failed, "the ask was answered: {:?}", asked.reason);
    let names = offered_names(&llm.next_seen().body);
    assert!(
        names.iter().any(|name| name == "get_frames"),
        "the speed pass offered {names:?}, which does not name §3.7's read tool get_frames"
    );
    assert!(
        names.iter().any(|name| name == "set_clip_speed"),
        "the speed pass offered {names:?}, which does not name its own write tool"
    );
}
