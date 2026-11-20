//! F6.1 with §09 §5: a tool's answer is held to P.machine.promptMaxChars before it joins the conversation, so one
//! oversized read is refused to the MODEL (which can ask for less) rather than refusing the next request and
//! costing the job its answer.
//!
//! 11-scaling, 2026-11-20: the `youtube` call's first round was 85 721 chars; the model asked for `get_context` and
//! `get_lines`, `get_context` handed back the 44 637-char User Context the request already carried, the second
//! round came to 132 837 chars, was refused before it went out, and Produce wrote no upload text and no thumbnail.

use std::cell::RefCell;

use naivepost::exchanges::{Message, Mode, Part};
use naivepost::llm_budget::{self, PROMPT_MAX_CHARS};
use naivepost::tool_loop;
use naivepost::tools;

use crate::common;

fn text(role: &str, chars: usize) -> Message {
    Message {
        role: role.to_string(),
        parts: vec![Part::Text("x".repeat(chars))],
    }
}

/// The conversation as 11-scaling's upload text started it: the system message and the brief with the context.
fn opening() -> Vec<Message> {
    vec![text("system", 7_439), text("user", 78_282)]
}

fn turn(calls: Vec<naivepost::exchanges::ToolCall>) -> tool_loop::Turn {
    tool_loop::Turn {
        content: String::new(),
        calls,
        finish: false,
    }
}

/// Drives the loop: round 1 asks for `calls`, round 2 records the request it would send and ends with an answer.
fn second_round(
    calls: Vec<naivepost::exchanges::ToolCall>,
    answer: impl Fn(&naivepost::exchanges::ToolCall) -> String,
) -> (Vec<Message>, tool_loop::Run) {
    let sent = RefCell::new(Vec::new());
    let mut round = 0;
    let run = tool_loop::run(
        "youtube",
        opening(),
        &[],
        |conversation, _| {
            round += 1;
            if round == 1 {
                return Ok(turn(calls.clone()));
            }
            *sent.borrow_mut() = conversation.to_vec();
            // The one door every chat body is built through: what it refuses never goes out.
            naivepost::llm_request::body("youtube", "m", conversation, Mode::Thinking, None, true)?;
            Ok(tool_loop::Turn {
                content: "TITLE: t\n\nTHUMBNAIL: frame: clip 1 +2\n\nThe description.".to_string(),
                calls: Vec::new(),
                finish: true,
            })
        },
        |asked| answer(asked),
    );
    (sent.into_inner(), run)
}

/// What the model's own turn takes of the request: the calls it made go back with it.
fn called(calls: &[naivepost::exchanges::ToolCall]) -> usize {
    calls
        .iter()
        .map(|call| call.name.chars().count() + call.args.chars().count())
        .sum()
}

fn result_of(sent: &[Message], index: usize) -> String {
    match &sent[index].parts[0] {
        Part::Text(text) => text.clone(),
        _ => panic!("a tool answer is text"),
    }
}

#[test]
fn f6_1_budget_s1_a_context_read_with_no_room_is_refused_to_the_model_and_the_run_still_answers() {
    let context = "c".repeat(44_637);
    let lines = "l".repeat(2_091);
    let calls = vec![
        common::call("get_context", "{}"),
        common::call("get_lines", r#"{"from": 1, "to": 60}"#),
    ];
    let left = PROMPT_MAX_CHARS - 7_439 - 78_282 - called(&calls);
    let (sent, run) = second_round(calls, |asked| {
        if asked.name == "get_context" {
            context.clone()
        } else {
            lines.clone()
        }
    });
    assert!(
        !sent.is_empty(),
        "the second round went out: {:?}",
        run.logs
    );
    assert!(
        llm_budget::chars(&sent) <= PROMPT_MAX_CHARS,
        "the second round fits: {} chars",
        llm_budget::chars(&sent)
    );
    assert_eq!(
        run.outcome,
        tool_loop::Outcome::Finished {
            asked_finish: false
        },
        "the job got its answer: {:?}",
        run.logs
    );
    // [system, user, assistant, get_context's answer, get_lines' answer]
    let refused = result_of(&sent, 3);
    assert_eq!(
        refused,
        tools::error(&format!(
            "get_context's answer is 44637 characters and the request has room for {left} more -- the User Context is already \
             in this conversation, in its first messages: read it there"
        )),
        "the model is told why, with both sizes, and where the context already is"
    );
    assert_eq!(
        result_of(&sent, 4),
        lines,
        "the read that fits goes back whole"
    );
    let asked: Vec<(String, String)> = sent[2]
        .parts
        .iter()
        .filter_map(|part| match part {
            Part::Call { name, args } => Some((name.clone(), args.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        asked,
        [
            ("get_context".to_string(), "{}".to_string()),
            (
                "get_lines".to_string(),
                r#"{"from": 1, "to": 60}"#.to_string()
            ),
        ],
        "the model's turn goes back with the calls it made, in order"
    );
    assert!(
        run.logs.contains(&format!(
            ">>> youtube: get_context's answer (44637 chars) has no room in the request ({left} chars left) -- the \
             model was told to ask for less"
        )),
        "one line says so: {:?}",
        run.logs
    );
}

#[test]
fn f6_1_budget_s2_a_range_read_with_no_room_is_told_to_ask_for_a_narrower_range() {
    let calls = vec![common::call("get_lines", r#"{"from": 0, "to": 9999}"#)];
    let left = PROMPT_MAX_CHARS - 7_439 - 78_282 - called(&calls);
    let (sent, run) = second_round(calls, |_| "l".repeat(left + 1));
    assert_eq!(
        result_of(&sent, 3),
        tools::error(&format!(
            "get_lines's answer is {} characters and the request has room for {left} more -- ask for less: a narrower \
             from/to, or one thing at a time",
            left + 1
        ))
    );
    assert!(llm_budget::chars(&sent) <= PROMPT_MAX_CHARS);
    assert!(matches!(run.outcome, tool_loop::Outcome::Finished { .. }));
}

#[test]
fn f6_1_budget_s3_an_answer_that_exactly_fills_the_room_goes_back_whole() {
    let calls = vec![common::call("get_lines", r#"{"from": 0, "to": 9999}"#)];
    let left = PROMPT_MAX_CHARS - 7_439 - 78_282 - called(&calls);
    let whole = "l".repeat(left);
    let (sent, run) = second_round(calls, |_| whole.clone());
    assert_eq!(result_of(&sent, 3), whole);
    assert_eq!(llm_budget::chars(&sent), PROMPT_MAX_CHARS);
    assert!(
        !run.logs.iter().any(|line| line.contains("has no room")),
        "nothing to say: {:?}",
        run.logs
    );
}
