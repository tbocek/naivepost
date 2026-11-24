// §09 §5: "the model called X" names what the model called in THIS reply. With no call in the reply the record holds
// the request's own tool results, which have no name: 11-news (2026-11-21) logged "speed: the model called  ×10" over
// an empty answer.

use naivepost::exchanges::{self, Call, Mode, ToolCall};

fn call(reply: &str, calls: Vec<ToolCall>) -> Call {
    Call {
        step: "speed".into(),
        model: "m".into(),
        mode: Mode::Execute,
        took_secs: 0,
        thinking_secs: None,
        messages: Vec::new(),
        reply: reply.into(),
        reasoning: None,
        tool_calls: calls,
        cut_off: false,
        error: None,
    }
}

fn nameless() -> ToolCall {
    ToolCall {
        name: String::new(),
        args: String::new(),
        result: "{\"ok\":true}".into(),
    }
}

#[test]
fn s5_an_empty_answer_is_said_as_one_not_as_nameless_calls() {
    let lines = exchanges::log_lines(&call("", vec![nameless(); 10]));
    assert!(
        !lines.iter().any(|line| line.contains("the model called")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("answered nothing at all")),
        "{lines:?}"
    );
}

#[test]
fn s5_the_model_s_own_calls_are_still_named() {
    let made = ToolCall {
        name: "set_clip_speed".into(),
        args: "{}".into(),
        result: String::new(),
    };
    let lines = exchanges::log_lines(&call("", vec![made.clone(), made]));
    assert!(
        lines
            .iter()
            .any(|line| line.contains("the model called set_clip_speed \u{d7}2")),
        "{lines:?}"
    );
}
