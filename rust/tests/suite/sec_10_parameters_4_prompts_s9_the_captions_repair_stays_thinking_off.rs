//! F3.9 §3's repair over a socket: what a repaired captions ask sends. One scenario per binary
//! (`XDG_CONFIG_HOME`/cwd are process-wide), so this lives beside — not inside — the plain ask check.

use crate::suite::captions_wire_harness as harness;

use harness::*;

use naivepost::captions_ask;

/// §3's repair of an all-reasoning captions answer goes out thinking-off, like the first ask (§4).
#[test]
fn sec_10_parameters_4_prompts_s9_the_captions_repair_stays_thinking_off() {
    unsafe { std::env::set_var("NAIVEPOST_RETRY_SCALE", "1000") };
    let fixture = fixture("repair_off");
    let (clips, words) = two_clips_with_words();
    // §3's `noAnswer` (reasoning, no content), then a real CAPTIONS document: exactly one repair goes out.
    let llm = FakeLlm::start(vec![
        "{\"choices\":[{\"message\":{\"reasoning_content\":\"Let me weigh every line.\",\"content\":\"\"}}]}".to_string(),
        add_captions_json(&[(1, 0.4, 1.6, "the network")]),
    ]);
    point_at(&llm.url());

    let asked = captions_ask::ask(
        &fixture.tree,
        "Caption every spoken line.",
        &clips,
        &words,
        2,
        &|| false,
    );
    assert!(
        !asked.failed,
        "the repaired answer landed: {}",
        asked.reason
    );
    assert_eq!(
        asked.calls.len(),
        1,
        "the caption came from the SECOND answer: {:?}",
        asked.calls
    );

    let seen = llm.drain();
    assert_eq!(
        seen.len(),
        2,
        "one repair, one extra request: {}",
        seen.len()
    );
    for (at, request) in seen.iter().enumerate() {
        let sent: serde_json::Value =
            serde_json::from_str(&request.body).expect("the request is JSON");
        assert_eq!(
            sent["enable_thinking"].as_bool(),
            Some(false),
            "request {at} went out thinking-off, as §4 gives this prompt"
        );
        assert_eq!(
            sent["chat_template_kwargs"]["enable_thinking"].as_bool(),
            Some(false),
            "and the template spelling agrees on request {at}"
        );
    }
}
