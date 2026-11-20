//! F3.11 over a socket (2026-11-20): a model that only LOOKS in its first answer (`get_frames`) is answered and asked
//! on until it places its zooms or calls `finish` — the interview's decorations model did exactly that, and the pass
//! ended with nothing placed. The User Context reaches it at the top of the brief, a zoom repeated in its answer is
//! placed once, and what the loop gathered is cached so the next identical ask opens no socket. One scenario per
//! binary (`XDG_CONFIG_HOME`/cwd are process-wide) — see `captions_wire_harness.rs`.

#![allow(dead_code)]

#[allow(clippy::duplicate_mod)]
#[path = "captions_wire_harness.rs"]
mod harness;

use harness::*;
use naivepost::effects_ask;
use naivepost::tools::clips::Clips;
use serde_json::json;

const CTX: &str =
    "Zooms: a shot of the guest comes 1.3 closer, keeps the top, glides in over two seconds.";

#[test]
fn f3_11_s2_a_model_that_looks_first_is_asked_on_and_its_zoom_lands_once() {
    let fixture = fixture("f311-looks-first");
    let zoom = json!({"clip": 2, "kind": "zoom", "start": 4.0, "end": 20.0, "closer": 1.3, "glide": 2.0, "keep": "top"});
    let llm = FakeLlm::start(vec![
        call_round(&[("get_frames", json!({"clip": 2}))]),
        call_round(&[
            ("add_effect", zoom.clone()),
            ("add_effect", zoom),
            ("finish", json!({})),
        ]),
    ]);
    point_at(&llm.url());
    let batch = Clips::new(&[(1, 0.0, 20.0), (2, 20.0, 20.0)]);
    let first = effects_ask::ask(&fixture.tree, CTX, &batch, &[], 1, &|| false);
    assert!(!first.failed, "answered: {}", first.reason);
    assert_eq!(
        first.calls.len(),
        1,
        "the zoom asked twice is placed once: {:?}",
        first.calls
    );
    let call = &first.calls[0];
    assert_eq!(
        (call.clip, call.closer, call.glide, call.keep.as_deref()),
        (2, Some(1.3), Some(2.0), Some("top"))
    );
    let opening = llm.next_seen();
    let body: serde_json::Value = serde_json::from_str(&opening.body).expect("a JSON body");
    let user = body["messages"][1]["content"].to_string();
    assert!(
        user.contains("Zooms: a shot of the guest"),
        "the User Context leads the brief: {user}"
    );
    let second = llm.next_seen();
    let roles: Vec<String> = serde_json::from_str::<serde_json::Value>(&second.body).expect("JSON")
        ["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .map(|m| m["role"].as_str().unwrap_or("").to_string())
        .collect();
    assert!(
        roles.iter().any(|role| role == "tool"),
        "the look was answered before asking on: {roles:?}"
    );
    // Cached: the same ask again opens no socket and reads the same zoom.
    let again = effects_ask::ask(&fixture.tree, CTX, &batch, &[], 1, &|| false);
    assert_eq!(again.calls, first.calls, "the loop's answer was kept");
}
