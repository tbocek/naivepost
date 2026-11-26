//! F6.2 (09-llm-and-tools §3) retries against `naivepost::llm_retry`, driven by closures: nothing sleeps.
//! `llm.backoffSeconds` and `llm.retrySeconds` carry bare prefixes: §10 lists them only in its by-area line.

use std::cell::Cell;
use std::collections::VecDeque;

use crate::common::params;
use naivepost::exchanges::Part;
use naivepost::llm_retry as retry;
use naivepost::roles;

/// A failure that reads as a dead socket, and one that reads as an answer this app cannot use.
#[derive(Debug, Clone, Copy)]
struct Failure(&'static str);

impl std::fmt::Display for Failure {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(self.0)
    }
}

fn died_by_words() -> impl Fn(&Failure) -> bool {
    |problem: &Failure| retry::transport_death(problem.0)
}

#[test]
fn f6_2_s1_transport_death_words_are_matched_whole() {
    for death in [
        "unexpected EOF reading stream",
        "read tcp 10.0.0.2:8731: read: connection reset by peer",
        "dial tcp 127.0.0.1:8731: connect: connection refused",
        "write: broken pipe",
        "the server closed the stream mid-reply",
        "lookup llama on 127.0.0.53: no such host",
        "http2: transport is closing",
    ] {
        assert!(retry::transport_death(death), "{death} is a death");
    }
    // `reset` and `refused` count beside their noun; `unreachable` stands alone.
    assert!(retry::transport_death("connection reset"));
    assert!(retry::transport_death("connection refused"));
    assert!(retry::transport_death("host unreachable"));

    // Prose near-misses: whole words only, or a sentence about the model starts a five-minute wait.
    assert!(
        !retry::transport_death("the model refused to answer the question"),
        "bare `refused` is prose"
    );
    assert!(
        !retry::transport_death("a resettable timer fired"),
        "a word that merely starts like one"
    );
    assert!(
        !retry::transport_death("the leof graph changed"),
        "`eof` inside a word is not `eof`"
    );
    assert!(
        !retry::transport_death("the answer names 3 segments and 2 effects"),
        "no death word at all"
    );

    // A status code is never a death (§3): the server answered.
    assert_eq!(retry::status_of("HTTP 400 bad request"), Some(400));
    assert!(!retry::transport_death(
        "the server answered 500: internal server error"
    ));
    assert!(
        !retry::device_failure(Some(500), "internal server error"),
        "a status alone is not a death"
    );
    // A port in an address is not a status.
    assert_eq!(
        retry::status_of("dial tcp 127.0.0.1:8731: connect: connection refused"),
        None
    );
    assert!(retry::transport_death(
        "dial tcp 127.0.0.1:8731: connect: connection refused"
    ));
}

/// `server_leg::down` writes `llm (http://127.0.0.1:8731/…)`: neither `http` nor `127` is a status.
#[test]
fn f6_2_s1_a_urls_own_message_is_not_read_as_a_status() {
    const DEATH: &str =
        "llm (http://127.0.0.1:8731/v1/chat/completions) is not answering: io: Peer disconnected";
    assert_eq!(
        retry::status_of(DEATH),
        None,
        "the address must not be read as a status: {DEATH}"
    );
    assert_eq!(
        retry::status_of(
            "llm (http://127.0.0.1:45321/v1/chat/completions) is not answering: io: eof"
        ),
        None,
        "a five-digit port leaves its first quad behind if only the port is skipped"
    );
    assert_eq!(
        retry::status_of(
            "llm (https://llm.local.test:8731/v1/chat/completions) is not answering: io: eof"
        ),
        None,
        "an https address reads the same way"
    );
    // With the address gone, §3's death words apply: a mid-call death walks the ladder.
    assert!(
        retry::transport_death(DEATH),
        "§3 lists this wording as a death: {DEATH}"
    );
}

/// A labelled status stays a status and an unlabelled number stays prose.
#[test]
fn f6_2_s1_a_labelled_status_still_reads_after_the_url_goes() {
    assert_eq!(
        retry::status_of("HTTP 500 internal server error"),
        Some(500),
        "a labelled status still reads"
    );
    assert_eq!(
        retry::status_of("the request with tools was answered 400: bad schema"),
        None,
        "no label, no status"
    );
    assert!(
        !retry::transport_death("HTTP 500 internal server error"),
        "a named status is not a death"
    );
    let both = "llm (http://127.0.0.1:8731/v1/models) answered HTTP 503: overloaded";
    assert_eq!(
        retry::status_of(both),
        Some(503),
        "the status survives the blanking: {both}"
    );
}

#[test]
fn f6_2_s1_the_ladder_and_its_log() {
    assert_eq!(retry::BACKOFF_SECONDS, [5, 20, 60, 120, 240]);
    for (failure, want) in retry::BACKOFF_SECONDS.into_iter().enumerate() {
        assert_eq!(
            retry::wait_seconds(true, failure as u32),
            Some(want),
            "failure {failure}"
        );
    }
    assert_eq!(retry::wait_seconds(true, 5), None);
    assert_eq!(retry::wait_seconds(true, 99), None);

    let spelled: Vec<String> = retry::BACKOFF_SECONDS
        .iter()
        .map(|s| retry::wait_spelling(*s))
        .collect();
    assert_eq!(spelled, ["5 s", "20 s", "1 min", "2 min", "4 min"]);

    assert_eq!(
        retry::gone_log("narrate", "connection reset by peer", 5, 0),
        ">>> narrate: the server went away mid-call (connection reset by peer) -- waiting 5 s and asking again (1 of 5)"
    );
    let last = retry::gone_log("publish", "EOF", 240, 4);
    assert_eq!(last, ">>> publish: the server went away mid-call (EOF) -- waiting 4 min and asking again (5 of 5)");
    assert!(
        last.contains(&format!("(5 of {})", retry::BACKOFF_SECONDS.len())),
        "{last}"
    );

    // The short retry has no line in §3; a pause nobody can see reads as a hang.
    assert_eq!(
        retry::waited_log("suggest", "not valid JSON: x"),
        ">>> suggest: asked again after 2 s (not valid JSON: x)"
    );
    assert_eq!(retry::RETRY_SECONDS, 2);
}

#[test]
fn f6_2_s1_a_wait_ends_when_the_run_is_stopped() {
    let waits = std::cell::RefCell::new(Vec::new());
    let calls = Cell::new(0);
    let run = retry::run_saying::<(), Failure>(
        "narrate",
        &mut || {
            calls.set(calls.get() + 1);
            Err(Failure("connection reset by peer"))
        },
        // The first wait is granted and the stop lands during it (a stop already down asks for no wait).
        &|seconds| {
            waits.borrow_mut().push(seconds);
            true
        },
        &|| !waits.borrow().is_empty(),
        &died_by_words(),
        &|_| {},
    );
    assert!(
        run.stopped,
        "the caller must not report this as a server failure: {}",
        run.logs.join("\n")
    );
    assert_eq!(run.answer, None);
    assert_eq!(
        calls.get(),
        1,
        "stopped during the wait, so nothing was asked again"
    );
    // The module never sleeps: the wait asked for is the proof.
    assert_eq!(*waits.borrow(), vec![retry::BACKOFF_SECONDS[0]]);
    assert_eq!(run.logs.len(), 1, "{}", run.logs.join("\n"));
    assert!(
        run.logs[0].starts_with(">>> narrate: the server went away mid-call"),
        "{}",
        run.logs.join("\n")
    );

    let stopped = retry::run_saying::<(), Failure>(
        "narrate",
        &mut || Err(Failure("broken pipe")),
        &|_| false,
        &|| false,
        &died_by_words(),
        &|_| {},
    );
    assert!(stopped.stopped);
    assert_eq!(stopped.failures, 1);
}

#[test]
fn f6_2_s2_anything_else_is_asked_again_once_after_2_s() {
    assert_eq!(retry::wait_seconds(false, 0), Some(retry::RETRY_SECONDS));
    assert_eq!(retry::wait_seconds(false, 1), None);
    assert_eq!(retry::wait_seconds(false, 2), None);

    let calls = Cell::new(0);
    let run = retry::run_saying::<(), Failure>(
        "suggest",
        &mut || {
            calls.set(calls.get() + 1);
            Err(Failure("HTTP 400 bad request: messages[1] has no role"))
        },
        &|_| true,
        &|| false,
        &died_by_words(),
        &|_| {},
    );
    assert_eq!(run.answer, None, "the step fails");
    assert!(
        !run.stopped,
        "a failure is not a stop: {}",
        run.logs.join("\n")
    );
    assert_eq!(calls.get(), 2, "one retry, first failure only");
    assert_eq!(run.failures, 2);
    assert_eq!(run.logs.len(), 1, "{}", run.logs.join("\n"));
    assert!(
        !run.logs.join("\n").contains("went away"),
        "{}",
        run.logs.join("\n")
    );
}

#[test]
fn f6_2_s2_a_dead_server_is_resent_the_same_request() {
    // The retry is the same request: `call` is invoked unchanged, so a tool loop re-runs from the original messages.
    let arguments = "narrate the third clip";
    let seen = std::cell::RefCell::new(Vec::new());
    let mut answers = VecDeque::from([
        Err(Failure("connection reset by peer")),
        Err(Failure("EOF")),
        Ok(()),
    ]);
    let waits = std::cell::RefCell::new(Vec::new());
    let run = retry::run_saying::<(), Failure>(
        "narrate",
        &mut || {
            seen.borrow_mut().push(arguments);
            answers.pop_front().expect("the script is exhausted")
        },
        &|seconds| {
            waits.borrow_mut().push(seconds);
            true
        },
        &|| false,
        &died_by_words(),
        &|_| {},
    );
    assert_eq!(run.answer, Some(()));
    assert_eq!(run.failures, 2);
    assert!(!run.stopped);
    assert_eq!(seen.borrow().len(), 3, "asked twice more after two deaths");
    assert!(
        seen.borrow().iter().all(|arg| *arg == arguments),
        "the same request every time"
    );
    assert_eq!(*waits.borrow(), vec![5, 20]);
    let deaths: Vec<&String> = run
        .logs
        .iter()
        .filter(|line| line.contains("the server went away mid-call"))
        .collect();
    assert_eq!(deaths.len(), 2, "{}", run.logs.join("\n"));
    // A retry the app makes by itself is no error: plain, not red (§03 §1).
    assert!(
        deaths.iter().all(|line| line.starts_with(">>>")),
        "{}",
        run.logs.join("\n")
    );
    assert!(
        deaths[0].contains("(1 of 5)") && deaths[1].contains("(2 of 5)"),
        "{}",
        run.logs.join("\n")
    );

    let quiet = retry::run_saying::<(), Failure>(
        "narrate",
        &mut || Ok(()),
        &|_| true,
        &|| false,
        &died_by_words(),
        &|_| {},
    );
    assert_eq!(quiet.answer, Some(()));
    assert_eq!(quiet.failures, 0);
    assert!(quiet.logs.is_empty(), "{}", quiet.logs.join("\n"));
}

#[test]
fn f6_2_s3_a_5xx_naming_a_device_backs_off() {
    // An out-of-memory is the box having no room yet, which a wait fixes: it joins the ladder (§3).
    assert!(retry::device_failure(
        Some(500),
        "CUDA error: out of memory"
    ));
    let died = retry::device_failure(Some(500), "CUDA error: out of memory");
    assert!(died, "a device failure backs off like a transport death");
    assert_eq!(
        retry::wait_seconds(died, 0),
        Some(5),
        "the ladder, not the 2 s retry"
    );

    assert!(!retry::device_failure(Some(400), "out of memory"));
    assert!(!retry::device_failure(Some(500), "internal server error"));
    let plain = retry::device_failure(Some(500), "internal server error");
    assert!(!plain);
    assert_eq!(retry::wait_seconds(plain, 0), Some(retry::RETRY_SECONDS));
    assert!(!retry::device_failure(Some(200), "ok"));
    assert!(
        !retry::device_failure(None, "out of memory"),
        "no status means no server answer to read"
    );

    for phrase in retry::DEVICE_FAILURE_PHRASES {
        let body = format!("the model server failed: {phrase} while loading weights");
        assert!(
            retry::device_failure(Some(503), &body),
            "{phrase} is not recognised"
        );
    }
    assert!(retry::device_failure(
        Some(500),
        "CUDA ERROR: OUT OF MEMORY"
    ));
}

#[test]
fn f6_2_s4_content_repair_in_json_mode() {
    let reasoning = "Let me think about the cut... I will list every segment</think>";
    assert_eq!(retry::no_answer(reasoning), Some(retry::NO_ANSWER));
    assert_eq!(retry::no_answer("   \n "), Some(retry::NO_ANSWER));
    assert_eq!(retry::no_answer("{\"segments\": []}"), None);

    // An empty answer means the thinking budget was spent, so the retry turns it off.
    assert!(!retry::think_again(true, ""), "thinking off for the retry");
    assert!(
        retry::think_again(true, "{\"a\":1}"),
        "bad JSON keeps thinking: that model is writing and wrong"
    );
    assert!(!retry::think_again(false, "{\"a\":1}"), "it was never on");
    assert!(!retry::think_again(true, "thinking hard</think>  "));
}

#[test]
fn f6_2_s4_a_rejected_answer_goes_back_into_the_history() {
    let text_of = |message: &naivepost::exchanges::Message| match message.parts.first() {
        Some(Part::Text(text)) => text.clone(),
        other => panic!("expected text, got {other:?}"),
    };

    let history = retry::retry_turn(vec![], "{\"segments\": []", "not valid JSON: x", false);
    assert_eq!(history.len(), 2);
    // The model reads its own answer first, then the correction.
    assert_eq!(history[0].role, "assistant");
    assert_eq!(text_of(&history[0]), "{\"segments\": []");
    assert_eq!(history[1].role, "user");
    let correction = text_of(&history[1]);
    assert!(
        correction.starts_with("Your answer failed validation: "),
        "{correction}"
    );
    assert!(correction.contains("not valid JSON: x"), "{correction}");
    assert!(
        correction.ends_with("Return corrected strict JSON only."),
        "{correction}"
    );

    // An empty reply is not appended: a blank assistant turn reads as the model answering with nothing.
    let empty = retry::retry_turn(vec![], "   ", "no answer at all", false);
    assert_eq!(empty.len(), 1, "{}", text_of(&empty[0]));
    assert_eq!(empty[0].role, "user");

    // `Message` has no PartialEq, so the comparison is on roles and text.
    let earlier = retry::retry_turn(history.clone(), "x", "p", false);
    assert_eq!(earlier.len(), history.len() + 2);
    let shape = |messages: &[naivepost::exchanges::Message]| -> Vec<(String, String)> {
        messages
            .iter()
            .map(|m| (m.role.clone(), text_of(m)))
            .collect()
    };
    assert_eq!(shape(&earlier[..history.len()]), shape(&history));
}

#[test]
fn f6_2_s4_with_tools_the_repairs_are_tool_results() {
    // §3: with tools the repairs are tool results; a user turn mid-round reads as a new instruction.
    let history = retry::retry_turn(vec![], "{\"a\":}", "not valid JSON: x", true);
    assert_eq!(history.last().expect("a correction").role, "tool");
    let without = retry::retry_turn(vec![], "{\"a\":}", "not valid JSON: x", false);
    assert_eq!(without.last().expect("a correction").role, "user");

    assert_eq!(history.first().expect("the answer").role, "assistant");
}

#[test]
fn f6_2_s5_the_two_patiences_are_not_confused() {
    let ladder = params::find("llm.backoffSeconds").expect("catalogued");
    assert_eq!(ladder.from, "llm_retry::BACKOFF_SECONDS");
    assert_eq!(ladder.spelled.as_str(), "5, 20, 60, 120, 240");
    let short = params::find("llm.retrySeconds").expect("catalogued");
    assert_eq!(short.from, "llm_retry::RETRY_SECONDS");
    assert_eq!(short.spelled.as_str(), "2");
    for id in ["llm.backoffSeconds", "llm.retrySeconds"] {
        assert_eq!(
            params::family(id),
            params::Family::Other,
            "{id} has no P. row in §10"
        );
    }

    // `P.eng.llmAttempts` counts validation attempts per job and `P.eng.llmToolRounds` tool rounds per call.
    assert_eq!(params::family("P.eng.llmAttempts"), params::Family::Eng);
    assert_eq!(
        roles::LLM_ATTEMPTS,
        3,
        "validation attempts: a different item"
    );
    assert_eq!(roles::TOOL_ROUNDS, 8, "tool rounds: a different item again");
    assert_ne!(retry::BACKOFF_SECONDS.len() as u32, roles::LLM_ATTEMPTS);
    assert_ne!(retry::RETRY_SECONDS as u32, roles::TOOL_ROUNDS);

    assert_eq!(
        retry::BACKOFF_SECONDS.len(),
        5,
        "§3 says five waits (i of 5)"
    );
    let total: u64 = retry::BACKOFF_SECONDS.iter().sum();
    assert_eq!(
        total, 445,
        "roughly eight minutes of patience (§3's comment)"
    );
    for failure in 0..retry::BACKOFF_SECONDS.len() as u32 {
        assert_eq!(
            retry::wait_seconds(true, failure),
            Some(retry::BACKOFF_SECONDS[failure as usize])
        );
    }
    // The bare 60s left in the source (`wait_spelling`'s minute, `gone_log`'s array length) are not waits.
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/llm_retry.rs"))
        .expect("the module");
    let body = |name: &str| -> String {
        source
            .split(&format!("pub fn {name}"))
            .nth(1)
            .and_then(|rest| rest.split("\n}\n").next())
            .unwrap_or_else(|| panic!("{name}'s body"))
            .to_string()
    };
    let decides = body("wait_seconds");
    assert!(
        decides.contains("BACKOFF_SECONDS") && decides.contains("RETRY_SECONDS"),
        "{decides}"
    );
    for literal in ["5,", "20,", "240", "(2)", "== 2"] {
        assert!(
            !decides.contains(literal),
            "{literal} in wait_seconds is a second copy of a wait: {decides}"
        );
    }
    let logged = body("gone_log");
    assert!(logged.contains("BACKOFF_SECONDS.len()"), "{logged}");
    assert!(
        !logged.contains("(i of 5)") && !logged.contains("of 5)"),
        "a literal 5 in the line: {logged}"
    );
}
