//! F6.2 \u00a73's repair, first live scenario: a repaired captions ask over a wire.
//!
//! Split from `tests/suite/llm_repair_f6_2.rs` because the harness is one-scenario-per-binary — `XDG_CONFIG_HOME`
//! and the working directory are process-wide, so a second fixture in the same target would read whichever
//! environment the other set last.

use crate::suite::captions_wire_harness as harness;

use harness::*;

use naivepost::captions_ask;

/// \u00a73's short retry is a real 2 s wait; the scale seam (`llm_retry_leg::nap_duration`) divides it so the
/// check sits through it in milliseconds. The log still names the seconds \u00a73 spells.
fn init() {
    unsafe { std::env::set_var("NAIVEPOST_RETRY_SCALE", "1000") };
}

/// The live half: ✐ Captions' prose path against a fake whose FIRST answer is all reasoning and whose
/// second is a real CAPTIONS document. Before this round the first answer was fatal — the identical request
/// would have earned the identical non-answer — so the assertions are about the SECOND request's bytes: it
/// carries the correction, and the batch lands. Which way the thinking switch sits on either of them is §4's
/// business and another test's assertion; what this one pins is the repair turn itself.
#[test]
fn f6_2_s3_d_a_live_all_reasoning_captions_answer_is_asked_again_repaired_and_lands() {
    init();
    let fixture = fixture("repair_lands");
    let (clips, words) = two_clips_with_words();
    // The fake spends its script IN ORDER and then keeps answering with its LAST entry: "bad answer, then good
    // answer", which is §3's repair.
    let llm = FakeLlm::start(vec![
        // `reasoning_content` carries the thinking and `content` holds NOTHING: that is §3's `noAnswer`, and
        // the shape a reasoning server actually answers with (see the notes above the assertions below).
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

    // §3's repair is ONE extra request, and it is the SECOND one on the wire. Its bytes are what a check can
    // pin: `retryTurn` adds the correction as an extra turn — as a `tool` result, because captions offer tools
    // (§3's "with tools these become tool results") — and `thinkAgain` turns thinking off for an answer that
    // held nothing. The empty answer itself is NOT echoed back: some servers refuse a conversation holding a
    // blank assistant turn. Before this round the second request was an UNCHANGED resend of the non-answer, so
    // every assertion below fails against the old code.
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
    // The model made NO call in the refused round, so it is not mid-round: §3's correction arrives as a `user`
    // turn (`ask_again_for_calls` passes `tools_active = false`), not as a tool result beside an assistant call.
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

/// Read a recorded request body as JSON without every assertion repeating the parse.
trait Parsed {
    fn parsed(&self) -> serde_json::Value;
}

impl Parsed for harness::Seen {
    fn parsed(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).expect("the fake records a JSON chat body")
    }
}
