//! §09-llm-and-tools#1-request-contract — what is sent to a chat server and what comes back (`llm_request`).
//! §1's four bullets are read as S1..S4; constants are cited by their `machine.` ids (§10 gives them no `P.` row).

use serde_json::json;

use naivepost::checks;
use naivepost::degraded;
use naivepost::exchanges::{Message, Mode, Part};
use naivepost::llm_request as llm;
use naivepost::roles::Job;
use naivepost::tools;

fn message(role: &str, parts: Vec<Part>) -> Message {
    Message {
        role: role.to_string(),
        parts,
    }
}

/// The whole body of one call, with nothing offered and no stream.
fn body(mode: Mode) -> serde_json::Value {
    llm::body("contract", "qwen3", &[], mode, None, false).expect("a model is set")
}

#[test]
fn sec_09_llm_and_tools_1_request_contract_s2_mode_and_sampling() {
    let thinking = body(Mode::Thinking);
    let execute = body(Mode::Execute);

    // machine.thinkingTemperature / machine.thinkingMaxTokens: reasoning gets full temperature and room.
    assert_eq!(
        thinking["temperature"],
        json!(1.0),
        "machine.thinkingTemperature"
    );
    assert_eq!(
        thinking["max_tokens"],
        json!(65536),
        "machine.thinkingMaxTokens"
    );
    assert_eq!(thinking["enable_thinking"], json!(true));
    // machine.executeTemperature / machine.executeMaxTokens: an executing call wants to be dull about it.
    assert_eq!(
        execute["temperature"],
        json!(0.6),
        "machine.executeTemperature"
    );
    assert_eq!(
        execute["max_tokens"],
        json!(8192),
        "machine.executeMaxTokens"
    );
    assert_eq!(execute["enable_thinking"], json!(false));

    for (label, sent) in [("thinking", &thinking), ("execute", &execute)] {
        assert_eq!(sent["top_p"], json!(0.95), "{label}: machine.topP");
        assert_eq!(sent["top_k"], json!(20), "{label}: machine.topK");
        assert_eq!(sent["min_p"], json!(0.0), "{label}: machine.minP");
        assert_eq!(
            sent["presence_penalty"],
            json!(0.0),
            "{label}: machine.presencePenalty"
        );
        assert_eq!(sent["model"], json!("qwen3"), "{label}");
        // The switch twice, and both copies agree: llama.cpp reads one place, other servers the other.
        assert_eq!(sent["preserve_thinking"], json!(true), "{label}");
        let kwargs = &sent["chat_template_kwargs"];
        assert_eq!(
            kwargs["enable_thinking"], sent["enable_thinking"],
            "{label}: the two copies differ"
        );
        assert_eq!(kwargs["preserve_thinking"], json!(true), "{label}");
    }

    assert_eq!(
        naivepost::prompts::mode_of("cut"),
        Mode::Thinking,
        "a job that reasons"
    );
    assert_eq!(
        naivepost::prompts::mode_of("fix"),
        Mode::Execute,
        "a job that fills in arguments"
    );
    assert_eq!(
        body(naivepost::prompts::mode_of("cut"))["enable_thinking"],
        json!(true)
    );
    assert!(
        !tools::offered(Job::ModelCut).is_empty(),
        "a web-tools job offers tools"
    );
}

#[test]
fn sec_09_llm_and_tools_1_request_contract_s2_messages_tools_stream() {
    // The picture travels as an `image_url` data URL, so the exchange page shows exactly what the model saw.
    let url = llm::data_url(&checks::red_square_png(), "image/png");
    assert!(url.starts_with("data:image/png;base64,"), "{}", &url[..24]);
    assert_eq!(
        url,
        checks::vision_probe_url(),
        "the probe and a real frame are one dialect"
    );
    let parts = llm::message_parts(&[Part::Text("look".into()), Part::Image(url.clone())]);
    assert_eq!(parts[0], json!({ "type": "text", "text": "look" }));
    assert_eq!(parts[1]["image_url"]["url"], json!(url));

    let messages = vec![message(
        "user",
        vec![Part::Text("look".into()), Part::Image(url)],
    )];
    let sent = llm::body("contract", "qwen3", &messages, Mode::Execute, None, false)
        .expect("a model is set");
    assert_eq!(sent["messages"].as_array().expect("an array").len(), 1);
    let content = &sent["messages"][0]["content"];
    assert_eq!(content.as_array().expect("parts").len(), 2);
    assert_eq!(content[0]["type"], json!("text"));
    assert!(content[1]["image_url"]["url"]
        .as_str()
        .expect("a url")
        .contains(";base64,"));

    // `tools` is omitted, not emptied, when nothing is offered: some servers read an empty array as no tools.
    let empty_offer: Vec<tools::Tool> = vec![];
    assert!(
        body(Mode::Execute).get("tools").is_none(),
        "None offers no key"
    );
    assert!(llm::body(
        "contract",
        "qwen3",
        &[],
        Mode::Execute,
        Some(&empty_offer),
        false
    )
    .expect("ok")
    .get("tools")
    .is_none());
    let offered = tools::offered(Job::ModelCut);
    let with = llm::body(
        "contract",
        "qwen3",
        &[],
        Mode::Execute,
        Some(&offered),
        false,
    )
    .expect("ok");
    let list = with["tools"].as_array().expect("a tools array");
    assert_eq!(list.len(), offered.len());
    assert_eq!(list[0]["function"]["name"], json!(offered[0].name()));

    // §2 S1: web tools go out with their descriptions; a tool with none goes out name and arguments only.
    let web = [
        naivepost::tools::Tool::WebSearch,
        naivepost::tools::Tool::WebRead,
        naivepost::tools::Tool::Finish,
    ];
    let sent = llm::body("contract", "qwen3", &[], Mode::Execute, Some(&web), false).expect("ok");
    assert_eq!(
        sent["tools"][0]["function"]["description"],
        json!(naivepost::web_tools::WEB_SEARCH_DESCRIPTION)
    );
    assert_eq!(
        sent["tools"][1]["function"]["description"],
        json!(naivepost::web_tools::WEB_READ_DESCRIPTION)
    );
    assert!(sent["tools"][2]["function"].get("description").is_none());
    assert!(sent["tools"][0]["function"]["parameters"]["properties"]["narrow"].is_object());

    // `stream` true when the caller streams; absent otherwise (absent is false to every server in §1's table).
    let streamed = llm::body("contract", "qwen3", &[], Mode::Execute, None, true).expect("ok");
    assert_eq!(streamed["stream"], json!(true));
    assert!(
        body(Mode::Execute).get("stream").is_none(),
        "not streaming sends no key at all"
    );

    // The model id is checked where the body is built, so no call site can forget it.
    assert_eq!(
        llm::body("contract", "", &[], Mode::Execute, None, false).unwrap_err(),
        llm::NO_MODEL
    );
}

#[test]
fn sec_09_llm_and_tools_1_request_contract_s3_parse_reply() {
    let reply = json!({
        "choices": [{
            "message": {
                "content": "cut at 12",
                "reasoning_content": "let me think about this for a long time, because reasoning is verbose",
                "tool_calls": [{ "function": { "name": "get_lines", "arguments": "{\"from\":1}" } }]
            },
            "finish_reason": "stop"
        }]
    });
    let parsed = llm::parse_reply(&reply);
    assert_eq!(parsed.finish_reason, "stop");
    assert_eq!(parsed.tool_calls.len(), 1);
    assert_eq!(parsed.tool_calls[0].name, "get_lines");
    assert_eq!(parsed.tool_calls[0].args, "{\"from\":1}");

    // Reasoning is never returned as the answer, even when it dwarfs the content.
    assert_eq!(parsed.answer(), "cut at 12");
    assert!(parsed.reasoning.len() > parsed.content.len() * 3);
    assert!(
        parsed.reasoning.starts_with("let me think"),
        "kept, just not as the answer"
    );

    let truncated = json!({ "choices": [{ "message": { "content": "half an" }, "finish_reason": degraded::FINISH_LENGTH }] });
    assert_eq!(llm::parse_reply(&truncated).finish_reason, "length");
    assert!(llm::parse_reply(&truncated).cut_off());
    assert!(!parsed.cut_off());

    // Malformed or empty answers read as empty rather than panicking.
    let empty = llm::parse_reply(&json!({ "choices": [] }));
    assert_eq!(empty.answer(), "");
    assert_eq!(empty.tool_calls.len(), 0);
    let nulls = llm::parse_reply(
        &json!({ "choices": [{ "message": { "content": null, "tool_calls": null } }] }),
    );
    assert_eq!(nulls.answer(), "");
    assert_eq!(
        llm::parse_reply(&json!({})).answer(),
        "",
        "an empty object answers nothing"
    );

    // A finish reason at the top level still arrives, since servers put it in either place.
    let top = llm::parse_reply(
        &json!({ "choices": [{ "message": { "content": "x" } }], "finish_reason": "length" }),
    );
    assert_eq!(top.finish_reason, "length");
    assert!(top.cut_off());
}

#[test]
fn sec_09_llm_and_tools_1_request_contract_s3_streaming() {
    // Streaming only when the response is text/event-stream — a prefix match, because a server may append a charset.
    assert!(llm::is_event_stream("text/event-stream"));
    assert!(llm::is_event_stream("text/event-stream; charset=utf-8"));
    assert!(!llm::is_event_stream("application/json"));

    let text = llm::from_events(&[
        "data: {\"choices\":[{\"delta\":{\"content\":\"cut \"}}]}",
        ": keep-alive",
        "data: {\"choices\":[{\"delta\":{\"content\":\"at 12\",\"reasoning_content\":\"hmm \"}}]}",
        "not a data line at all",
        "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"long\"}}]}",
        "data: [DONE]",
    ]);
    assert_eq!(text.reply.answer(), "cut at 12");
    assert_eq!(text.reply.reasoning, "hmm long");

    // A tool call is split across chunks: the index picks the entry, the name arrives once, arguments append.
    let calls = llm::from_events(&[
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"a\",\"function\":{\"name\":\"get_lines\",\"arguments\":\"{\\\"from\\\"\"}}]}}]}",
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":1,\"function\":{\"name\":\"finish\",\"arguments\":\"{}\"}}]}}]}",
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\":3}\"}}]}}]}",
        "data: [DONE]",
    ]);
    assert_eq!(
        calls.reply.tool_calls.len(),
        2,
        "reassembled by index, not one merged call"
    );
    assert_eq!(calls.reply.tool_calls[0].name, "get_lines");
    assert_eq!(
        calls.reply.tool_calls[0].args, "{\"from\":3}",
        "the pieces joined in arrival order"
    );
    assert_eq!(calls.reply.tool_calls[1].name, "finish");
    assert_eq!(calls.reply.tool_calls[1].args, "{}");

    // EOF without [DONE] keeps what arrived: the partial is the answer, not a failure.
    let cut = llm::from_events(&[
        "data: {\"choices\":[{\"delta\":{\"content\":\"the first half of an \"}}]}",
    ]);
    assert_eq!(
        cut.reply.answer(),
        "the first half of an ",
        "EOF keeps what arrived"
    );

    // A chunk carrying only a finish reason still says why the stream ended.
    let reason = llm::from_events(&[
        "data: {\"choices\":[{\"delta\":{\"content\":\"half an\"}}]}",
        "data: {\"choices\":[{\"finish_reason\":\"length\",\"delta\":{}}]}",
    ]);
    assert_eq!(reason.reply.answer(), "half an");
    assert_eq!(reason.reply.finish_reason, degraded::FINISH_LENGTH);
    assert!(reason.reply.cut_off());

    let none = llm::from_events(&[]);
    assert_eq!(none.reply.answer(), "");
}
