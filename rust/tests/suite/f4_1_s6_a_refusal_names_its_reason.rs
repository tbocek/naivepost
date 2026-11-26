//! F4.1 S6, the refusal half: a line the engine will not speak is said with its reason and writes no take, and the
//! lines after it still run. One scenario per binary.

use crate::suite::speak_tts_wire_harness as harness;

use harness::*;
use naivepost::narrate_run::{self, Speak};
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

/// Every speech POST answered with an error: no take is filed, and each line's refusal reaches the caller.
#[test]
fn f4_1_s6_a_refusal_is_said_and_writes_no_take() {
    let fixture = fixture("f41-s6-refuse");
    write_reference(
        &fixture,
        b"RIFF fake reference, forty-odd bytes long, not empty",
    );
    let audio = fake_audio(Script::healthy().speech_with(vec![Reply::status(
        500,
        r#"{"error":"no memory for a take"}"#,
    )]));
    point_at(&audio.url());

    let entries = vec![
        line(
            0.0,
            20.0,
            "Welcome back: lecture two is all about Ethereum.",
        ),
        line(20.0, 40.0, ""),
        line(40.0, 60.0, "First a quick look back at Bitcoin."),
    ];
    let run = narrate_run_speak::speak_lines(
        &entries,
        |entry| {
            let key = naivepost::narration::key_for(entry, Some("narrator1"));
            fixture
                .tree
                .tts_wav(&naivepost::narration::tts_file(&key))
                .is_file()
        },
        |entry| narrate_run_speak::dial_line(&fixture.tree, "narrator1", "en", entry),
    );
    let (lines, spoken, cached) = (run.lines, run.spoken, run.cached);
    assert!(!run.stopped, "a refusal is not a stop");
    assert_eq!(spoken, 0, "nothing was spoken: {lines:?}");
    assert_eq!(cached, 0);
    let refusals: Vec<&str> = lines
        .iter()
        .filter_map(narrate_run_speak::refused)
        .collect();
    assert_eq!(
        refusals.len(),
        2,
        "each line with words got its own refusal: {lines:?}"
    );
    for why in &refusals {
        assert!(
            !why.trim().is_empty(),
            "a refusal always carries the sentence the step answered with"
        );
    }
    let tts_home = fixture.tree.tts_wav("");
    let tts = tts_home.parent().expect("tts folder has a parent");
    let written = std::fs::read_dir(tts)
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(
        written,
        0,
        "a refused reply never becomes a take: {written} files in {}",
        tts.display()
    );
    // Both lines still asked: the first refusal does not stop the pass walking the rest.
    assert_eq!(
        audio
            .rest()
            .iter()
            .filter(|seen| seen.path == "/v1/audio/speech")
            .count(),
        2,
        "the pass carried on past the first refusal"
    );
    // The run's summary says zero spoken.
    assert_eq!(
        narrate_run::spoken_log(spoken, cached),
        "    narrate: 0 line(s) spoken, 0 already in the cache"
    );
}

/// The run's counts follow the per-line classification: blank → neither, cached → cached, otherwise dialled.
#[test]
fn f4_1_s6_verdicts_match_the_classification() {
    let entries = vec![
        line(0.0, 20.0, "one"),
        line(20.0, 40.0, "   "),
        line(40.0, 60.0, "three"),
    ];
    let decisions = narrate_run::speak_pass(&entries, |entry| entry.s == 40.0);
    assert_eq!(
        decisions,
        vec![Speak::Synthesize, Speak::SkippedBlank, Speak::SkippedCached],
        "blank before cache, cache before the wire"
    );
    let dialed = std::cell::RefCell::new(Vec::new());
    let run = narrate_run_speak::speak_lines(
        &entries,
        |entry| entry.s == 40.0,
        |entry| {
            dialed.borrow_mut().push(entry.s);
            Ok(std::path::PathBuf::from("/tmp/take.wav"))
        },
    );
    let (lines, spoken, cached) = (run.lines, run.spoken, run.cached);
    assert_eq!(
        dialed.borrow().as_slice(),
        &[0.0],
        "only the uncached line reached the leg"
    );
    assert_eq!((spoken, cached), (1, 1), "{lines:?}");
}
