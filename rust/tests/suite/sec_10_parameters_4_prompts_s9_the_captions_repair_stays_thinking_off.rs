//! F3.9 §3's repair over a socket: what a repaired captions ask sends. One scenario per binary
//! (`XDG_CONFIG_HOME`/cwd are process-wide), so this lives beside — not inside — the plain ask check.

use crate::suite::captions_wire_harness as harness;

use harness::*;

use naivepost::captions_ask;

/// §3's repair of a captions answer that was ALL reasoning. The first request is thinking-OFF like any other
/// captions ask (§4 does not list `captions` among the prompts that think), and the second — the one carrying
/// the correction — must be thinking-off too. `thinkAgain` turns thinking off for an empty answer, which is a
/// no-op here precisely because the ask never thought: before this round the repair leg was handed `true` and
/// the retry went out as a THINKING request, a mode §4 never gives this prompt.
#[test]
fn sec_10_parameters_4_prompts_s9_the_captions_repair_stays_thinking_off() {
    unsafe { std::env::set_var("NAIVEPOST_RETRY_SCALE", "1000") };
    let fixture = fixture("repair_off");
    let (clips, words) = two_clips_with_words();
    // In order, then holding its LAST reply: the first answer is §3's `noAnswer` (reasoning, no content) and
    // the second is a real CAPTIONS document, so exactly one repair goes out.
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
