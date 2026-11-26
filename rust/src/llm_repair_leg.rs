//! §3's content repair on the wire: an answer this app cannot use is asked for again, repaired.

use crate::exchanges::Message;
use crate::llm_request;
use crate::llm_retry;

#[derive(Debug)]
pub struct Repaired {
    /// The chat envelope of the last reply seen: the repaired one when there was one.
    pub body: String,
    pub content_type: String,
}

impl Repaired {
    pub fn reply(&self) -> Result<llm_request::Reply, String> {
        llm_request::reply_from(&self.content_type, &self.body)
    }
}

/// Sends one body and returns what the server wrote: `(content_type, body)`.
pub type Dialer<'a> = &'a dyn Fn(&str) -> Result<(String, String), String>;

pub type Builder<'a> = &'a dyn Fn(&[Message], bool) -> Result<String, String>;

pub type Verdict<'a> = &'a dyn Fn(&llm_request::Reply) -> Option<String>;

/// Repair an answer the flow already received: no first dial here, the flow made it once (§F3.9's `requests.tsv`).
#[allow(clippy::too_many_arguments)]
pub fn ask_repair_after(
    step: &str,
    log: &dyn Fn(&str),
    messages: Vec<Message>,
    thinking: bool,
    tools_active: bool,
    verdict: Verdict<'_>,
    first: &llm_request::Reply,
    dial: Dialer<'_>,
    build: Builder<'_>,
) -> Result<Repaired, String> {
    let Some(problem) = verdict(first) else {
        return Err(format!("{step}: the answer was usable, nothing to repair"));
    };
    let answer = first.answer();
    // §3's `thinkAgain`: an empty answer is asked again with thinking off; a malformed one keeps thinking.
    let next_thinking = llm_retry::think_again(thinking, answer);
    // §3's `retryTurn`: an empty answer is not sent back, as some servers refuse a blank assistant turn.
    let grown = llm_retry::retry_turn(messages, answer, &problem, tools_active);
    log(&repair_log(step, &problem));
    let second = build(&grown, next_thinking)?;
    let (second_type, second_body) = dial(&second)?;
    Ok(Repaired {
        body: second_body,
        content_type: second_type,
    })
}

pub fn repair_log(step: &str, problem: &str) -> String {
    format!(">>> {step}: the answer could not be used ({problem}) -- asked again")
}
