//! §09-llm-and-tools#1-request-contract S4, the body half: every chat door whose body builds without a socket
//! asks for a stream (the dial-only doors: `sec_09_llm_and_tools_1_stream_effects.rs`).

/// Read back, not string-matched, so a reordered or prettified body still answers.
fn stream_of(body: &str) -> serde_json::Value {
    serde_json::from_str::<serde_json::Value>(body).expect("the body is JSON")["stream"].clone()
}

#[test]
fn sec_09_llm_and_tools_1_request_contract_s4_every_live_chat_ask_asks_for_a_stream() {
    const MODEL: &str = "stream-model";
    // The upload text builds its body inside its dial: checked over the fake in `tool_protocol_f6_1_wire.rs`.
    use naivepost::clip_pass_ask::{conversation_body, offered_with, two_messages};
    use naivepost::tools::Tool;
    let clip_pass = |step: &str, tool: Tool| {
        conversation_body(
            step,
            MODEL,
            &two_messages("system", "user"),
            Some(&offered_with(tool)),
        )
        .expect("a clip pass body")
    };
    let doors: Vec<(&str, String)> = vec![
        (
            "effects",
            clip_pass(naivepost::effects_ask::STEP, Tool::AddEffect),
        ),
        (
            "speeds",
            clip_pass(naivepost::speeds_ask::STEP, Tool::SetClipSpeed),
        ),
        (
            "translate",
            naivepost::produce_translate_ask::body(MODEL, "system", "1. line")
                .expect("a translate body"),
        ),
    ];
    for (door, body) in &doors {
        assert_eq!(
            stream_of(body),
            serde_json::json!(true),
            "{door}: §4 says every chat call is streamed"
        );
    }
    let joined = naivepost::join_ask::body_for_test(&["one".to_string(), "two".to_string()]);
    assert_eq!(
        stream_of(&joined),
        serde_json::json!(true),
        "the join asks streamed: {joined}"
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&joined).expect("a join body")["model"],
        serde_json::json!("test-model"),
        "its model is its own"
    );
}
