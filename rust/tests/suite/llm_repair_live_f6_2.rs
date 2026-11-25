//! F6.2 §3's repair over a wire: a repaired captions ask, one scenario per binary (the env is process-wide).

use crate::suite::captions_wire_harness as harness;

use harness::*;

use naivepost::captions_ask;

/// Scale §3's 2 s short retry down to milliseconds; the log still names the seconds.
fn init() {
    unsafe { std::env::set_var("NAIVEPOST_RETRY_SCALE", "1000") };
}

/// ✐ Captions' prose path against a fake whose first answer is all reasoning and second a real CAPTIONS document.
#[test]
fn f6_2_s3_d_a_live_all_reasoning_captions_answer_is_asked_again_repaired_and_lands() {
    init();
    let fixture = fixture("repair_lands");
    let (clips, words) = two_clips_with_words();
    let llm = FakeLlm::start(vec![
        // Thinking in `reasoning_content`, nothing in `content`: §3's `noAnswer`, as a reasoning server answers.
        format!(
            "{{\"choices\":[{{\"message\":{{\"reasoning_content\":\"{reasoning}\",\"content\":\"\"}}}}]}}",
            reasoning = "Let me consider every spoken line of this session."
        ),
        add_captions_json(&[(1, 0.4, 1.6, "the network")]),
    ]);
    point_at(&llm.url());
    let asked = captions_ask::ask(
        &fixture.tree,
        "Caption every spoken line.",
        &clips,
        &words,
        0,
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
    assert_eq!(asked.calls[0].text, "the network");

    // §3's repair is one extra request, the second; the empty answer is not echoed back (some servers refuse a
    // blank assistant turn).
    let seen = llm.drain();
    assert_eq!(
        seen.len(),
        2,
        "one repair, one extra request: {}",
        seen.len()
    );
    for one in &seen {
        assert!(
            !one.body.contains("Let me consider"),
            "the rejected reasoning was never echoed back into a later request: {}",
            one.body
        );
    }
    let repaired = seen[1].parsed();
    let messages = repaired["messages"]
        .as_array()
        .expect("the repair carries its messages")
        .clone();
    let roles: Vec<&str> = messages.iter().filter_map(|m| m["role"].as_str()).collect();
    // No call was made in the refused round, so the correction is a `user` turn, not a tool result.
    assert_eq!(
        roles,
        vec!["system", "user", "user"],
        "no call was made, so the correction is a user turn and no tool result was invented: {roles:?}"
    );
    let correction = messages[2]["content"][0]["text"]
        .as_str()
        .expect("the correction is a text part");
    assert!(
        correction.starts_with("Your answer failed validation:"),
        "§3's correction opens the turn: {correction}"
    );
    assert!(
        correction.contains("not a tool call"),
        "and names WHICH repair it was — since §3's answer on this item the caption pass asks again for a CALL, \
         so the correction quotes the no-call problem, not the old empty-content one: {correction}"
    );
    assert!(
        correction.ends_with("Return corrected strict JSON only."),
        "and closes it the way §3 spells: {correction}"
    );
    assert_eq!(
        repaired["enable_thinking"].as_bool(),
        Some(false),
        "`thinkAgain`: an empty answer retries without thinking: {repaired}"
    );
    assert_eq!(
        seen[0].parsed()["enable_thinking"].as_bool(),
        Some(false),
        "§4 gives the captions prompt no thinking, so neither ask on this pair thinks (see \
         `sec_10_parameters_4_prompts_s9_the_captions_repair_stays_thinking_off`)"
    );
}

trait Parsed {
    fn parsed(&self) -> serde_json::Value;
}

impl Parsed for harness::Seen {
    fn parsed(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).expect("the fake records a JSON chat body")
    }
}
