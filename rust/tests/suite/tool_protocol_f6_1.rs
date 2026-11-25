//! F6.1, 09 §2 the tool protocol, checked against `naivepost::tool_loop` one step at a time with closures
//! returning canned turns. The round budget is `P.eng.llmToolRounds` ([`naivepost::roles::TOOL_ROUNDS`]).

use std::cell::Cell;
use std::collections::BTreeMap;

use naivepost::exchanges::{self, Call, Mode, Part, ToolCall};
use naivepost::roles;
use naivepost::tool_loop;
use naivepost::tools::{self, Tool};

use crate::common;

fn turn(content: &str, calls: Vec<ToolCall>, finish: bool) -> tool_loop::Turn {
    tool_loop::Turn {
        content: content.to_string(),
        calls,
        finish,
    }
}

fn asked(round: u32, step: &str, what: &str) -> String {
    format!(
        ">>> {step}: round {round} of {} \u{2014} the model asked for {what}",
        roles::TOOL_ROUNDS
    )
}

#[test]
fn f6_1_s1_offer_the_jobs_tools_with_schemas() {
    // An empty offer sends no `tools` field (§1); an empty array would be a different claim.
    assert!(tool_loop::schemas(&[], &|_| None).is_empty());

    let offered = tools::offered(roles::Job::ModelCut);
    assert!(!offered.is_empty(), "the cut job is offered tools");
    let schemas = tool_loop::schemas(&offered, &|_| None);
    assert_eq!(schemas.len(), offered.len());
    for (index, schema) in schemas.iter().enumerate() {
        assert_eq!(schema["type"], serde_json::json!("function"));
        assert_eq!(
            schema["function"]["name"],
            serde_json::json!(offered[index].name())
        );
        assert!(schema["function"].get("description").is_none(), "{schema}");
    }

    // The hook answers per tool, so §2's web tools carry prompts/tools.md while a job tool waits for its own row.
    let described = tool_loop::schemas(&offered, &|tool| match tool {
        Tool::WebSearch => Some("Look up a fact".to_string().leak()),
        _ => None,
    });
    let search = &described[offered
        .iter()
        .position(|t| *t == Tool::WebSearch)
        .expect("web_search is offered")];
    assert_eq!(
        search["function"]["description"],
        serde_json::json!("Look up a fact")
    );

    for job in [
        roles::Job::ModelCut,
        roles::Job::Narrate,
        roles::Job::UploadText,
    ] {
        let list = tools::offered(job);
        assert!(
            list.contains(&Tool::WebSearch) && list.contains(&Tool::WebRead),
            "{job:?}"
        );
    }
}

#[test]
fn f6_1_s2_round_log() {
    // ">>> <step>: round i of 8 — the model asked for name{args}" — em dash, arguments directly after the name.
    let line = tool_loop::round_log(
        "suggest",
        2,
        &[common::call("get_lines", "{\"from\":1,\"to\":9}")],
        false,
    );
    assert_eq!(
        line,
        ">>> suggest: round 2 of 8 \u{2014} the model asked for get_lines{\"from\":1,\"to\":9}"
    );
    assert!(
        line.contains(&format!("of {}", roles::TOOL_ROUNDS)),
        "{line}"
    );

    let two = tool_loop::round_log(
        "narrate",
        1,
        &[
            common::call("get_lines", "{}"),
            common::call("web_search", "{\"broad\":\"x\"}"),
        ],
        false,
    );
    assert_eq!(
        two,
        asked(1, "narrate", "get_lines{}, web_search{\"broad\":\"x\"}")
    );

    let repeat = tool_loop::round_log("suggest", 3, &[common::call("get_lines", "{}")], true);
    assert!(repeat.contains("asks for the same thing again"), "{repeat}");
    assert!(!repeat.contains("the model asked for"), "{repeat}");

    let previous = vec![common::call("get_lines", "{\"from\":1}")];
    assert!(tool_loop::same_calls(
        &previous,
        &[common::call("get_lines", "{\"from\":1}")]
    ));
    assert!(!tool_loop::same_calls(
        &previous,
        &[common::call("get_lines", "{\"from\":2}")]
    ));
    assert!(
        !tool_loop::same_calls(
            &previous,
            &[
                common::call("get_lines", "{\"from\":1}"),
                common::call("finish", "{}")
            ]
        ),
        "one more call is not the same set"
    );
    // A round that called nothing takes the S3 branch, so the comparison carries no special case for it.
    assert!(
        tool_loop::same_calls(&[], &[]),
        "never reached by the loop: a quiet round has already branched off"
    );
}

#[test]
fn f6_1_s2_arguments_preview() {
    // An ellipsis after text that was never cut would lie about the model.
    let short = "{\"from\":1,\"to\":9}";
    assert_eq!(tool_loop::args_preview(short), short);
    let exact = "x".repeat(tool_loop::ARGS_PREVIEW_BYTES);
    assert_eq!(
        tool_loop::args_preview(&exact),
        exact,
        "exactly at the cap is not cut"
    );

    // Past it, 60 bytes plus the ellipsis: the cap counts bytes.
    let long = "y".repeat(tool_loop::ARGS_PREVIEW_BYTES + 40);
    let cut = tool_loop::args_preview(&long);
    assert!(cut.ends_with('\u{2026}'), "{cut}");
    assert_eq!(
        cut.len(),
        tool_loop::ARGS_PREVIEW_BYTES + '\u{2026}'.len_utf8()
    );

    // Slicing at exactly 60 bytes would panic mid-character.
    let multibyte = "\u{00e9}".repeat(40); // 2 bytes each: byte 60 is the middle of the 30th letter.
    let cut = tool_loop::args_preview(&multibyte);
    let body = trim_ellipsis(&cut);
    assert!(
        body.len() <= tool_loop::ARGS_PREVIEW_BYTES,
        "{} bytes",
        body.len()
    );
    assert_eq!(
        body.chars().count() * 2,
        body.len(),
        "every letter whole: {body}"
    );
    assert_ne!(
        body.len(),
        tool_loop::ARGS_PREVIEW_BYTES - 1,
        "one byte back would be half a letter"
    );
}

fn trim_ellipsis(text: &str) -> String {
    text.strip_suffix('\u{2026}').unwrap_or(text).to_string()
}

#[test]
fn f6_1_s3_finish_called_completes_the_flow() {
    let asked = Cell::new(0);
    let run = tool_loop::run(
        "suggest",
        vec![],
        &[],
        |_, _| Ok(turn("", vec![common::call("finish", "{}")], true)),
        |_| "ok".to_string(),
    );
    assert_eq!(
        run.outcome,
        tool_loop::Outcome::Finished {
            asked_finish: false
        }
    );
    assert!(
        run.logs
            .iter()
            .all(|line| !line.contains(tool_loop::FINISH_NUDGE)),
        "{}",
        run.logs.join("\n")
    );
    let _ = asked.get();
}

#[test]
fn f6_1_s3_a_quiet_round_is_asked_once_then_taken_as_finished() {
    assert_eq!(
        tool_loop::FINISH_NUDGE,
        "Call finish when you are done, or continue with the tools."
    );

    let asks = Cell::new(0);
    let run = tool_loop::run(
        "narrate",
        vec![],
        &[],
        |_, _| {
            asks.set(asks.get() + 1);
            Ok(turn("the answer I already had", vec![], false))
        },
        |_| String::new(),
    );
    assert_eq!(
        run.outcome,
        tool_loop::Outcome::Finished { asked_finish: true }
    );
    let nudges = run
        .logs
        .iter()
        .filter(|line| line.contains(tool_loop::FINISH_NUDGE))
        .count();
    assert_eq!(
        nudges,
        1,
        "the nudge is asked once: {}",
        run.logs.join("\n")
    );

    let mut three = 0;
    let again = tool_loop::run(
        "narrate",
        vec![],
        &[],
        move |_, _| {
            three += 1;
            if three == 1 {
                return Ok(turn("", vec![], false));
            }
            Ok(turn("still nothing", vec![], false))
        },
        |_| String::new(),
    );
    assert!(matches!(
        again.outcome,
        tool_loop::Outcome::Finished { asked_finish: true }
    ));
    let nudges = again
        .logs
        .iter()
        .filter(|line| line.contains(tool_loop::FINISH_NUDGE))
        .count();
    assert_eq!(nudges, 1, "{}", again.logs.join("\n"));

    assert!(
        !tools::asked_to_finish(0),
        "the first quiet round has not been asked yet"
    );
    let mut round = 0;
    let after = tool_loop::run(
        "narrate",
        vec![],
        &[],
        move |_, _| {
            round += 1;
            if round == 1 {
                return Ok(turn("", vec![], false));
            }
            Ok(turn("", vec![common::call("finish", "{}")], true))
        },
        |_| String::new(),
    );
    assert_eq!(
        after.outcome,
        tool_loop::Outcome::Finished {
            asked_finish: false
        }
    );
}

#[test]
fn f6_1_s4_the_budget_is_spent_before_the_tools_run() {
    assert!(tool_loop::runs_tools(1));
    assert!(tool_loop::runs_tools(roles::TOOL_ROUNDS));
    assert!(!tool_loop::runs_tools(roles::TOOL_ROUNDS + 1));

    let ran = Cell::new(0);
    let run = tool_loop::run(
        "narrate",
        vec![],
        &[],
        |_, _| Ok(turn("", vec![common::call("get_lines", "{}")], false)),
        |_| {
            ran.set(ran.get() + 1);
            "the lines".to_string()
        },
    );
    assert_eq!(run.outcome, tool_loop::Outcome::Exhausted);
    // Only the rounds inside the budget run: the exhausted round's calls are not run and thrown away.
    assert_eq!(
        ran.get(),
        roles::TOOL_ROUNDS as usize,
        "the exhausted round's tools must not run"
    );
    let rounds = run
        .logs
        .iter()
        .filter(|line| line.contains("round "))
        .count();
    assert_eq!(
        rounds,
        roles::TOOL_ROUNDS as usize,
        "{}",
        run.logs.join("\n")
    );

    // §2's line names the number and the step, so a stalled run reads as a budget, not a hang.
    assert_eq!(
        tool_loop::exhausted("narrate"),
        "!!! narrate: still calling tools after 8 rounds \u{2014} the step gets no answer from this call"
    );
    // §2's line is the last; §1 then adds what the model was owed for the calls that could not run.
    assert_eq!(
        run.logs
            .iter()
            .rev()
            .find(|line| line.starts_with("!!!"))
            .expect("the budget line"),
        &tool_loop::exhausted("narrate")
    );

    // `tools::exhausted_log` says the same in other words; the two lines differ.
    assert_ne!(
        tools::exhausted_log("narrate"),
        tool_loop::exhausted("narrate")
    );
    assert_eq!(
        tools::exhausted_log("narrate"),
        "!!! narrate: still calling tools after 8 rounds -- no answer from it"
    );
}

#[test]
fn f6_1_s7_the_page_shows_every_call_and_result() {
    let note = tool_loop::call_note(&common::call("get_lines", "{\"from\":1}"));
    assert_eq!(note, "[tool call get_lines({\"from\":1})]");

    let answered = ToolCall {
        name: "get_lines".to_string(),
        args: "{}".to_string(),
        result: "1\tword".to_string(),
    };
    let message = tool_loop::tool_message(&answered);
    assert_eq!(message.role, "tool");
    assert!(matches!(&message.parts[..], [Part::Text(text)] if text == "1\tword"));

    // A model that names its answers by position reads them wrongly if they arrive shuffled.
    let mut round = 0;
    let run = tool_loop::run(
        "suggest",
        vec![],
        &[],
        move |_, _| {
            round += 1;
            if round == 1 {
                return Ok(turn(
                    "thinking",
                    vec![
                        common::call("get_lines", "{\"a\":1}"),
                        common::call("get_events", "{}"),
                    ],
                    false,
                ));
            }
            Ok(turn("done", vec![common::call("finish", "{}")], true))
        },
        |_| "res".to_string(),
    );
    let roles: Vec<&str> = run
        .messages
        .iter()
        .take(3)
        .map(|message| message.role.as_str())
        .collect();
    assert_eq!(roles, ["assistant", "tool", "tool"], "{roles:?}");
    assert!(
        run.notes
            .iter()
            .any(|line| line == "[tool call get_lines({\"a\":1})]"),
        "{}",
        run.logs.join("\n")
    );
    assert!(
        run.notes
            .iter()
            .any(|line| line == "[tool call get_events({})]"),
        "{}",
        run.logs.join("\n")
    );

    // Writing the page cannot fail the call: a Call carrying these notes still produces its log lines.
    let page = Call {
        step: "suggest".to_string(),
        model: "qwen3".to_string(),
        mode: Mode::Execute,
        took_secs: 3,
        thinking_secs: None,
        messages: run.messages.clone(),
        reply: format!(
            "thinking {}",
            run.notes
                .iter()
                .find(|l| l.starts_with("[tool call"))
                .expect("a note")
        ),
        reasoning: None,
        tool_calls: vec![answered],
        cut_off: false,
        error: None,
    };
    let lines = exchanges::log_lines(&page);
    assert!(
        lines.iter().any(|line| line.contains("went to the LLM")),
        "{lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("failed")),
        "{lines:?}"
    );
    let empty: BTreeMap<String, String> = BTreeMap::new();
    assert!(empty.is_empty());
}
