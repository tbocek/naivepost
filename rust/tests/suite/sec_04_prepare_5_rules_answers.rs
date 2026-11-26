//! §04-prepare §5 bullets 3-5, the rules about answers, marks and missing speech: one test per clause, read off
//! the program's own sentence or file. No window and no socket.

use std::fs;
use std::path::PathBuf;

use crate::common;
use common::temp_dir_created as temp_dir;
use naivepost::asr;
use naivepost::diar_scan;
use naivepost::diarize;
use naivepost::fix_transcripts;
use naivepost::layout::Tree;
use naivepost::llm_cache::{self, Stored};
use naivepost::retakes;
use naivepost::textfmt::{self, Line};
use naivepost::tools::retakes::{Line as MarkedLine, Marks, Trim};
use naivepost::tools::textedit::{self, Side};
use serde_json::json;

/// A project folder of §1's shape, unique per test.
fn tree(tag: &str) -> Tree {
    let dir: PathBuf = temp_dir(tag);
    Tree::new(dir.join("session.naivepost")).expect("a .naivepost folder is a project")
}

/// §5: "Only usable answers are cached": an empty or whitespace reply files nothing.
#[test]
fn sec_04_prepare_5_rules_b3_only_a_usable_answer_reaches_the_cache() {
    let tree = tree("b3-cache");
    let parts = vec![json!("the system prompt"), json!("the material")];

    let written = llm_cache::store(&tree, "textedit", &parts, "a real answer");
    assert_eq!(written, Stored::Written, "a usable answer is filed");
    let filed = tree.cache_llm("textedit", &llm_cache::key(&parts).expect("a key"));
    assert_eq!(fs::read_to_string(&filed).expect("filed"), "a real answer");

    for junk in ["", "   ", "\n\t "] {
        assert!(!llm_cache::usable(junk), "{junk:?} is not an answer");
        let refused = llm_cache::store(&tree, "textedit", &parts, junk);
        assert_eq!(
            refused,
            Stored::RefusedEmpty,
            "{junk:?} must be refused, not filed"
        );
    }
    let step_dir = tree.cache_llm("empty-step", &llm_cache::key(&parts).expect("a key"));
    assert_eq!(
        llm_cache::store_at(&tree, "empty-step", "deadbeef", ""),
        Stored::RefusedEmpty,
        "store_at consults the same gate"
    );
    assert!(!step_dir.exists(), "an unusable reply wrote no file at all");
    assert!(
        !tree.cache_llm("empty-step", "deadbeef").exists(),
        "and no empty file either"
    );
    assert_eq!(
        llm_cache::store(&tree, "textedit", &[], "answer"),
        Stored::RefusedNoKey
    );
}

/// §5: "the fix pass changes text only": a fixed row keeps its times and its speaker.
#[test]
fn sec_04_prepare_5_rules_b3_the_fix_pass_changes_text_only() {
    let tree = tree("b3-text");
    let heard = [
        Line {
            start: 0.0,
            end: 1.5,
            speaker: "NARRATOR".into(),
            text: "teh first".into(),
        },
        Line {
            start: 2.0,
            end: 3.25,
            speaker: "1".into(),
            text: "sekon line".into(),
        },
    ];
    let fixed = vec![
        Line {
            start: 0.0,
            end: 1.5,
            speaker: "NARRATOR".into(),
            text: "the first".into(),
        },
        Line {
            start: 2.0,
            end: 3.25,
            speaker: "1".into(),
            text: "second line".into(),
        },
    ];
    fix_transcripts::write_fixed(&tree, "cam.mkv", true, false, &fixed).expect("the fixer writes");

    let read_back = textfmt::read_lines(&tree.transcript_fixed_tsv("cam.mkv")).expect("readable");
    assert_eq!(read_back.len(), fixed.len());
    for (before, after) in heard.iter().zip(&read_back) {
        assert_eq!(after.start, before.start, "start second moved: {after:?}");
        assert_eq!(after.end, before.end, "end second moved: {after:?}");
        assert_eq!(after.speaker, before.speaker, "speaker moved: {after:?}");
        assert_ne!(after.text, before.text, "only the text was meant to change");
    }
    assert_eq!(
        read_back, fixed,
        "the respelled rows are what landed, times and speakers intact"
    );
}

/// §5: "the retake pass answers in line numbers"; converting them to seconds is the app's arithmetic.
#[test]
fn sec_04_prepare_5_rules_b3_a_retake_answer_in_line_numbers_becomes_seconds() {
    // Five spoken lines, one second each, gapless: line n spans [n-1, n].
    let lines: Vec<MarkedLine> = (1..=5)
        .map(|n| MarkedLine {
            n,
            start: f64::from(n) - 1.0,
            end: f64::from(n),
            ..Default::default()
        })
        .collect();
    let mut marks = Marks::new(lines, 5.0);

    let outcome = marks.mark_abandoned_at(2, 3, Some(5), Trim::none(), 0.0);
    assert!(
        !tool_refused(&outcome),
        "a mark inside the session is accepted: {outcome}"
    );
    let mark = &marks.marks()[0];
    assert_eq!(
        (mark.from, mark.to),
        (2, 3),
        "the mark keeps the LINE numbers the model sent"
    );
    assert_eq!(mark.again, Some(5), "and `again` is a line number too");
    assert_eq!(
        mark.removed,
        (1.0, 3.0),
        "lines 2..3 are seconds 1.0..3.0: {:?}",
        mark.removed
    );
    assert_eq!(
        marks.marked_seconds(),
        2.0,
        "the marked total is the seconds, not the line count"
    );

    let bogus = marks.mark_abandoned_at(2, 99, None, Trim::none(), 0.0);
    assert!(
        tool_refused(&bogus),
        "line 99 of a five-line session is refused: {bogus}"
    );
    assert_eq!(marks.marks().len(), 1, "and nothing was added");
}

/// `tools::error` serialises `{"error": "…"}`, so a refusal is recognised by that shape, not a prefix.
fn tool_refused(answer: &str) -> bool {
    answer.starts_with("{\"error\"")
}

/// §5: "the join pass can only delete": its only mutating verb removes shown words, bounded to what was shown.
#[test]
fn sec_04_prepare_5_rules_b3_a_join_answer_can_only_delete() {
    let before: Vec<&str> = "the first take trailed off".split(' ').collect();
    let after: Vec<&str> = "and the next one begins here".split(' ').collect();
    let mut join = textedit::Join::new(&before, &after);

    // A drop removes the words nearest the join, so a cut cannot reach past the stumble it repairs.
    let shown = join.shown_count(Side::Before) + join.shown_count(Side::After);
    join.drop_words(Side::Before, 2);
    let taken = join.words_taken(Side::Before);
    assert_eq!(
        taken,
        vec!["trailed", "off"],
        "the two words before the join are what go: {taken:?}"
    );
    assert_eq!(
        join.dropped_count(Side::Before),
        2,
        "and the count is what it removed"
    );
    assert!(
        join.words_taken(Side::After).is_empty(),
        "the other side stands until it is dropped too"
    );
    let too_many = join.drop_words(Side::After, shown + 10);
    assert!(
        tool_refused(&too_many),
        "dropping more than was shown must be refused: {too_many}"
    );
    assert!(
        too_many.contains("only"),
        "and say how many were shown: {too_many}"
    );
    let mut kept = textedit::Join::new(&before, &after);
    kept.keep_join();
    assert_eq!(
        kept.dropped_count(Side::Before),
        0,
        "and it deletes nothing"
    );
}

/// §5: "'prefer the later saying' is the direction of the match": `dedupe_joins` un-keeps the earlier copy.
#[test]
fn sec_04_prepare_5_rules_b3_the_later_saying_is_the_direction_of_the_match() {
    let note = textedit::dedupe_note(12.0, "and that is the point");
    assert_eq!(
        note,
        "12: \"and that is the point\" said again straight after the cut -- the earlier one goes",
        "§6's wording, and it names WHICH copy goes"
    );

    // `a b | c | a b`: the run at the cut is the earlier copy, and its kept flags go.
    let words: Vec<String> = ["a", "b", "c", "a", "b"]
        .iter()
        .map(|w| (*w).to_string())
        .collect();
    let times: Vec<(f64, f64)> = (0..5).map(|i| (f64::from(i), f64::from(i) + 0.5)).collect();
    let mut kept = vec![true, true, false, true, true];
    let notes = textedit::dedupe_joins(&words, &times, &mut kept, &[]);
    assert_eq!(
        kept,
        vec![false, false, false, true, true],
        "the copy BEFORE the cut was un-kept; the later copy stands: {kept:?}"
    );
    assert_eq!(notes.len(), 1, "one note, naming the doubled saying");
    assert!(
        notes[0].contains("the earlier one goes"),
        "the note says which went: {notes:?}"
    );
    assert!(
        kept[3] && kept[4],
        "what was said last is what the video keeps"
    );
}

/// §5: "an empty marks file means 'asked, none'": a refused pass still writes an empty `retakes.tsv`, and
/// marking never touches the text files.
#[test]
fn sec_04_prepare_5_rules_b4_an_empty_marks_file_means_asked_none() {
    let tree = tree("b4-marks");
    let session_txt = tree.session_txt();
    fs::create_dir_all(session_txt.parent().expect("a parent")).expect("the folder");
    fs::write(
        &session_txt,
        "00:00-00:01 | mm:ss] NARRATOR: the words as said\n",
    )
    .expect("session.txt");
    let before = fs::read(&session_txt).expect("bytes");

    // S6's ceiling refusal; nine spoken lines pass §F1.9 S1's gate, so the ceiling is what answers.
    let spoken: Vec<MarkedLine> = (1..=9)
        .map(|n| MarkedLine {
            n,
            start: f64::from(n),
            end: f64::from(n) + 1.0,
            ..Default::default()
        })
        .collect();
    let refused = retakes::stage_marking(true, &spoken, &[], 90.0, 100.0);
    assert_eq!(
        refused,
        vec![retakes::ceiling_refusal(90.0, 100.0)],
        "the refusal is the whole log"
    );
    assert!(
        refused[0].contains("refused, nothing is marked"),
        "and it says nothing was marked: {}",
        refused[0]
    );
    retakes::write_marks(&tree, &[], &[], &[]).expect("the empty file is written on purpose");
    assert!(
        tree.retakes_tsv().is_file(),
        "§F1.9: the empty file IS written, not skipped"
    );
    assert_eq!(
        fs::read_to_string(tree.retakes_tsv()).expect("readable"),
        "",
        "and it is EMPTY — the marks list is empty, not the file missing"
    );
    assert_eq!(
        textfmt::read_retakes(&tree.retakes_tsv()).expect("parses"),
        Vec::<textfmt::Retake>::new(),
        "asked, none"
    );
    assert!(
        tree.retakes_tsv().try_exists().expect("exists"),
        "which is what tells Cut the pass ran"
    );

    assert_eq!(
        fs::read(&session_txt).expect("bytes"),
        before,
        "session.txt untouched by a marking pass"
    );

    let three: Vec<MarkedLine> = (1..=3)
        .map(|n| MarkedLine {
            n,
            start: f64::from(n),
            end: f64::from(n) + 1.0,
            ..Default::default()
        })
        .collect();
    assert!(
        retakes::too_few(&three),
        "three spoken lines cannot hold a retake"
    );
    assert!(
        retakes::empty_marks_log().contains("nothing to mark"),
        "{}",
        retakes::empty_marks_log()
    );
}

/// §5: "diarization failure is fatal after the ladder": every rung refusing is an `Err` naming the model.
#[test]
fn sec_04_prepare_5_rules_b5_diarization_is_fatal_only_after_the_whole_ladder() {
    assert_eq!(
        diarize::ladder().len(),
        3,
        "the ladder §5 says must be exhausted first"
    );

    let crowded = || {
        let mut turns = speaks(0, 1.0, 8.0, 6.0, 4);
        for slot in 1..7 {
            turns.extend(speaks(slot, 2.0 + f64::from(slot), 8.0, 6.0, 4));
        }
        turns
    };
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::<f64>::new()));
    let mut scan = {
        let asked = asked.clone();
        move |windows: &[(f64, f64)]| {
            asked
                .lock()
                .unwrap()
                .push(windows.iter().map(|(f, t)| t - f).fold(0.0f64, f64::max));
            Ok(windows.iter().map(|_| crowded()).collect())
        }
    };
    let mut place = |_: (f64, f64), _: &naivepost::diarize::Anchor| Ok(vec![]);
    let outcome = diar_scan::run(
        600.0,
        "sortformer-diar",
        "talk",
        &mut scan,
        &mut place,
        |_| (),
    );
    let error = match outcome {
        Ok(rung) => panic!(
            "a room no window can anchor must not succeed: {:?}",
            rung.window
        ),
        Err(error) => error,
    };
    assert!(
        error.contains("sortformer-diar"),
        "it names the model: {error}"
    );
    assert!(error.contains("anchor too long"), "and the reason: {error}");
    assert_eq!(
        asked.lock().unwrap().len(),
        diarize::ladder().len(),
        "and it was asked about EVERY rung before failing: {:?}",
        asked.lock().unwrap()
    );

    let mut scan_ok =
        |windows: &[(f64, f64)]| Ok(windows.iter().map(|_| two_voices()).collect::<Vec<_>>());
    let mut place_ok = |_: (f64, f64), _: &naivepost::diarize::Anchor| Ok(vec![]);
    let rung = diar_scan::run(
        600.0,
        "sortformer-diar",
        "talk",
        &mut scan_ok,
        &mut place_ok,
        |_| (),
    )
    .expect("a room the top rung can hold is not a failure");
    assert_eq!(rung.window, 90.0, "the first rung served");
}

/// §5: "no speech is a real case at every layer": ASR, diarization and the fixer each answer Ok.
#[test]
fn sec_04_prepare_5_rules_b5_no_speech_is_a_real_case_at_every_layer() {
    // Layer 1: the ASR (§F1.4 S4).
    let heard = asr::no_speech_log("slides");
    assert_eq!(
        heard, ">>> [slides] no speech found -- an empty transcript",
        "§F1.4 S4's wording"
    );
    assert!(
        heard.starts_with(">>> "),
        "it is a log line, not a failure line (!!!): {heard}"
    );

    // Layer 2: diarization; the empty turns.json is the resume marker for "nobody spoke".
    assert_eq!(
        diarize::no_voice_log("slides"),
        ">>> [slides] diarization: no voice long enough to anchor -- no turns"
    );
    let mut scan_none =
        |windows: &[(f64, f64)]| Ok(windows.iter().map(|_| vec![]).collect::<Vec<_>>());
    let mut place_none = |_: (f64, f64), _: &naivepost::diarize::Anchor| Ok(vec![]);
    let rung = diar_scan::run(
        600.0,
        "sortformer-diar",
        "slides",
        &mut scan_none,
        &mut place_none,
        |_| (),
    )
    .expect("no voice is an answer, not a failure");
    assert!(rung.turns.is_empty(), "and the answer is no turns at all");

    // Layer 3: the fixer; a missing transcript is a recording with nothing heard.
    let tree = tree("b5-silent");
    let lines = fix_transcripts::load_transcript(&tree, "never_recorded.wav")
        .expect("an absent transcript is a real case, not an error");
    assert!(
        lines.is_empty(),
        "nothing was heard, so nothing to fix: {lines:?}"
    );
}

fn turn(slot: u32, from: f64, to: f64) -> naivepost::requests::Turn {
    naivepost::requests::Turn {
        start_sample: (from * naivepost::transcribe::SAMPLE_RATE as f64) as u64,
        end_sample: (to * naivepost::transcribe::SAMPLE_RATE as f64) as u64,
        speaker_id: slot,
    }
}

/// One voice speaking `seconds` every `every` seconds from `from` — long enough to count as a voice.
fn speaks(
    slot: u32,
    from: f64,
    every: f64,
    seconds: f64,
    times: usize,
) -> Vec<naivepost::requests::Turn> {
    (0..times)
        .map(|at| {
            turn(
                slot,
                from + f64::from(at as u32) * every,
                from + f64::from(at as u32) * every + seconds,
            )
        })
        .collect()
}

/// A two-voice room any rung can anchor.
fn two_voices() -> Vec<naivepost::requests::Turn> {
    let mut turns = speaks(0, 1.0, 8.0, 6.0, 4);
    turns.extend(speaks(1, 3.0, 8.0, 6.0, 4));
    turns
}
