//! F1.10 S3's live half over a socket; its own binary because the fixture re-points process-wide env and cwd.

use crate::suite::join_live_harness as harness;

use crate::suite::joined_answer;
use harness::*;
use joined_answer::chat;
use serde_json::Value;

#[test]
fn f1_10_s3_a_live_join_call_carries_the_join_message_to_the_llm() {
    let fixture = fixture("msg");
    let llm = FakeLlm::start(vec![chat("", "")]);
    point_at(&llm.url());
    let lines = press(&fixture.tree, &fixture.project);
    let seen = llm.next_seen();
    assert_eq!(seen.method, "POST", "a chat call is a POST");
    assert_eq!(seen.path, "/v1/chat/completions", "the LLM's chat path");
    assert!(
        seen.body.contains("JOIN 1 of 1."),
        "the join's number went out: {}",
        clip(&seen.body)
    );
    assert!(
        seen.body
            .contains("BEFORE (the end of the take that was interrupted):"),
        "BEFORE labelled as the spec labels it"
    );
    assert!(
        seen.body
            .contains("AFTER (the whole take that follows, up to where the next one starts):"),
        "AFTER labelled as the spec labels it"
    );
    assert!(
        seen.body.contains("WIDE VIEW (this join is at [CUT]")
            && seen.body.contains("CLOSE TO THE CUT:"),
        "the join went out in its three views: {}",
        clip(&seen.body)
    );
    assert!(
        seen.body.contains("Find where AFTER starts again"),
        "the shipped textedit wording rode in the system message"
    );
    let value: serde_json::Value = serde_json::from_str(&seen.body).expect("a JSON body");
    // Both spellings: llama.cpp reads the top-level pair, other servers only `chat_template_kwargs`.
    assert_eq!(
        value.get("enable_thinking").and_then(Value::as_bool),
        Some(true),
        "the top-level thinking flag rode out"
    );
    assert_eq!(
        value
            .pointer("/chat_template_kwargs/enable_thinking")
            .and_then(Value::as_bool),
        Some(true),
        "the template-side thinking flag rode out too"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with(">>> text edit: briefing")),
        "the pass said its brief line: {lines:?}"
    );
    assert!(
        read(&fixture.tree.requests_tsv()).contains("textedit"),
        "the ask left its row in requests.tsv"
    );
}
