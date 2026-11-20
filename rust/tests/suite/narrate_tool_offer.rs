//! §3.8: what the narration offers the model. Its `get_lines` reads around a clip, so the schema the model's
//! grammar is built from must carry `clip`; the other jobs keep the shared `from`/`to` read.

use naivepost::exchanges::Mode;
use naivepost::llm_request as llm;
use naivepost::narrate_live;
use naivepost::tools::Tool;
use serde_json::json;

#[test]
fn the_narrations_get_lines_asks_for_its_clip() {
    let offered = narrate_live::offered_tools();
    let mut body = llm::body(
        "narrate",
        "qwen3",
        &[],
        Mode::Execute,
        Some(&offered),
        false,
    )
    .expect("a body");
    narrate_live::with_clip_on_get_lines(&mut body);
    let tools = body["tools"].as_array().expect("tools");
    let lines = tools
        .iter()
        .find(|tool| tool["function"]["name"] == "get_lines")
        .expect("get_lines is offered");
    assert_eq!(
        lines["function"]["parameters"]["required"],
        json!(["clip", "from", "to"])
    );
    assert_eq!(
        lines["function"]["parameters"]["properties"]["clip"]["type"],
        "integer"
    );
    // Nothing else is touched.
    let finish = tools
        .iter()
        .find(|tool| tool["function"]["name"] == "finish")
        .expect("finish");
    assert_eq!(finish["function"]["parameters"], Tool::Finish.parameters());
}

#[test]
fn other_jobs_keep_the_shared_read() {
    assert_eq!(
        Tool::GetLines.parameters()["required"],
        json!(["from", "to"])
    );
}

#[test]
fn a_body_without_tools_is_left_alone() {
    let mut body = llm::body("narrate", "qwen3", &[], Mode::Execute, None, false).expect("a body");
    let before = body.clone();
    narrate_live::with_clip_on_get_lines(&mut body);
    assert_eq!(body, before);
}
