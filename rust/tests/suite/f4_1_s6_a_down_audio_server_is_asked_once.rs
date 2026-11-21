//! F4.1 S6 / §09 §2 S8: the speaking pass stops asking an audio.cpp no request reached: the first line says the
//! server is down, the lines after it are not dialled, and one line says how many wait for the next ▶. First
//! rewrite: every line dialled the same dead address and logged its own "not answering". One scenario per binary.

#![allow(dead_code)]

#[allow(clippy::duplicate_mod)]
#[path = "speak_tts_wire_harness.rs"]
mod harness;

use harness::*;
use naivepost::narration::Entry;
use naivepost::ui::narrate_run_speak;

fn line(s: f64, e: f64, text: &str) -> Entry {
    Entry {
        s,
        e,
        at: 1.0,
        text: text.into(),
        emotion: "calm".into(),
        pos: String::new(),
        roll: 0,
    }
}

#[test]
fn f4_1_s6_a_down_audio_server_is_asked_once() {
    let fixture = fixture("f41-s6-down");
    write_reference(
        &fixture,
        b"RIFF fake reference, forty-odd bytes long, not empty",
    );
    let dead = std::net::TcpListener::bind("127.0.0.1:0")
        .expect("a port")
        .local_addr()
        .expect("an address")
        .port();
    point_at(&format!("http://127.0.0.1:{dead}"));
    let entries = vec![
        line(0.0, 20.0, "Welcome back."),
        line(20.0, 40.0, "Then the second point."),
        line(40.0, 60.0, ""),
        line(60.0, 80.0, "And the last one."),
    ];
    let dialled = std::cell::Cell::new(0usize);
    let run = narrate_run_speak::speak_lines(
        &entries,
        |_| false,
        |entry| {
            dialled.set(dialled.get() + 1);
            narrate_run_speak::dial_line(&fixture.tree, "narrator1", "en", entry)
        },
    );
    assert_eq!(
        dialled.get(),
        1,
        "the dead server was dialled for the first line only"
    );
    let refusals: Vec<&str> = run
        .lines
        .iter()
        .filter_map(narrate_run_speak::refused)
        .collect();
    assert_eq!(
        refusals.len(),
        1,
        "one refusal names the server: {:?}",
        run.lines
    );
    assert!(
        naivepost::server_leg::is_down(refusals[0]),
        "{}",
        refusals[0]
    );
    assert_eq!(
        run.not_asked, 2,
        "the two other lines with words wait for the next ▶"
    );
    assert!(narrate_run_speak::not_asked_log(run.not_asked).contains("2 more line(s) not asked"));
}
