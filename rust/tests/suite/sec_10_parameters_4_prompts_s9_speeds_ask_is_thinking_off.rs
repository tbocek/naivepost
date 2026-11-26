//! F3.10 S1 over a socket: the speed ask is the spec's own brief with the two tools §3.7 names, and the rates
//! the reply names arrive in order. One scenario per binary (`XDG_CONFIG_HOME`/cwd are process-wide).

use crate::suite::captions_wire_harness as harness;

use harness::*;

use crate::common;
use crate::common::params;
use common::three_clips;
use naivepost::cut_speed_pass::Call;
use naivepost::speeds_ask;

/// The answer to this job is a `set_clip_speed` call, not a `{"speeds": …}` document (§3).
fn speeds_json(speeds: &[(u32, f64)]) -> String {
    set_speeds_json(speeds)
}

/// The `speed` rows that went out: a cache hit has its own row marked `cache` (§09 §10), not a second dial.
fn wire_rows(rows: &str) -> usize {
    rows.lines()
        .filter(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            fields.contains(&"speed") && !fields.contains(&"cache")
        })
        .count()
}

/// Clip 3 carries one caption.
fn captioned() -> Vec<(u32, usize)> {
    vec![(3, 1)]
}

#[test]
fn sec_10_parameters_4_prompts_s9_speeds_ask_is_thinking_off() {
    let fixture = fixture("s1-msg");
    let llm = FakeLlm::start(vec![speeds_json(&[(1, 1.6), (2, 2.4)])]);
    let addr = point_at(&llm.url());

    // A caption really is on clip 3, of a length the tool accepts, so the count the ask quotes is read off it.
    let mut batch =
        naivepost::tools::clips::Clips::new(&[(1, 0.0, 20.0), (2, 20.0, 20.0), (3, 40.0, 20.0)]);
    batch.add_caption(3, 1.0, 6.0, "a line already on screen");
    assert_eq!(
        batch.captions_of(3).len(),
        1,
        "the tool placed the caption the brief will name"
    );
    let asked = speeds_ask::ask_named(
        &fixture.tree,
        "Run the dull stretches fast.",
        &three_clips(),
        &captioned(),
        &[],
        1,
        &|| false,
    );
    assert!(
        !asked.failed,
        "the ask went out and was answered: {:?}",
        asked.reason
    );
    // S1: both rates, in the order the model asked.
    assert_eq!(
        asked.calls,
        vec![Call { clip: 1, rate: 1.6 }, Call { clip: 2, rate: 2.4 }]
    );

    let seen = llm.next_seen();
    assert_eq!(seen.method, "POST", "a chat call is a POST");
    assert_eq!(seen.path, "/v1/chat/completions", "the LLM's chat path");

    // §F3.10 S1's brief: the footage total, then each clip with its own seconds, the captioned one marked.
    let sent: serde_json::Value = serde_json::from_str(&seen.body).expect("the request is JSON");
    // §10 §4: the speed pass is outside the four thinking-on prompts, so both spellings of the switch go off.
    assert_eq!(
        sent["enable_thinking"],
        serde_json::json!(false),
        "the speed ask went out thinking-off"
    );
    let user = sent["messages"][1]["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(
        seen.body.contains("FOOTAGE: 60 seconds over 3 clip(s)."),
        "the footage total rode out to {addr}: {user}"
    );
    assert!(
        seen.body.contains("CLIP 1: 20.0 s long"),
        "clip 1 went with its own seconds"
    );
    // S1: the caption count rides in the clip's own line, spelled by `cut_speed_pass::brief` itself.
    assert!(
        seen.body
            .contains("CLIP 3: 20.0 s long, 1 caption(s) -- runs at 1"),
        "the caption count is in the clip's own line, spelled as §F3.10 spells it"
    );
    assert!(
        !seen.body.contains("CLIP 1: 20.0 s long,"),
        "an uncaptioned clip carries no count -- the mark would refuse a rate the cut could take"
    );
    // No session seconds: the model is never asked for a number it would have to compute.
    assert!(
        !seen.body.contains("40.0 s long"),
        "clip 2's line is its own length, not where it sits: {addr}"
    );

    // The gap is quoted from §10's catalogue (§05 §6 rows, not Prepare's list `params::find` searches).
    let gap = params::cut()
        .into_iter()
        .find(|row| row.id == "P.policy.speedGapSeconds")
        .expect("the gap is catalogued");
    assert!(
        seen.body
            .contains(&format!("nearer than {} s apart", gap.spelled)),
        "the merge gap the pass will apply is the gap the ask quoted ({}), got {:?}",
        gap.spelled,
        seen.body
    );
    assert!(
        seen.body.contains("Only rates above 1"),
        "the rate floor was said"
    );
    assert!(
        seen.body
            .contains("Never a timestamp and never a second count"),
        "the no-timestamp rule was said"
    );
    assert!(
        seen.body
            .contains("words on screen at 4 are gone before they are read"),
        "the shipped speed wording rode out with the house rules"
    );

    // Only these two tools: a model not told `set_clip_speed` exists answers in prose instead of with a rate.
    let body: serde_json::Value = serde_json::from_str(&seen.body).expect("the request is JSON");
    let offered: Vec<&str> = body["tools"]
        .as_array()
        .expect("tools were offered")
        .iter()
        .filter_map(|tool| tool["function"]["name"].as_str())
        .collect();
    assert_eq!(
        offered.len(),
        3,
        "the write tool, `finish` and §3.7's read, got {offered:?}"
    );
    assert!(
        offered.contains(&"set_clip_speed"),
        "set_clip_speed was offered: {offered:?}"
    );
    assert!(
        offered.contains(&"finish"),
        "finish was offered so the reply can be closed: {offered:?}"
    );
    assert!(
        offered.contains(&"get_frames"),
        "§3.7's read rode out beside the write tool: {offered:?}"
    );
    assert_eq!(
        offered
            .iter()
            .filter(|name| **name != "set_clip_speed" && **name != "finish" && **name != "get_frames")
            .count(),
        0,
        "nothing else is offered -- a caption or decoration tool here would invite an answer this pass ignores"
    );
    assert_eq!(
        body["enable_thinking"].as_bool(),
        Some(false),
        "thinking is OFF for this prompt"
    );
    assert_eq!(
        body["model"].as_str(),
        Some("captions-model"),
        "the settings' model went out"
    );
    let rows = read(&fixture.tree.requests_tsv());
    assert!(
        rows.contains("speed"),
        "requests.tsv carries this job's row: {rows}"
    );

    // The cache half of S1: one scripted reply would pass a second request too, so the wire row count is the proof.
    let again = speeds_ask::ask_named(
        &fixture.tree,
        "Run the dull stretches fast.",
        &three_clips(),
        &captioned(),
        &[],
        1,
        &|| false,
    );
    assert_eq!(
        again.calls, asked.calls,
        "the cached answer is the same two rates"
    );
    let rows = read(&fixture.tree.requests_tsv());
    assert_eq!(
        wire_rows(&rows),
        1,
        "one timed row, so the second ask dialled nobody: {rows}"
    );

    // No cache: the same question dials the wire again.
    std::fs::remove_dir_all(fixture.root.join("session.naivepost/cache/llm"))
        .expect("cache folder removed");
    let third = speeds_ask::ask_named(
        &fixture.tree,
        "Run the dull stretches fast.",
        &three_clips(),
        &captioned(),
        &[],
        1,
        &|| false,
    );
    assert_eq!(
        third.calls, asked.calls,
        "re-dialling answers the same, since nothing about the cut changed"
    );
    let rows = read(&fixture.tree.requests_tsv());
    assert_eq!(
        wire_rows(&rows),
        2,
        "a cache that is gone means the ask goes out again: {rows}"
    );
}
