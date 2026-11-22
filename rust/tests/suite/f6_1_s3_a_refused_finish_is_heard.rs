//! §09 §2 S3: a `finish` that its own checks refuse does not end the run: the refusal goes back to the model, which
//! goes on. First rewrite: the run ended on the call, so its check list ("still missing …") never reached the model.

use std::cell::Cell;

use naivepost::exchanges::{Part, ToolCall};
use naivepost::tool_loop::{self, Outcome, Turn};
use naivepost::tools::Tool;

fn finish() -> ToolCall {
    ToolCall {
        name: Tool::Finish.name().to_string(),
        args: "{}".into(),
        result: String::new(),
    }
}

#[test]
fn f6_1_s3_a_refused_finish_is_heard() {
    let rounds = Cell::new(0);
    let heard = Cell::new(false);
    let run = tool_loop::run(
        "publish",
        vec![],
        &[Tool::Finish],
        |messages, _| {
            rounds.set(rounds.get() + 1);
            if rounds.get() == 2 {
                heard.set(
                    messages.iter().any(|message| {
                        message.parts.iter().any(|part| match part {
                            Part::Text(text) => text.contains("still missing"),
                            _ => false,
                        })
                    }) || format!("{messages:?}").contains("still missing"),
                );
            }
            Ok(Turn {
                content: String::new(),
                calls: vec![finish()],
                finish: false,
            })
        },
        {
            let calls = Cell::new(0);
            move |_| {
                calls.set(calls.get() + 1);
                if calls.get() == 1 {
                    naivepost::tools::error("the title is still missing")
                } else {
                    "{\"ok\":true}".to_string()
                }
            }
        },
    );
    assert_eq!(rounds.get(), 2, "the refused finish asked a second round");
    assert!(heard.get(), "and that round heard the refusal");
    assert_eq!(
        run.outcome,
        Outcome::Finished {
            asked_finish: false
        }
    );
}
