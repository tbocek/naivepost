//! §12-decisions#1: the homes of a decision, each driven through the code that owns it. If the app changes what
//! the model said, the model hears about it; the one exception, the walk-back, must pass the audit.

use naivepost::cut_effect_decisions::Candidate;
use naivepost::decision_audit::{self, Home};
use naivepost::exchanges::ToolCall;
use naivepost::suggest;
use naivepost::tool_loop::{self, Turn};
use naivepost::tools::{self, cutpass, Tool};
use naivepost::ui;
use std::cell::RefCell;
use std::rc::Rc;

/// `finish_cut` sets `finish`, as the live reply parser decides it.
fn turn(calls: Vec<(&str, &str)>) -> Turn {
    let parsed: Vec<ToolCall> = calls
        .into_iter()
        .map(|(name, args)| ToolCall {
            name: name.to_string(),
            args: args.to_string(),
            result: String::new(),
        })
        .collect();
    Turn {
        content: String::new(),
        finish: parsed.iter().any(|call| call.name == "finish_cut"),
        calls: parsed,
    }
}

/// Every `tool` message's text, without the trailing `cut_status` rounds this harness keeps feeding.
fn fed_back(run: &tool_loop::Run) -> Vec<String> {
    run.messages
        .iter()
        .filter(|message| message.role == "tool")
        .flat_map(|message| message.parts.iter())
        .map(|part| match part {
            naivepost::exchanges::Part::Text(text) => text.clone(),
            _ => String::new(),
        })
        .collect()
}

/// Word edges to snap onto, so `add_segment` really moves an edge.
fn plan() -> cutpass::Plan {
    cutpass::Plan::new(600.0, 300.0).with_snap_points(vec![10.4, 19.6])
}

fn offered() -> Vec<Tool> {
    tools::offered(naivepost::roles::Job::ModelCut)
}

/// Answers each call as the live cut step does (`cut_suggest_model_run::answer_call`); the model is a closure.
fn loop_over(turns: Vec<Turn>) -> tool_loop::Run {
    let queue = Rc::new(RefCell::new(turns.into_iter()));
    let mut plan = plan();
    tool_loop::run(
        "cut",
        Vec::new(),
        &offered(),
        {
            let queue = queue.clone();
            move |_messages, _tools| {
                Ok(queue
                    .borrow_mut()
                    .next()
                    .unwrap_or_else(|| turn(vec![("cut_status", "{}")])))
            }
        },
        |call| ui::cut_suggest_model_run::answer_call(&mut plan, call),
    )
}

/// Row 1: the model states the decision in its own arguments and hears nothing back about what it meant.
#[test]
fn sec_12_decisions_1_the_five_homes_of_a_decision_s1_tool_argument_home_states_it() {
    let mut plan = plan();
    let answer = ui::cut_suggest_model_run::answer_call(
        &mut plan,
        &ToolCall {
            name: "add_segment".to_string(),
            args: r#"{"start": 10.0, "end": 20.0, "why": "the intro"}"#.to_string(),
            result: String::new(),
        },
    );
    assert!(
        !answer.contains("\"error\""),
        "an error would mean the arguments were refused: {answer}"
    );
    let kept = &plan.segments()[0];
    assert_eq!(
        kept.why, "the intro",
        "the model's own words travel into the plan"
    );
    assert!(
        (kept.start - 10.0).abs() <= cutpass::SNAP_TOLERANCE_SECONDS
            && (kept.end - 20.0).abs() <= cutpass::SNAP_TOLERANCE_SECONDS,
        "the seconds it named are the seconds it got, within the bound: {:?}",
        (kept.start, kept.end)
    );
}

/// Row 2: the snapped span and how far each edge moved go back to the model, per item.
#[test]
fn sec_12_decisions_1_the_five_homes_of_a_decision_s2_tool_result_home_announces_what_the_app_made_of_it(
) {
    assert!(decision_audit::change_is_announced(Home::ToolResult));
    assert!(Home::ToolResult.may_act_in_same_conversation());

    // 10.0 / 20.0 asked; the snap points sit at 10.4 and 19.6, so both edges move and the result must say so.
    let run = loop_over(vec![
        turn(vec![("add_segment", r#"{"start": 10.0, "end": 20.0}"#)]),
        turn(vec![]),
    ]);
    let answers = fed_back(&run);
    // The first answer is about the asked segment; later rounds answered `cut_status`/`finish_cut`.
    assert!(
        answers
            .iter()
            .any(|answer| answer.contains("\"span\"") && answer.contains("\"moved\"")),
        "the snapped span and the moves went back to the model: {answers:?}"
    );
    let told: serde_json::Value = serde_json::from_str(&answers[0]).expect("a tool answer is JSON");
    assert_eq!(
        told["span"].as_array().expect("span").len(),
        2,
        "the edges as placed: {told}"
    );
    let span = told["span"].as_array().unwrap();
    assert_eq!(
        span[0].as_f64(),
        Some(10.4),
        "the start snapped to the word edge"
    );
    assert_eq!(
        span[1].as_f64(),
        Some(19.6),
        "the end snapped to the word edge"
    );
    let moved = told["moved"].as_array().expect("moved");
    assert!(
        (moved[0].as_f64().unwrap() - 0.4).abs() < 1e-9
            && (moved[1].as_f64().unwrap() + 0.4).abs() < 1e-9,
        "how far each edge moved is on the wire: {moved:?}"
    );
    assert!(
        run.announced.contains(&Home::ToolResult.label()),
        "the loop records that it announced through the tool-result home: {:?}",
        run.announced
    );
}

/// Row 3: at `finish` the model hears what is wrong with the whole: here a cut under the target's floor.
#[test]
fn sec_12_decisions_1_the_five_homes_of_a_decision_s3_finish_answer_home_says_whats_still_wrong() {
    assert!(decision_audit::change_is_announced(Home::FinishAnswer));
    assert_eq!(Home::FinishAnswer.scope(), "the whole answer");

    // Too little footage is a verdict on the set, so §1 puts it at `finish`, not per item.
    let run = loop_over(vec![
        turn(vec![("add_segment", r#"{"start": 10.0, "end": 20.0}"#)]),
        turn(vec![("finish_cut", "{}")]),
    ]);
    let answers = fed_back(&run);
    let verdict = answers.last().expect("the finish answer");
    let told: serde_json::Value = serde_json::from_str(verdict).expect("a tool answer is JSON");
    let why = told["error"].as_str().unwrap_or_default();
    assert!(
        !why.is_empty(),
        "a refused finish must say what is still wrong: {verdict}"
    );
    assert!(
        why.contains("segments") || why.contains("kept"),
        "the complaint is about the whole cut: {why}"
    );
    assert_eq!(
        run.outcome,
        tool_loop::Outcome::Finished {
            asked_finish: false
        },
        "the model called finish itself, so this run did not need asking"
    );
    assert!(
        run.announced.contains(&Home::FinishAnswer.label()),
        "the loop records that the whole-cut verdict went back: {:?}",
        run.announced
    );
}

/// Row 4: the walk-back the model never sees is admitted only when mechanical, explainable and visible.
#[test]
fn sec_12_decisions_1_the_five_homes_of_a_decision_s4_walk_back_is_audited_and_never_shown() {
    assert!(!decision_audit::change_is_announced(Home::WalkBack));

    // Admitted: placed from real word edges, so every move is inside the bound.
    let walked = suggest::Walk {
        talked: vec![(10.4, 19.6)],
        silences: vec![(30.0, 40.0)],
        snap_points: vec![(10.4, Candidate::WordEdge), (19.6, Candidate::WordEdge)],
        marks: vec![],
        words: Vec::new(),
    };
    assert_eq!(
        suggest::walk_back_audit(&walked),
        Ok(Home::WalkBack.label()),
        "a bounded, stated, visible walk-back may run unseen"
    );
    let applied = suggest::apply(&[(10.0, 20.0)], &[], &[], &walked);
    assert_eq!(applied.log.len(), 3, "{:?}", applied.log);
    assert!(
        applied.log[0].starts_with(">>> suggested"),
        "{:?}",
        applied.log
    );

    // Refused: nothing to place from, so the change would be invisible and unaccountable (§1 sends it to `finish`).
    let blind = suggest::Walk {
        talked: vec![(10.4, 19.6)],
        silences: vec![],
        snap_points: vec![],
        marks: vec![],
        words: Vec::new(),
    };
    let why =
        suggest::walk_back_audit(&blind).expect_err("a walk with no snap points cannot run unseen");
    assert!(
        why.contains("leaves nothing on screen afterwards") && why.contains("`finish`"),
        "the refusal names the failed property and where such a change belongs: {why}"
    );
    let untouched = suggest::apply(&[(10.0, 20.0)], &[], &[], &blind);
    assert!(
        untouched.segs.is_empty(),
        "a refused walk-back places no cut"
    );
    assert_eq!(untouched.log, vec![format!("!!! {why}")]);

    // When the budget runs out, the line names the home the model's news should have travelled in.
    let exhausted = tool_loop::unannounced_calls_log("cut", 2);
    assert!(
        exhausted.contains(Home::ToolResult.label())
            && exhausted.contains(Home::ToolResult.scope()),
        "the line says which home stayed silent: {exhausted}"
    );
}
