//! §09 §2 S3: a round with no calls is nudged to call finish, and the model's own reply stays in the conversation
//! before the nudge. First rewrite: the reply was dropped, so the model was asked to finish work it could not see.

use std::cell::RefCell;

use naivepost::exchanges::{Message, Part};
use naivepost::tool_loop::{self, Turn};

#[test]
fn f6_1_s3_the_nudge_follows_the_model_s_own_reply() {
    let seen: RefCell<Vec<Vec<Message>>> = RefCell::new(Vec::new());
    let _ = tool_loop::run(
        "narrate",
        vec![Message {
            role: "user".into(),
            parts: vec![Part::Text("write the lines".into())],
        }],
        &[],
        |messages, _| {
            seen.borrow_mut().push(messages.to_vec());
            Ok(Turn {
                content: "here are the lines".into(),
                calls: vec![],
                finish: false,
            })
        },
        |_| String::new(),
    );
    let seen = seen.borrow();
    assert!(seen.len() >= 2, "the nudge asked a second round");
    let second = &seen[1];
    let texts: Vec<(String, String)> = second
        .iter()
        .map(|message| {
            let text = message
                .parts
                .iter()
                .filter_map(|part| match part {
                    Part::Text(text) => Some(text.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" ");
            (message.role.clone(), text)
        })
        .collect();
    let reply = texts
        .iter()
        .position(|(role, text)| role == "assistant" && text == "here are the lines");
    let nudge = texts
        .iter()
        .position(|(_, text)| text == tool_loop::FINISH_NUDGE);
    assert!(
        reply.is_some() && nudge.is_some() && reply < nudge,
        "{texts:?}"
    );
}
