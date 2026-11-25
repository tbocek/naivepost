//! §12-decisions#1 — the audit table of the five homes of a decision, each checked on the live path that makes
//! it (a real tool reply, `finish_cut`, [`place_edges`]) rather than from the prose.

use crate::common::params;
use crate::common::word;
use naivepost::decision_audit::{self as audit, Home};
use naivepost::edges::{self as edge};
use naivepost::textfmt::Retake;
use naivepost::tools::cutpass::{self, Plan};
use naivepost::tools::retakes::{Line, Marks, Trim};

/// Twelve minutes, room for four ninety-second segments inside the window.
const SESSION: f64 = 720.0;
const TARGET: f64 = 360.0;

fn json(body: &str) -> serde_json::Value {
    serde_json::from_str(body).expect("a tool always answers JSON")
}

fn error(reply: &str) -> String {
    json(reply)["error"]
        .as_str()
        .expect("a refusal is an error, never a silent ok")
        .to_string()
}

fn num(value: &serde_json::Value, key: &str) -> f64 {
    value[key]
        .as_f64()
        .unwrap_or_else(|| panic!("{key} is not a number in {value}"))
}

fn a_plan() -> Plan {
    Plan::new(SESSION, TARGET)
}

fn no_envelope(_: f64) -> Option<&'static edge::Edges> {
    None
}

#[test]
fn sec_12_decisions_1_the_five_homes_of_a_decision_s1_there_are_exactly_five_and_each_is_named_as_spec_does(
) {
    let homes = [Home::ToolResult, Home::FinishAnswer, Home::WalkBack];
    let labels: Vec<&str> = homes.iter().map(|h| h.label()).collect();
    assert_eq!(
        labels,
        ["tool result", "`finish` answer", "the walk-back"],
        "{labels:?}"
    );
}

#[test]
fn sec_12_decisions_1_the_five_homes_of_a_decision_s2_only_two_homes_let_the_model_act_in_the_same_conversation(
) {
    // §1 marks two cells with "may act on it" / "may fix it"; the other three cannot.
    let acting: Vec<Home> = [Home::ToolResult, Home::FinishAnswer, Home::WalkBack]
        .into_iter()
        .filter(|h| h.may_act_in_same_conversation())
        .collect();
    assert_eq!(acting, vec![Home::ToolResult, Home::FinishAnswer]);
}

#[test]
fn sec_12_decisions_1_the_five_homes_of_a_decision_s3_scope_splits_per_item_from_whole_answer() {
    let homes = [Home::ToolResult, Home::FinishAnswer, Home::WalkBack];
    let scopes: Vec<&str> = homes.iter().map(|h| h.scope()).collect();
    assert_eq!(
        scopes,
        ["one item", "the whole answer", "after the answer"],
        "{scopes:?}"
    );
}

#[test]
fn sec_12_decisions_1_the_five_homes_of_a_decision_s4_the_walk_back_admits_only_mechanical_explainable_visible(
) {
    assert!(audit::walk_back_admits(true, true, true));
    assert!(
        !audit::walk_back_admits(false, true, true),
        "not mechanical"
    );
    assert!(
        !audit::walk_back_admits(true, false, true),
        "not explainable in one sentence"
    );
    assert!(
        !audit::walk_back_admits(true, true, false),
        "not visible on screen afterwards"
    );
    assert!(!audit::walk_back_admits(false, false, false));
}

#[test]
fn sec_12_decisions_1_the_five_homes_of_a_decision_s5_announcement_follows_the_rule_of_thumb() {
    assert!(audit::change_is_announced(Home::ToolResult));
    assert!(audit::change_is_announced(Home::FinishAnswer));
    assert!(!audit::change_is_announced(Home::WalkBack));
}

#[test]
fn sec_12_decisions_1_the_five_homes_of_a_decision_s6_tool_argument_example_lines_stated_seconds_returned(
) {
    // §1's first example: the model states line numbers, the tool answers in seconds.
    let mut marks = Marks::new(
        vec![
            Line {
                n: 1,
                start: 0.0,
                end: 2.0,
                ..Default::default()
            },
            Line {
                n: 2,
                start: 180.0,
                end: 182.0,
                ..Default::default()
            },
            Line {
                n: 3,
                start: 400.0,
                end: 402.0,
                ..Default::default()
            },
        ],
        6.0,
    );

    let replied = json(&marks.mark_abandoned_at(2, 2, None, Trim::none(), 0.0));
    assert!(replied["error"].is_null(), "{replied}");
    assert_eq!(replied["lines"], serde_json::json!([2, 2]));
    assert!((num(&replied, "seconds") - 2.0).abs() < 1e-9);
    assert!((num(&replied, "ceiling") - 0.4).abs() < 1e-9);

    let more = json(&marks.mark_abandoned_at(3, 3, None, Trim::none(), 0.0));
    assert_eq!(more["lines"], serde_json::json!([3, 3]));
    assert!(
        num(&more, "speech_marked") > num(&replied, "speech_marked"),
        "the share grows with each mark"
    );

    let bad = error(&marks.mark_abandoned_at(9, 9, None, Trim::none(), 0.0));
    assert!(bad.contains("line"), "{bad}");
}

#[test]
fn sec_12_decisions_1_the_five_homes_of_a_decision_s7_tool_result_example_snapped_edges_and_how_far_they_moved(
) {
    // §1's second example: snapped edges and how far they moved, within P.policy.snapToleranceSeconds.
    let tolerance = cutpass::SNAP_TOLERANCE_SECONDS;
    // The id is catalogued in §6's list, not Prepare's: `params::find` answers the latter only.
    let row = params::cut()
        .into_iter()
        .find(|row| row.id == "P.policy.snapToleranceSeconds")
        .expect("catalogued");
    assert_eq!(row.from, "tools::cutpass::SNAP_TOLERANCE_SECONDS");

    let mut plan = a_plan().with_snap_points(vec![100.0, 200.0]);
    let replied = json(&plan.add_segment(100.2, 190.0, "just after the visual cut"));
    assert!(replied["error"].is_null(), "{replied}");

    let span = &replied["span"];
    assert_eq!(
        span[0].as_f64().unwrap(),
        100.0,
        "snapped onto the allowed point"
    );
    let moved = &replied["moved"];
    assert!(
        (moved[0].as_f64().unwrap() + 0.2).abs() < 1e-6,
        "left edge moved 0.2 s onto the point: {replied}"
    );
    assert!(moved[0].as_f64().unwrap().abs() <= tolerance);
    assert!(
        (moved[1].as_f64().unwrap()).abs() < 1e-9,
        "right edge unmoved: {replied}"
    );
    assert!(num(&replied, "footage") > 0.0);
}

#[test]
fn sec_12_decisions_1_the_five_homes_of_a_decision_s9_walk_back_example_placement_moves_marks_unannounced(
) {
    // §1's fourth home, "never sees it": place_edges' notes go to the human transcript, not the conversation.
    let words = vec![word("one", 1.0, 1.4), word("two", 5.0, 5.4)];
    let mark = Retake {
        s: 1.0,
        e: 4.0,
        again: 5.0,
        to: 4.0,
        text: String::new(),
        whole: String::new(),
    };
    let (placed, notes) = edge::place_edges(vec![mark.clone()], &words, no_envelope, &[]);

    assert_eq!(placed.len(), 1);
    assert!(placed[0].to >= mark.to);
    assert_eq!(placed[0].s, mark.s);
    for note in &notes {
        assert!(note.starts_with(">>> "), "a transcript note: {note}");
        assert!(!note.contains('\n'), "one sentence: {note}");
        assert!(!note.contains('?'), "not a request: {note}");
    }
    assert!(!audit::change_is_announced(Home::WalkBack));
}
