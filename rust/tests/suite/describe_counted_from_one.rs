//! F1.7 (new): an answer that numbers its frames from zero is read as the request numbered them, from one.

use naivepost::describe;
use serde_json::json;

fn event(frame: u64, text: &str) -> (String, serde_json::Value) {
    (
        "record_event".to_string(),
        json!({"frame": frame, "text": text, "calm": true}),
    )
}

#[test]
fn f1_7_an_answer_naming_frame_zero_moves_up_by_one() {
    let calls = vec![
        event(0, "outdoor shot"),
        event(1, "title slide"),
        ("set_state".to_string(), json!({"text": "started"})),
    ];
    let read = describe::counted_from_one(calls, 4);
    assert_eq!(read[0].1["frame"], 1);
    assert_eq!(read[0].1["text"], "outdoor shot");
    assert_eq!(read[1].1["frame"], 2);
    assert_eq!(
        read[2],
        ("set_state".to_string(), json!({"text": "started"}))
    );
}

#[test]
fn f1_7_an_answer_without_frame_zero_stands() {
    let calls = vec![event(3, "plan"), event(4, "same")];
    assert_eq!(describe::counted_from_one(calls.clone(), 4), calls);
}

#[test]
fn f1_7_a_frame_zero_beside_a_frame_past_the_zero_count_is_not_a_count_from_zero() {
    // Frame 4 of four is the last frame by the request's own number: this answer did not count from zero.
    let calls = vec![event(0, "refused"), event(4, "the last")];
    assert_eq!(describe::counted_from_one(calls.clone(), 4), calls);
}
