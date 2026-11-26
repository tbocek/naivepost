//! F3.11 S1 over a socket: the decorations ask tells every clip its captions and speeds, offers only this job's
//! tools, and its `add_effect` call comes back. One scenario per binary (`XDG_CONFIG_HOME`/cwd are process-wide).

use crate::suite::captions_wire_harness as harness;

use harness::*;

use naivepost::cut_effects_pass::{self, Call};
use naivepost::effects_ask;
use naivepost::tools::clips::Clips;
use serde_json::json;

const CTX: &str = "Punch in on the score, hold the ending, duck the room under the last line.";

/// Three 20 s clips: every sum below is exact in binary.
fn batch() -> Clips {
    let mut batch = Clips::new(&[(1, 0.0, 20.0), (2, 20.0, 20.0), (3, 40.0, 20.0)]);
    batch.add_caption(1, 1.0, 6.0, "a line already on screen");
    let sped = serde_json::from_str::<serde_json::Value>(&batch.set_clip_speed(2, 1.5))
        .expect("tool answer");
    assert_eq!(
        sped["applied"].as_f64(),
        Some(1.5),
        "clip 2 really plays at 1.5x"
    );
    batch
}

/// Read off the batch as `ui::cut_effects_pass` does: only a clip whose picture already moves is named.
fn rates(batch: &Clips) -> Vec<(u32, f64)> {
    batch
        .clips()
        .iter()
        .filter(|clip| clip.rate != 1.0)
        .map(|clip| (clip.n, clip.rate))
        .collect()
}

/// The fake answers with an `add_effect` call, not a `{"fx": …}` document (§3: a call is the answer).
fn effects_json(entries: &[serde_json::Value]) -> String {
    add_effects_json(entries)
}

/// Gain left off unless given: an omitted field and a 1 are the same ask.
fn fx(clip: u32, kind: &str, start: f64, end: f64, gain: Option<f64>) -> serde_json::Value {
    let mut entry = json!({"clip": clip, "kind": kind, "start": start, "end": end});
    if let Some(gain) = gain {
        entry
            .as_object_mut()
            .expect("object")
            .insert("gain".into(), json!(gain));
    }
    entry
}

#[test]
fn sec_10_parameters_4_prompts_s9_effects_ask_is_thinking_off() {
    let fixture = fixture("f311-s1-msg");
    let llm = FakeLlm::start(vec![effects_json(&[fx(3, "zoom", 2.0, 5.0, None)])]);
    let addr = point_at(&llm.url());

    let batch = batch();
    let asked = effects_ask::ask_noted(
        &fixture.tree,
        CTX,
        &batch,
        &rates(&batch),
        &[],
        &[],
        1,
        &|| false,
    );
    assert!(
        !asked.failed,
        "the ask went out and was answered: {:?}",
        asked.reason
    );
    assert_eq!(
        asked.calls,
        vec![Call {
            clip: 3,
            kind: "zoom".into(),
            start: 2.0,
            end: 5.0,
            gain: None,
            ..Default::default()
        }]
    );

    let seen = llm.next_seen();
    assert_eq!(seen.method, "POST", "a chat call is a POST");
    assert_eq!(seen.path, "/v1/chat/completions", "the LLM's chat path");
    let sent: serde_json::Value = serde_json::from_str(&seen.body).expect("the request is JSON");
    // §10 §4: effects is not one of the four thinking-on prompts.
    assert_eq!(
        sent["enable_thinking"],
        serde_json::json!(false),
        "the effects ask went out thinking-off"
    );
    let user = sent["messages"][1]["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string();

    // Both notes are spelled by `cut_effects_pass::brief`, so the sent wording and the placement rules cannot drift.
    assert!(
        user.contains("FOOTAGE: 60 seconds over 3 clip(s)."),
        "the footage total rode out to {addr}: {user}"
    );
    assert!(
        user.contains("CLIP 1: 20.0 s long, 1 caption(s) -- runs at 1"),
        "the caption count is in clip 1's own line: {user}"
    );
    assert!(
        user.contains("CLIP 2: 20.0 s long, plays at 1.5x"),
        "the rate is in clip 2's own line: {user}"
    );
    assert!(
        !user.contains("CLIP 3: 20.0 s long,"),
        "a plain clip carries no note -- a wrong mark would refuse a decoration the cut could take"
    );
    assert!(
        !user.contains("40.0 s long"),
        "clip 3's line is its own length, not where it sits"
    );

    // The shipped `spec/prompts/effects.md` may be out of reach from this cwd; `effects_ask`'s own rules always go.
    assert!(
        user.contains("Few and deliberate"),
        "the density rule was said"
    );
    assert!(
        user.contains("two to four seconds"),
        "the zoom length rule was said"
    );
    assert!(
        user.contains("One stop per video"),
        "the one-stop rule was said"
    );
    assert!(
        user.contains("1 as recorded, 0 silent"),
        "volume's meaning was said"
    );
    assert!(
        user.contains("FROM THAT CLIP'S START"),
        "the offsets are clip-relative because a model never computes a timestamp: {user}"
    );
    assert!(
        user.contains("do not zoom past them"),
        "the never-past-captions rule was said"
    );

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
        offered.contains(&"add_effect"),
        "add_effect was offered: {offered:?}"
    );
    assert!(
        offered.contains(&"finish"),
        "finish was offered so the reply can be closed: {offered:?}"
    );
    assert!(
        offered.contains(&"get_frames"),
        "§3.7's read rode out beside the write tool: {offered:?}"
    );
    assert!(
        !seen.body.contains("set_clip_speed") && !seen.body.contains("add_caption"),
        "neither sibling pass's tool is offered here: {offered:?}"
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
        rows.contains("effects"),
        "requests.tsv carries this job's row: {rows}"
    );

    // The app's own defaults, not the model's numbers, decide how the reply lands.
    let reply = cut_effects_pass::place(&batch, &asked.calls);
    assert!(
        reply.fault.is_none(),
        "a clip in the list keeps the reply usable"
    );
    assert_eq!(reply.effects.len(), 1, "the decoration landed");
    assert_eq!(reply.effects[0].kind, "zoom", "as a zoom on the lane");
}
