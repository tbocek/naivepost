//! §12-decisions#5: every write tool's result carries what the app made of the item, not just `ok` — each case
//! goes through the loop's own door, then re-reads the app's state to prove the result is that state's.

use naivepost::clip_rules_tools_leg;
use naivepost::exchanges::ToolCall;
use naivepost::tools::clips::Clips;
use naivepost::tools::cutpass::Plan;
use naivepost::tools::retakes::{Line, Marks, Trim};
use naivepost::tools::textedit::Join;
use naivepost::ui::cut_suggest_model_run;
use serde_json::Value;

fn call(name: &str, args: Value) -> ToolCall {
    ToolCall {
        name: name.to_string(),
        args: args.to_string(),
        result: String::new(),
    }
}

/// An acceptance, not one of §3.1's error sentences (`{"error": "..."}`, which carries none of the fields).
fn accepted(answer: &Value) -> bool {
    answer.get("error").is_none()
}

fn batch() -> Clips {
    Clips::new(&[(1, 0.0, 20.0), (2, 20.0, 20.0), (3, 40.0, 20.0)])
}

/// s3: a span run past the clip's end comes back clamped inside it, with the fade the render will use.
#[test]
fn sec_12_decisions_5_gaps_this_audit_closed_s3_a_write_result_carries_what_the_app_made_add_caption(
) {
    let mut batch = batch();
    // Clip 2 runs 0..20 in its own space; 18..40 is a model counting from the session.
    let answer: Value = serde_json::from_str(&clip_rules_tools_leg::answer(
        &call(
            "add_caption",
            serde_json::json!({"clip": 2, "start": 18.0, "end": 40.0, "text": "  a line  "}),
        ),
        &mut batch,
    ))
    .expect("the tool answers with JSON");
    assert!(accepted(&answer), "the call was accepted: {answer}");
    assert_eq!(
        answer["span"],
        serde_json::json!([18.0, 20.0]),
        "clamped into the clip"
    );
    assert_eq!(
        answer["seconds"],
        serde_json::json!(2.0),
        "the on-clip length"
    );
    assert_eq!(
        answer["clamped"],
        serde_json::json!(true),
        "the answer says it moved"
    );
    assert_eq!(
        answer["text"],
        serde_json::json!("a line"),
        "the text as stored, trimmed"
    );
    // The fade is a number the app chose (half the caption at worst).
    let fade = answer["fade"].as_f64().expect("the result names the fade");
    assert!(
        fade > 0.0 && fade <= 1.0,
        "a fade the render can use: {fade}"
    );
    // The same span the pass will place, read back off the batch's own state.
    let placed = batch.captions_of(2);
    assert_eq!(
        placed.len(),
        1,
        "the batch holds the one caption the result named"
    );
    assert!(
        (placed[0].span.0 - 18.0).abs() < 0.01 && (placed[0].span.1 - 20.0).abs() < 0.01,
        "the stored caption is the clamped span, not the asked one: {:?}",
        placed[0].span
    );
    assert!(
        (placed[0].fade - fade).abs() < 0.001,
        "the fade in the result is the fade stored on the caption: {:?}",
        placed[0].fade
    );
}

/// s3: the rate as applied plus the on-screen length; a captioned clip is refused in the result.
#[test]
fn sec_12_decisions_5_gaps_this_audit_closed_s3_a_write_result_carries_what_the_app_made_set_clip_speed(
) {
    let mut batch = batch();
    batch.add_caption(3, 1.0, 6.0, "a line already on screen");
    let clean: Value = serde_json::from_str(&clip_rules_tools_leg::answer(
        &call(
            "set_clip_speed",
            serde_json::json!({"clip": 1, "rate": 2.0}),
        ),
        &mut batch,
    ))
    .expect("JSON");
    assert!(accepted(&clean));
    assert_eq!(
        clean["asked"],
        serde_json::json!(2.0),
        "what the model asked"
    );
    assert_eq!(
        clean["applied"],
        serde_json::json!(2.0),
        "what will be applied"
    );
    assert_eq!(
        clean["on_screen"],
        serde_json::json!(10.0),
        "20 s at 2x is 10 s on screen"
    );

    let refused: Value = serde_json::from_str(&clip_rules_tools_leg::answer(
        &call(
            "set_clip_speed",
            serde_json::json!({"clip": 3, "rate": 2.0}),
        ),
        &mut batch,
    ))
    .expect("JSON");
    assert!(
        refused.get("error").and_then(Value::as_str).is_some(),
        "a rate over a caption is refused, not dropped: {refused}"
    );
}

/// s3: the effect as placed — clamped, faded, and for a zoom the box the app actually used.
#[test]
fn sec_12_decisions_5_gaps_this_audit_closed_s3_a_write_result_carries_what_the_app_made_add_effect(
) {
    let mut batch = batch();
    let answer: Value = serde_json::from_str(&clip_rules_tools_leg::answer(
        &call(
            "add_effect",
            serde_json::json!({"clip": 1, "kind": "zoom", "start": 4.0, "end": 60.0}),
        ),
        &mut batch,
    ))
    .expect("JSON");
    assert!(accepted(&answer));
    assert_eq!(answer["kind"], serde_json::json!("zoom"));
    assert_eq!(
        answer["span"],
        serde_json::json!([4.0, 20.0]),
        "clamped into the clip"
    );
    assert_eq!(answer["clamped"], serde_json::json!(true));
    // §3.7: a zoom without a box gets the frame's middle, and the answer says so (the render crops by it).
    let box_used = answer.get("box").filter(|v| !v.is_null()).cloned();
    assert!(
        box_used.is_some(),
        "the result names the box the zoom used: {answer}"
    );
    assert!(
        answer.get("fade").is_some(),
        "the result names the app's fade: {answer}"
    );
}

/// s3: snapped edges, how far each moved, what a mark takes, the scene floor, and the running footage.
#[test]
fn sec_12_decisions_5_gaps_this_audit_closed_s3_a_write_result_carries_what_the_app_made_add_segment(
) {
    let mut plan = Plan::new(120.0, 60.0).with_snap_points(vec![4.0, 20.0]);
    let answer: Value = serde_json::from_str(&cut_suggest_model_run::answer_call(
        &mut plan,
        &call(
            "add_segment",
            serde_json::json!({"start": 4.3, "end": 20.4, "why": "the point"}),
        ),
    ))
    .expect("JSON");
    assert!(accepted(&answer));
    assert!(
        answer.get("span").is_some(),
        "the edges as placed: {answer}"
    );
    assert!(
        answer.get("moved").is_some(),
        "how far each edge moved: {answer}"
    );
    assert!(
        answer.get("mark_seconds").is_some(),
        "what a mark will take out: {answer}"
    );
    assert!(
        answer.get("survives_min_scene").is_some(),
        "the floor verdict: {answer}"
    );
    // The running total is the plan's own reading, so the result and `cut_status` cannot disagree.
    let status: Value = serde_json::from_str(&cut_suggest_model_run::answer_call(
        &mut plan,
        &call("cut_status", serde_json::json!({})),
    ))
    .expect("JSON");
    assert_eq!(
        status["footage"], answer["footage"],
        "add_segment's running footage IS the plan's status, not a number of its own"
    );
    assert_eq!(
        status["window"], answer["window"],
        "and so is the target window"
    );
}

/// s2/s3: `mark_abandoned` answers the stretch actually removed and the running share; `get_lines` every pause.
#[test]
fn sec_12_decisions_5_gaps_this_audit_closed_s2_s3_the_retake_read_and_mark() {
    // Six lines of 10 s each, so one 10 s mark is a sixth of the speech.
    let lines: Vec<Line> = (1..=6u32)
        .map(|n| Line {
            n,
            start: (n as f64 - 1.0) * 10.0,
            end: n as f64 * 10.0,
            ..Default::default()
        })
        .collect();
    let mut marks = Marks::new(lines, 60.0);
    let mark: Value = serde_json::from_str(&marks.mark_abandoned_at(2, 3, None, Trim::none(), 0.0))
        .expect("JSON");
    assert!(accepted(&mark), "the mark was accepted: {mark}");
    assert!(
        mark.get("removed").is_some(),
        "the stretch that will be removed: {mark}"
    );
    assert!(
        mark.get("seconds").is_some(),
        "its length in seconds: {mark}"
    );
    let share = mark["speech_marked"].as_f64().expect("the running share");
    assert!(
        share > 0.0 && share <= 1.0,
        "a share of the session's speech: {share}"
    );
    assert_eq!(
        share,
        marks.finish().share,
        "the share in the result is the same reading `finish` will report"
    );

    let read = naivepost::retakes_ask::lines_answer(&marks, 1, 4);
    assert!(
        read.contains("pause"),
        "the read names the pause before each line: {read}"
    );
}

/// s3: the exact words that would go and the sentence left reading across the join (§3.5).
#[test]
fn sec_12_decisions_5_gaps_this_audit_closed_s3_a_write_result_carries_what_the_app_made_drop_words(
) {
    let mut join = Join::new(
        &["the", "network", "is", "live", "today"],
        &["the", "network", "goes", "live", "now"],
    );
    // Called on the `Join` the answer is judged with, so the result is what the app made of the removal.
    let answer: Value =
        serde_json::from_str(&join.drop_words(naivepost::tools::textedit::Side::Before, 3))
            .expect("JSON");
    assert!(accepted(&answer), "the drop was accepted: {answer}");
    assert_eq!(
        answer["count"],
        serde_json::json!(3),
        "the count as charged"
    );
    let words: Vec<&str> = answer["words"]
        .as_array()
        .expect("the words that would go")
        .iter()
        .map(|w| w.as_str().expect("a word"))
        .collect();
    assert_eq!(
        words,
        vec!["is", "live", "today"],
        "the exact words, in the order spoken"
    );
    assert!(
        answer.get("across_the_join").is_some(),
        "the sentence left reading across the join: {answer}"
    );
    // The drop is charged on the Join, not just described.
    assert_eq!(
        join.dropped_count(naivepost::tools::textedit::Side::Before),
        3,
        "the counts the tool accepted are the counts the seam carries"
    );
}

/// s2: `get_frames` names the clip-relative offsets every other number in the request uses (§3.7).
#[test]
fn sec_12_decisions_5_gaps_this_audit_closed_s2_a_read_call_is_answered_from_the_app_get_frames() {
    let mut batch = batch();
    let frames: Value = serde_json::from_str(&clip_rules_tools_leg::answer(
        &call("get_frames", serde_json::json!({"clip": 2})),
        &mut batch,
    ))
    .expect("JSON");
    let list = frames["frames"].as_array().expect("a frame list");
    assert!(!list.is_empty(), "the clip's frames came back: {frames}");
    assert!(
        list.iter().all(|f| f["clip"] == serde_json::json!(2)),
        "every frame is stamped with the clip it belongs to: {frames}"
    );
    // A clip outside the batch is §3.1's error sentence, not an empty list and not a hang.
    let outside: Value = serde_json::from_str(&clip_rules_tools_leg::answer(
        &call("get_frames", serde_json::json!({"clip": 99})),
        &mut batch,
    ))
    .expect("JSON");
    assert!(
        outside.get("error").and_then(Value::as_str).is_some(),
        "a clip not in this batch is refused: {outside}"
    );
}

/// s2: `cut_status` gives the reading `finish_cut` would, including marks and dead air still to come out.
#[test]
fn sec_12_decisions_5_gaps_this_audit_closed_s2_a_read_call_is_answered_from_the_app_cut_status() {
    // A 5 s retake mark and an 11 s silence the walk-back will take out and down to its 0.5 s beat.
    let mut plan = Plan::new(120.0, 60.0)
        .with_gaps(Vec::new(), vec![(12.0, 17.0)])
        .with_silences(vec![(20.0, 31.0)]);
    plan.add_segment(10.0, 40.0, "the demo");
    let status: Value = serde_json::from_str(&cut_suggest_model_run::answer_call(
        &mut plan,
        &call("cut_status", serde_json::json!({})),
    ))
    .expect("JSON");
    assert!(accepted(&status), "the read answered: {status}");
    for key in [
        "footage",
        "window",
        "segments",
        "min_segments",
        "max_segments",
        "marks_pending",
        "dead_air_pending",
    ] {
        assert!(
            status.get(key).is_some(),
            "cut_status names {key}: {status}"
        );
    }
    let seconds = |key: &str| status[key].as_f64().unwrap_or(f64::NAN);
    assert!(
        (seconds("marks_pending") - 5.0).abs() < 1e-9,
        "the marks still to come out: {status}"
    );
    assert!(
        (seconds("dead_air_pending") - 10.5).abs() < 1e-9,
        "the dead air still owed: {status}"
    );
}

/// s2: a read that answers nothing is what §3 calls the worst failure: the model stops trying.
#[test]
fn sec_12_decisions_5_gaps_this_audit_closed_s2_a_read_call_is_answered_from_the_app_shared_reads()
{
    let mut plan = Plan::new(30.0, 20.0);
    let frames: Value = serde_json::from_str(&cut_suggest_model_run::answer_call(
        &mut plan,
        &call("get_frames", serde_json::json!({"from": 0.0, "to": 5.0})),
    ))
    .expect("JSON");
    let list = frames["frames"].as_array().expect("a frame list");
    assert_eq!(
        list.len(),
        5,
        "one frame a second over the footage the plan runs on: {frames}"
    );

    let lines: Value = serde_json::from_str(&cut_suggest_model_run::answer_call(
        &mut plan,
        &call("get_lines", serde_json::json!({"from": 1, "to": 3})),
    ))
    .expect("JSON");
    assert!(
        lines.get("error").and_then(Value::as_str).is_some(),
        "an unanswerable read says so: {lines}"
    );
}
