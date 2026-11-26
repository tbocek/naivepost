//! F6.3 `spec/09-llm-and-tools.md` §4, liveness and the gate, against `naivepost::llm_liveness`: every moment is a
//! `now` in whole seconds, so no clock and no threads. The live half is `llm_liveness_f6_3_live.rs`.

use crate::common::params;
use naivepost::llm_liveness as live;
use naivepost::produce_render as render;

/// A streamed call that started at t=0 and has said nothing.
fn silent() -> live::Watch {
    live::Watch::streamed("narrate", 0)
}

#[test]
fn f6_3_s1_a_streamed_call_is_given_up_for_silence_not_for_length() {
    assert_eq!(live::STALL_MINUTES, 5);

    let mut watch = silent();
    let before = watch.poll(285);
    assert!(
        !matches!(before, live::Poll::GaveUp { .. }),
        "{before:?} at 4m45s"
    );
    // The poll 15 s later ends it: polling every quarter heartbeat catches a stall on the bound.
    let given_up = watch.poll(300);
    let live::Poll::GaveUp { log, blame } = given_up else {
        panic!("5m0s of silence must end it: {given_up:?}")
    };
    assert_eq!(log, ">>> narrate: nothing for 5m0s \u{2014} giving up");
    assert_eq!(blame, "nothing arrived in 5m0s");

    // A call that answered then went quiet leads with how long it ran (blame the prompt's size); ASCII `--`.
    let mut spoke = live::Watch::streamed("publish", 0);
    spoke.byte_arrived(120);
    spoke.wrote("{\"title\": \"x\"}", false);
    let later = spoke.poll(420);
    let live::Poll::GaveUp { log, blame } = later else {
        panic!("expected a give-up: {later:?}")
    };
    assert_eq!(log, ">>> publish: nothing for 5m0s \u{2014} giving up");
    assert_eq!(
        blame,
        "stopped answering after 7m0s -- nothing more for 5m0s"
    );

    // `byte_arrived` and `wrote` stay separate: a keep-alive proves life and writes nothing.
    let mut busy = live::Watch::streamed("suggest", 0);
    for minute in 1..=20 {
        busy.byte_arrived(minute * 60);
        busy.wrote("{\"segments\": []}", false);
        assert!(
            !matches!(busy.poll(minute * 60), live::Poll::GaveUp { .. }),
            "minute {minute}"
        );
    }
}

#[test]
fn f6_3_s1_any_byte_off_the_wire_counts_keep_alives_included() {
    let mut watch = live::Watch::streamed("describe", 0);
    for at in (45..=600).step_by(45) {
        watch.byte_arrived(at);
        assert!(
            !matches!(watch.poll(at), live::Poll::GaveUp { .. }),
            "keep-alive at {at}s"
        );
    }
    // Pings only: §4's line for a keep-alive is "nothing yet", since no text has arrived.
    let line = watch.poll(600);
    assert_eq!(
        line,
        live::Poll::Heartbeat(">>> describe: nothing yet, 10m0s in".to_string())
    );
    // Same minute: a ping does not make the heartbeat speak again.
    assert_eq!(watch.poll(645), live::Poll::Idle);

    let given_up = watch.poll(900);
    assert!(
        matches!(given_up, live::Poll::GaveUp { .. }),
        "{given_up:?}"
    );
}

#[test]
fn f6_3_s1_the_heartbeat_is_once_a_minute_in_three_shapes() {
    let mut watch = silent();
    assert_eq!(watch.poll(15), live::Poll::Idle);
    assert_eq!(watch.poll(30), live::Poll::Idle);
    let first = watch.poll(60);
    // Shape one: nothing at all yet.
    assert_eq!(
        first,
        live::Poll::Heartbeat(">>> narrate: nothing yet, 1m0s in".to_string())
    );
    assert_eq!(
        watch.poll(75),
        live::Poll::Idle,
        "the same minute says it once"
    );

    // Shape two: sizes only; reasoning is quoted only when there is no answer at all.
    let mut sizes = live::Watch::streamed("suggest", 0);
    sizes.byte_arrived(60);
    sizes.wrote("ok", true);
    assert_eq!(
        sizes.poll(120),
        live::Poll::Heartbeat(
            ">>> suggest: 2 B thinking, 0 B reply, 2m0s in \u{2014} \"ok\"".to_string()
        )
    );
    let mut big = live::Watch::streamed("suggest", 0);
    big.byte_arrived(60);
    big.wrote(&"t".repeat(1536), true);
    let line = big.poll(120);
    assert!(
        matches!(&line, live::Poll::Heartbeat(t) if t.starts_with(">>> suggest: 1.5 kB thinking, 0 B reply, 2m0s in")),
        "{line:?}"
    );
    assert!(
        format!("{line:?}").contains("\u{2026}ttt"),
        "the tail is on the line: {line:?}"
    );

    // An unstreamed call has no bytes, so both sizes stay off the line.
    let mut quiet = live::Watch::unstreamed("fix", 0);
    assert_eq!(
        quiet.poll(60),
        live::Poll::Heartbeat(">>> fix: nothing yet, 1m0s in".to_string())
    );
    for (bytes, want) in [
        (0usize, "0 B"),
        (900, "900 B"),
        (1023, "1023 B"),
        (1024, "1.0 kB"),
        (1536, "1.5 kB"),
    ] {
        assert_eq!(live::size_spelling(bytes), want, "{bytes} bytes");
    }

    // Shape three: sizes plus the Go-quoted tail after an em dash.
    let mut tail = live::Watch::streamed("cut", 0);
    tail.byte_arrived(30);
    tail.wrote("{\"segments\": [{\"start\": 12.5,", false);
    let line = tail.poll(90);
    let live::Poll::Heartbeat(line) = line else {
        panic!("a heartbeat: {line:?}")
    };
    assert!(
        line.starts_with(">>> cut: 0 B thinking, 29 B reply, 1m30s in \u{2014} "),
        "{line}"
    );
    assert!(
        line.ends_with("\"{\\\"segments\\\": [{\\\"start\\\": 12.5,\""),
        "{line}"
    );

    // Durations as §4 prints them, not as §3's worded waits.
    for (seconds, want) in [
        (0u64, "0s"),
        (59, "59s"),
        (60, "1m0s"),
        (90, "1m30s"),
        (300, "5m0s"),
        (600, "10m0s"),
    ] {
        assert_eq!(live::duration_spelling(seconds), want, "{seconds}s");
    }
}

#[test]
fn f6_3_s1_the_tail_collapses_then_cuts_and_never_splits_a_letter() {
    // Whitespace is collapsed before the cut, which keeps the last bytes (where a stuck model repeats itself).
    let padded = format!("{}{}{}", "z".repeat(300), " ".repeat(200), "b".repeat(40));
    let tail = live::tail_of(&padded);
    assert!(!tail.contains("  "), "runs collapsed: {tail:?}");
    assert!(tail.starts_with('\u{2026}'), "{tail:?}");
    assert!(tail.ends_with(&"b".repeat(40)), "{tail:?}");
    let body = &tail['\u{2026}'.len_utf8()..];
    assert_eq!(
        body.len(),
        live::TAIL_BYTES,
        "P.eng.llmTailChars is 90 shown"
    );
    assert_eq!(live::TAIL_BYTES, 90);
    assert_eq!(live::TAIL_KEPT_BYTES, 360, "and 360 kept");

    // A cut inside a multi-byte character steps forward to a boundary.
    let multibyte = "\u{00e9}".repeat(200); // 2 bytes each, so byte 90 from the end is mid-letter.
    let tail = live::tail_of(&multibyte);
    let body = tail.strip_prefix('\u{2026}').expect("a clipped tail");
    assert!(body.len() <= live::TAIL_BYTES, "{} bytes", body.len());
    assert_eq!(
        body.chars().count() * 2,
        body.len(),
        "every letter whole: {} bytes",
        body.len()
    );

    assert_eq!(live::tail_of("the answer"), "the answer");
    assert_eq!(live::tail_of("   \n\t  "), "");

    // The answer is what gets quoted; the reasoning only when there is no answer yet.
    let mut watch = live::Watch::streamed("suggest", 0);
    watch.byte_arrived(30);
    watch.wrote("thinking about the cut", true);
    let reasoning_only = watch.poll(60);
    assert!(
        format!("{reasoning_only:?}").contains("thinking about the cut"),
        "{reasoning_only:?}"
    );
    watch.byte_arrived(120);
    watch.wrote("the answer is here", false);
    let with_answer = watch.poll(120);
    let text = format!("{with_answer:?}");
    assert!(text.contains("the answer is here"), "{text}");
    assert!(
        !text.contains("thinking about the cut"),
        "the answer wins: {text}"
    );

    // Go-quoting escapes only what would break a log line.
    let quoted = live::go_quote("a\"b\u{5c}c\nd");
    assert_eq!(quoted.as_bytes(), b"\"a\\\"b\\\\c\\nd\"");
}

#[test]
fn f6_3_s1_an_unstreamed_call_is_never_given_up_for_silence() {
    let mut watch = live::Watch::unstreamed("publish", 0);
    for minute in 1..=9 {
        let line = watch.poll(minute * 60);
        assert_eq!(
            line,
            live::Poll::Heartbeat(format!(">>> publish: nothing yet, {minute}m0s in")),
            "minute {minute}"
        );
    }
    let over = watch.poll(600);
    let live::Poll::GaveUp { log, blame } = over else {
        panic!("the 10-minute ceiling ends it: {over:?}")
    };
    assert_eq!(log, ">>> publish: nothing for 10m0s \u{2014} giving up");
    assert_eq!(blame, "no answer in 10m0s");
    assert_eq!(live::WHOLE_MINUTES, 10);

    // Every call is streamed now, so the stall rule holds for all (§4's note).
    const {
        assert!(
            live::STALL_MINUTES < live::WHOLE_MINUTES,
            "the stall must bite first when it can"
        )
    };
}

#[test]
fn f6_3_s2_a_busy_model_queues_the_next_step_and_says_so_once() {
    let mut gate = live::Gate::new("llm", 1);
    // Free: taken, with nothing logged.
    assert_eq!(gate.acquire("publish"), live::Acquisition::Taken);
    assert_eq!(gate.holders(), vec!["publish".to_string()]);

    let second = gate.acquire("narrate");
    assert_eq!(
        second,
        live::Acquisition::Waiting {
            log: ">>> narrate: waiting for llm -- busy with publish".to_string()
        }
    );
    // Said once: a caller polls every few seconds.
    assert_eq!(
        gate.acquire("narrate"),
        live::Acquisition::Waiting { log: String::new() }
    );

    // Release hands the slot to whoever waited longest, without the waiter asking again.
    gate.release("publish");
    assert_eq!(gate.holders(), vec!["narrate".to_string()]);

    let mut queue = live::Gate::new("llm", 1);
    queue.acquire("publish");
    for step in ["narrate", "suggest", "transcript"] {
        assert!(
            matches!(queue.acquire(step), live::Acquisition::Waiting { .. }),
            "{step}"
        );
    }
    let mut left = Vec::new();
    for _ in 0..4 {
        let holder = queue
            .holders()
            .first()
            .cloned()
            .expect("someone is always held until the end");
        if holder != "publish" {
            left.push(holder.clone());
        }
        queue.release(&holder);
    }
    assert_eq!(
        left,
        ["narrate", "suggest", "transcript"],
        "first come first served"
    );

    // A wait after being served gets its own line; re-asking while still queued stays quiet (§3).
    let mut twice = live::Gate::new("llm", 1);
    twice.acquire("publish");
    assert!(
        !matches!(twice.acquire("narrate"), live::Acquisition::Waiting { log } if log.is_empty())
    );
    assert!(
        matches!(twice.acquire("narrate"), live::Acquisition::Waiting { log } if log.is_empty()),
        "the second ask in the same queue says nothing"
    );
    twice.release("publish");
    assert_eq!(twice.holders(), ["narrate".to_string()]);
    // describe now holds the slot, so narrate's next ask is a new wait.
    twice.release("narrate");
    assert_eq!(twice.acquire("describe"), live::Acquisition::Taken);
    let again = twice.acquire("narrate");
    assert!(
        matches!(&again, live::Acquisition::Waiting { log } if !log.is_empty()),
        "{again:?}"
    );
}

#[test]
fn f6_3_s2_each_server_has_its_own_gate_of_one_turn() {
    // 02 §1: one request per server at a time; different servers are separate gates.
    let mut llm = live::Gate::new("https://ai.example/upstream/llamacpp", 1);
    assert_eq!(llm.acquire("publish"), live::Acquisition::Taken);
    assert!(
        matches!(llm.acquire("suggest"), live::Acquisition::Waiting { .. }),
        "the LLM server is busy"
    );
    let mut audio = live::Gate::new("https://ai.example/upstream/audiocpp", 1);
    assert_eq!(
        audio.acquire("transcribe"),
        live::Acquisition::Taken,
        "the audio server takes its own request meanwhile"
    );

    // A wild count is clamped, so a gate is never one nothing can enter.
    assert_eq!(live::clamped_slots(0), live::SLOTS_MIN);
    assert_eq!(live::clamped_slots(4), 4);
    assert_eq!(live::clamped_slots(live::SLOTS_MAX), live::SLOTS_MAX);
    assert_eq!(live::clamped_slots(40), live::SLOTS_MAX);
    let mut zero = live::Gate::new("llm", 0);
    assert_eq!(zero.acquire("publish"), live::Acquisition::Taken);
}

#[test]
fn f6_3_s2_the_wait_is_cancellable_and_is_not_the_watch_s_business() {
    let mut gate = live::Gate::new("llm", 1);
    gate.acquire("publish");
    gate.acquire("narrate");
    assert!(gate.cancel_waiting("narrate"), "there was a wait to cancel");
    assert!(!gate.cancel_waiting("narrate"), "and there is not one now");
    assert!(matches!(
        gate.acquire("suggest"),
        live::Acquisition::Waiting { .. }
    ));
    gate.release("publish");
    assert_eq!(gate.holders(), vec!["suggest".to_string()]);

    // §4: the watch starts once the request is on the wire; the caller builds it when Taken.
    let mut gate = live::Gate::new("llm", 1);
    gate.acquire("publish");
    let queued_at = 0u64;
    assert!(matches!(
        gate.acquire("narrate"),
        live::Acquisition::Waiting { .. }
    ));
    for at in [60, 120, 180] {
        assert!(
            matches!(gate.acquire("narrate"), live::Acquisition::Waiting { log } if log.is_empty()),
            "at {at}"
        );
    }
    // The queued step learns of the hand-off on its next ask and is admitted silently (§3 speaks of queueing).
    gate.release("publish");
    assert_eq!(gate.acquire("narrate"), live::Acquisition::Taken);
    let taken_at = 180;
    assert!(
        taken_at - queued_at >= 3 * 60,
        "the queue lasted three minutes"
    );

    // The first heartbeat is a minute after the wire, not after the ask.
    let mut watch = live::Watch::streamed("narrate", taken_at);
    assert_eq!(watch.poll(taken_at), live::Poll::Idle);
    assert_eq!(watch.poll(taken_at + 59), live::Poll::Idle);
    assert_eq!(
        watch.poll(taken_at + 60),
        live::Poll::Heartbeat(">>> narrate: nothing yet, 1m0s in".to_string())
    );
    assert!(
        !matches!(watch.poll(taken_at + 240), live::Poll::GaveUp { .. }),
        "queueing time is not silence"
    );
}

#[test]
fn f6_3_s3_independent_requests_may_use_every_slot_dependent_ones_never() {
    assert_eq!(live::in_flight(true, 4), 4);
    assert_eq!(live::in_flight(false, 4), 1);
    assert_eq!(
        live::in_flight(true, 1),
        1,
        "one slot is one at a time either way"
    );
    assert_eq!(live::in_flight(true, 0), 1);
    assert_eq!(live::in_flight(true, 99), live::SLOTS_MAX as usize);

    // Independent (§4's list): describe chunks, fix blocks, retake runs, translations, TTS lines.
    assert_eq!(
        live::in_flight(true, 3),
        3,
        "subtitle translations: one per slot"
    );

    // Dependent: the join pass (F1.10), whose windows leave out what the joins before them took.
    assert_eq!(
        live::in_flight(false, 8),
        1,
        "the join pass stays in order at any slot count"
    );
    // And a tool conversation's rounds: round 2 is built from what round 1's tools returned.
    assert_eq!(
        live::in_flight(false, 8),
        1,
        "a tool conversation has no second round to send yet"
    );
}

#[test]
fn f6_3_s4_one_slot_reproduces_the_prototype_and_a_step_behind_itself_is_silent() {
    let mut gate = live::Gate::new("llm", 1);
    assert_eq!(gate.acquire("publish"), live::Acquisition::Taken);
    assert!(
        matches!(gate.acquire("narrate"), live::Acquisition::Waiting { .. }),
        "one at a time"
    );

    // A step queued behind its own earlier call waits silently: "publish is waiting for publish" says nothing.
    let mut same = live::Gate::new("llm", 1);
    assert_eq!(same.acquire("publish"), live::Acquisition::Taken);
    assert_eq!(
        same.acquire("publish"),
        live::Acquisition::Waiting { log: String::new() }
    );
    // Two slots held by one step: a third step's line names the holder once.
    let mut two = live::Gate::new("llm", 2);
    two.acquire("describe");
    two.acquire("fix");
    let waiting = two.acquire("narrate");
    let live::Acquisition::Waiting { log } = waiting else {
        panic!("three asks for two slots: {waiting:?}")
    };
    assert_eq!(
        log,
        ">>> narrate: waiting for llm -- busy with describe, fix"
    );

    assert_eq!(
        render::translate_log(42, "de"),
        ">>> subtitles: translating 42 lines into de"
    );
}

#[test]
fn f6_3_s5_the_three_numbers_are_catalogued_and_have_one_home() {
    let stall = params::find("P.eng.llmStallMinutes").expect("catalogued");
    assert_eq!(stall.spelled, "5");
    assert_eq!(stall.from, "llm_liveness::STALL_MINUTES");
    assert_eq!(params::family("P.eng.llmStallMinutes"), params::Family::Eng);

    let whole = params::find("P.eng.llmWholeMinutes").expect("catalogued");
    assert_eq!(whole.spelled, "10");
    assert_eq!(whole.from, "llm_liveness::WHOLE_MINUTES");
    assert_eq!(params::family("P.eng.llmWholeMinutes"), params::Family::Eng);

    // No per-model count is catalogued: one request at a time per server (02 §1).
    assert!(params::find("P.machine.slots").is_none());

    // The module reads the bounds by name: no second copy.
    let source =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/llm_liveness.rs"))
            .expect("the module");
    let body = |name: &str| -> String {
        let at = source
            .match_indices(&format!("pub fn {name}("))
            .map(|(at, _)| at)
            // The free function, not a method of the same name (whose signature carries `&self`).
            .find(|at| {
                !source[*at..]
                    .split('\n')
                    .next()
                    .unwrap_or("")
                    .contains("&self")
            })
            .unwrap_or_else(|| panic!("{name}'s body"));
        let rest = &source[at..];
        // The function's own closing brace is the last line at four spaces; a guard clause closes deeper.
        let end = rest.rfind("\n    }").unwrap_or(rest.len());
        rest[..end].to_string()
    };
    let poll = body("poll");
    // The watch's fields hold `STALL_MINUTES * 60` unless configured, so the constants keep one home.
    assert!(
        poll.contains("self.stall_seconds") && poll.contains("WHOLE_MINUTES * 60"),
        "{poll}"
    );
    for literal in ["300", "600", "(5)", "(10)"] {
        assert!(
            !poll.contains(literal),
            "{literal} in poll is a second copy of a bound: {poll}"
        );
    }
    assert!(source.contains("STALL_MINUTES * 60"));
    let tail = body("tail_of");
    assert!(tail.contains("TAIL_BYTES"), "{tail}");
    assert!(!tail.contains("90"), "a literal 90 in tail_of: {tail}");
}
