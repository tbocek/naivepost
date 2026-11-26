//! F6.1 the tool protocol (09-llm-and-tools §2): plain state and pure functions over two closures.

use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::decision_audit;
use crate::degraded::{self, ToolsFallback};
use crate::exchanges::{Message, Part, ToolCall};
use crate::llm_budget;
use crate::roles;
use crate::tools::{self, Tool};

pub const ARGS_PREVIEW_BYTES: usize = 60;

/// §2 S3's one sentence, asked once; the next round is taken as finished whatever it says.
pub const FINISH_NUDGE: &str = "Call finish when you are done, or continue with the tools.";

/// A tool with no description from its owning section is offered name-only rather than given an invented one.
pub fn schemas(offered: &[Tool], describe: &dyn Fn(&Tool) -> Option<&'static str>) -> Vec<Value> {
    offered
        .iter()
        .map(|tool| {
            let mut schema = json!({
                "type": "function",
                "function": { "name": tool.name(), "parameters": tool.parameters() }
            });
            if let Some(text) = describe(tool) {
                schema["function"]["description"] = json!(text);
            }
            schema
        })
        .collect()
}

pub fn args_preview(args: &str) -> String {
    if args.len() <= ARGS_PREVIEW_BYTES {
        return args.to_string();
    }
    // Walk back to a UTF-8 boundary: slicing at 60 would panic mid-character.
    let mut cut = ARGS_PREVIEW_BYTES;
    while cut > 0 && !args.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}…", &args[..cut])
}

pub fn call_preview(call: &ToolCall) -> String {
    format!("{}{}", call.name, args_preview(&call.args))
}

pub fn same_calls(previous: &[ToolCall], calls: &[ToolCall]) -> bool {
    previous.len() == calls.len()
        && previous
            .iter()
            .zip(calls.iter())
            .all(|(was, now)| was.name == now.name && was.args == now.args)
}

/// §2 S2 verbatim; an identical set to last round's says so instead (a model stuck in a loop).
pub fn round_log(step: &str, round: u32, calls: &[ToolCall], repeats: bool) -> String {
    let asked = calls
        .iter()
        .map(call_preview)
        .collect::<Vec<String>>()
        .join(", ");
    if repeats {
        return format!(
            ">>> {step}: round {round} of {} \u{2014} asks for the same thing again \u{2014} {asked}",
            roles::TOOL_ROUNDS
        );
    }
    format!(
        ">>> {step}: round {round} of {} \u{2014} the model asked for {asked}",
        roles::TOOL_ROUNDS
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    RunTools,
    Finished,
    AskFinish,
}

/// S3: calls run; `finish` completes; the first quiet round gets [`FINISH_NUDGE`] once, the next is finished.
pub fn after_round(calls: &[ToolCall], finish_called: bool, silent_rounds: u32) -> Next {
    if !calls.is_empty() {
        return Next::RunTools;
    }
    if finish_called {
        return Next::Finished;
    }
    if tools::asked_to_finish(silent_rounds + 1) {
        return Next::AskFinish;
    }
    Next::Finished
}

/// §2: the last round's calls must not run only to have their results thrown away.
pub fn runs_tools(round: u32) -> bool {
    !tools::rounds_exhausted(round)
}

pub fn exhausted(step: &str) -> String {
    format!(
        "!!! {step}: still calling tools after {} rounds \u{2014} the step gets no answer from this call",
        roles::TOOL_ROUNDS
    )
}

#[derive(Debug, Default, Clone)]
pub struct Refused {
    servers: BTreeSet<String>,
}

impl Refused {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn remember(&mut self, server: &str) {
        self.servers.insert(server.to_string());
    }

    pub fn server(&self, server: &str) -> bool {
        self.servers.contains(server)
    }
}

/// S5: a non-stop error on round 0 refuses `tools` ([`degraded::tools_fallback`]); asked again without, once.
pub fn retry_without_tools(error: &str, round: u32, already_refused: bool) -> bool {
    if already_refused {
        return false;
    }
    matches!(
        degraded::tools_fallback(error, round),
        ToolsFallback::RunAsOneJsonAnswer
    ) && degraded::tools_refused(error)
}

pub fn refused_log(step: &str, error: &str) -> String {
    format!(">>> {step}: the server refused the request with tools ({error}) -- asked again without them")
}

pub fn tool_result(call: &ToolCall) -> String {
    if call.result.is_empty() {
        return tools::error("the tool returned nothing");
    }
    call.result.clone()
}

pub fn call_note(call: &ToolCall) -> String {
    format!("[tool call {}({})]", call.name, args_preview(&call.args))
}

/// One per call, in the order asked: a reply naming answers by position reads them wrongly if shuffled.
pub fn tool_message(call: &ToolCall) -> Message {
    Message {
        role: "tool".to_string(),
        parts: vec![Part::Text(tool_result(call))],
    }
}

/// §09 §5: an answer longer than `room`, as the model's error and the log line; `None` when it fits.
pub fn no_room(step: &str, call: &ToolCall, room: usize) -> Option<(String, String)> {
    let size = tool_result(call).chars().count();
    if size <= room {
        return None;
    }
    let instead = if call.name == Tool::GetContext.name() {
        "the User Context is already in this conversation, in its first messages: read it there"
    } else {
        "ask for less: a narrower from/to, or one thing at a time"
    };
    let refusal = tools::error(&format!(
        "{}'s answer is {size} characters and the request has room for {room} more -- {instead}",
        call.name
    ));
    let line = format!(
        ">>> {step}: {}'s answer ({size} chars) has no room in the request ({room} chars left) -- the model was told \
         to ask for less",
        call.name
    );
    Some((refusal, line))
}

/// What the model said (an empty text part keeps the turn) and its calls, so the next round knows what it asked.
pub fn assistant_turn(turn: &Turn) -> Message {
    let mut parts = vec![Part::Text(turn.content.clone())];
    parts.extend(turn.calls.iter().map(|call| Part::Call {
        name: call.name.clone(),
        args: call.args.clone(),
    }));
    Message {
        role: "assistant".to_string(),
        parts,
    }
}

#[derive(Debug, Clone, Default)]
pub struct Turn {
    pub content: String,
    pub calls: Vec<ToolCall>,
    pub finish: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Finished {
        asked_finish: bool,
    },
    Exhausted,
    /// §2 S8: no answer (server down, refusing, or ⏹), with the ask's own sentence; the caller says it once.
    Failed(String),
}

pub fn failed_log(step: &str, why: &str) -> String {
    format!("!!! {step}: the call failed -- {why}")
}

#[derive(Debug, Clone)]
pub struct Run {
    pub messages: Vec<Message>,
    pub logs: Vec<String>,
    pub notes: Vec<String>,
    pub outcome: Outcome,
    pub announced: Vec<&'static str>,
}

pub fn unannounced_calls_log(step: &str, unrun: usize) -> String {
    let home = decision_audit::Home::ToolResult;
    if !decision_audit::change_is_announced(home) {
        return format!(">>> {step}: {unrun} call(s) not run");
    }
    format!(
        ">>> {step}: {unrun} call(s) not run \u{2014} their {} ({}) was never sent back to the model",
        home.label(),
        home.scope()
    )
}

impl Run {}

/// F6.1's loop up to [`roles::TOOL_ROUNDS`]; an `ask` error ends it as [`Outcome::Failed`] for the caller to say.
pub fn run(
    step: &str,
    messages: Vec<Message>,
    offered: &[Tool],
    ask: impl FnMut(&[Message], &[Tool]) -> Result<Turn, String>,
    call: impl FnMut(&ToolCall) -> String,
) -> Run {
    run_saying(step, messages, offered, ask, call, &mut |_| {})
}

pub fn run_saying(
    step: &str,
    messages: Vec<Message>,
    offered: &[Tool],
    mut ask: impl FnMut(&[Message], &[Tool]) -> Result<Turn, String>,
    mut call: impl FnMut(&ToolCall) -> String,
    say: &mut dyn FnMut(&str),
) -> Run {
    let mut run = Run {
        messages,
        logs: Vec::new(),
        notes: Vec::new(),
        outcome: Outcome::Exhausted,
        announced: Vec::new(),
    };
    let mut log = |run: &mut Run, line: String| {
        say(&line);
        run.logs.push(line);
    };
    let mut silent_rounds = 0u32;
    let mut asked_finish = false;
    let mut previous: Vec<ToolCall> = Vec::new();

    for round in 1..=roles::TOOL_ROUNDS + 1 {
        let turn = match ask(&run.messages, offered) {
            Ok(turn) => turn,
            // S5 is the caller's to honour; S8: stop with the ask's own sentence, not `Exhausted`.
            Err(why) => {
                run.outcome = Outcome::Failed(why);
                return run;
            }
        };

        // S3's end is the `finish` call: a round may ask for work and finish at once, so it ends after its calls run.
        let closed = turn.finish
            || turn
                .calls
                .iter()
                .any(|call| call.name == Tool::Finish.name());

        if turn.calls.is_empty() {
            if turn.finish {
                run.outcome = Outcome::Finished {
                    asked_finish: false,
                };
                return run;
            }
            match after_round(&turn.calls, false, silent_rounds) {
                Next::Finished => {
                    run.outcome = Outcome::Finished { asked_finish };
                    return run;
                }
                Next::AskFinish => {
                    // Counted before the nudge, so a second quiet round falls through to Finished.
                    silent_rounds += 1;
                    asked_finish = true;
                    let finish_home = decision_audit::Home::FinishAnswer;
                    if decision_audit::change_is_announced(finish_home)
                        && finish_home.may_act_in_same_conversation()
                    {
                        run.messages.push(assistant_turn(&turn));
                        run.messages.push(Message {
                            role: "user".to_string(),
                            parts: vec![Part::Text(FINISH_NUDGE.to_string())],
                        });
                        log(&mut run, format!(">>> {step}: {FINISH_NUDGE}"));
                        note_home(&mut run.announced, finish_home);
                    }
                }
                Next::RunTools => unreachable_run(&mut run.logs, "a round with no calls"),
            }
            continue;
        }

        if !runs_tools(round) {
            log(&mut run, exhausted(step));
            // The model must not be left holding calls it never heard about, when the audit says so.
            if decision_audit::change_is_announced(decision_audit::Home::ToolResult) {
                log(&mut run, unannounced_calls_log(step, turn.calls.len()));
            }
            run.outcome = Outcome::Exhausted;
            return run;
        }

        let repeats = same_calls(&previous, &turn.calls);
        log(&mut run, round_log(step, round, &turn.calls, repeats));
        run.messages.push(assistant_turn(&turn));
        // A `finish` its own checks refused does not end the run: the model hears why and goes on.
        let mut finish_refused = false;
        for asked in &turn.calls {
            let mut done = asked.clone();
            done.result = call(asked);
            if asked.name == Tool::Finish.name() && is_refusal(&done.result) {
                finish_refused = true;
            }
            // §09 §5: refused to the model here rather than overflowing the next request (P.machine.promptMaxChars).
            let room =
                llm_budget::PROMPT_MAX_CHARS.saturating_sub(llm_budget::chars(&run.messages));
            if let Some((refusal, line)) = no_room(step, &done, room) {
                done.result = refusal;
                log(&mut run, line);
            }
            run.notes.push(call_note(&done));
            run.messages.push(tool_message(&done));
            note_home(&mut run.announced, decision_audit::Home::ToolResult);
        }
        previous = turn.calls;
        silent_rounds = 0;
        if closed && !finish_refused {
            note_home(&mut run.announced, decision_audit::Home::FinishAnswer);
            run.outcome = Outcome::Finished {
                asked_finish: false,
            };
            return run;
        }
    }

    log(&mut run, exhausted(step));
    run.outcome = Outcome::Exhausted;
    run
}

fn is_refusal(result: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(result)
        .ok()
        .is_some_and(|value| value.get("error").is_some_and(serde_json::Value::is_string))
}

pub fn note_home(announced: &mut Vec<&'static str>, home: decision_audit::Home) {
    let label = home.label();
    if !announced.contains(&label) {
        announced.push(label);
    }
}

/// A branch the spec does not have. Logged rather than panicked on: a dead tool loop takes the whole run with it.
fn unreachable_run(logs: &mut Vec<String>, where_: &str) {
    logs.push(format!(
        ">>> tool loop reached a round it should not have: {where_}"
    ));
}
