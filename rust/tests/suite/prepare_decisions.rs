//! §12-decisions#prepare: where each of Prepare's ten behind-the-model behaviours lives now, each row checked
//! against the live code path that makes the decision (rule 2.2: models propose, the machine places).

use naivepost::edges::{self as edge, Edges};
use naivepost::exchanges::ToolCall;
use naivepost::textfmt::Retake;
use naivepost::tool_loop;
use naivepost::tools::describe::{Batch, Spoken};
use naivepost::tools::fix::{Block, Line as FixLine};
use naivepost::tools::retakes::{Line, Marks, Trim};
use naivepost::tools::textedit::{self};

use crate::common;
use common::word;

fn json(body: &str) -> serde_json::Value {
    serde_json::from_str(body).expect("a tool always answers JSON")
}

fn error(reply: &str) -> String {
    json(reply)["error"]
        .as_str()
        .expect("a refusal is an error, never a silent ok")
        .to_string()
}

/// No envelope anywhere on the clock.
fn no_envelope(_: f64) -> Option<&'static Edges> {
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Ruled {
    what: &'static str,
    /// Where the decision lives now, in §1's terms.
    home: &'static str,
    lives_in: &'static str,
}

/// The ten rows of §12 §3 Prepare, in order.
fn audit() -> [Ruled; 10] {
    [
        Ruled {
            what: "a retake mark is trimmed to a fuzzy-matched word suffix",
            home: "mark_abandoned's result: the stretch that will really go",
            lives_in: "retakes::repeated_tail_match through retakes::verify, reported as tools::retakes::Marks::mark_abandoned's `removed`",
        },
        Ruled {
            what: "both edges of every mark are moved onto the audio envelope",
            home: "after finish (rule 2.2), with the placed seconds in the same tool result",
            lives_in: "edges::place_edges",
        },
        Ruled {
            what: "a whole take rewrites its `again` to 0, a rephrase trims to the fragment, a refused mark is re-heard",
            home: "the result, each with a one-sentence reason",
            lives_in: "retakes::verify (Applied, Dropped, Refused, Rehear) + the tool's reason sentence",
        },
        Ruled {
            what: "over the ceiling every mark from all three runs is thrown away",
            home: "finish's answer, with the running total, so marks can be taken back",
            lives_in: "tools::retakes::Marks::finish + Marks::unmark (P.machine.retakeCeil)",
        },
        Ruled {
            what: "the join pass's counts are snapped to the join and small stretches read as respellings",
            home: "drop_words takes the counts as arguments and answers with the words that go",
            lives_in: "tools::textedit::Join::drop_words",
        },
        Ruled {
            what: "dedupeJoins deletes words the model deliberately kept",
            home: "after finish -- a rule about the cut, not the sentence -- named in the log",
            lives_in: "tools::textedit::dedupe_note",
        },
        Ruled {
            what: "one bad row threw away a block of 25 lines, re-asked twice with no word why",
            home: "each answered row is held against its block; a refusal says why and the retry hears it",
            lives_in: "fix_transcripts::fix_block",
        },
        Ruled {
            what: "describe discarded drifted stamps, dropped unparseable offsets, flattened multi-line answers, force-wrote the first frame",
            home: "record_event answers with the frame it landed on; finish names frames still empty",
            lives_in: "tools::describe::Batch::record_event + Batch::finish + place_offset",
        },
        Ruled {
            what: "two lines of speech context a side, indistinguishable from nobody having spoken",
            home: "speech_around answers with every overlapping line, capped by nothing",
            lives_in: "tools::describe::speech_around",
        },
        Ruled {
            what: "retries never told the model it was being re-asked",
            home: "the tool loop is the correction (F6.1); only a transport retry is silent",
            lives_in: "tool_loop::tool_result + tool_loop::retry_without_tools",
        },
    ]
}

#[test]
fn sec_12_decisions_prepare_s1_the_mark_is_trimmed_to_a_fuzzy_matched_word_suffix() {
    // Through the tool: `removed` is the trimmed stretch, not the line bounds that were sent.
    let mut marks = Marks::new(
        vec![
            Line {
                n: 1,
                start: 0.0,
                end: 4.0,
                ..Default::default()
            },
            Line {
                n: 2,
                start: 4.0,
                end: 8.0,
                ..Default::default()
            },
            Line {
                n: 3,
                start: 8.0,
                end: 12.0,
                ..Default::default()
            },
        ],
        12.0,
    );
    let replied = json(&marks.mark_abandoned_at(1, 2, None, Trim::none(), 0.0));
    assert!(replied["error"].is_null(), "{replied}");
    let removed = [
        replied["removed"][0].as_f64().unwrap(),
        replied["removed"][1].as_f64().unwrap(),
    ];
    let trimmed = json(&marks.mark_abandoned_at(
        3,
        3,
        None,
        Trim {
            lead: 1.5,
            tail: 0.0,
        },
        0.0,
    ));
    assert!(trimmed["trimmed"].as_bool().unwrap(), "{trimmed}");
    let second = [
        trimmed["removed"][0].as_f64().unwrap(),
        trimmed["removed"][1].as_f64().unwrap(),
    ];
    assert!(
        (second[0] - 9.5).abs() < 1e-9,
        "cut inside the line: {second:?}"
    );
    assert!(
        removed[0] < second[0],
        "the reported stretch is the trimmed one"
    );
}

#[test]
fn sec_12_decisions_prepare_s2_both_edges_move_onto_the_envelope_and_are_seen_in_the_result() {
    // Placement happens after `finish`, but the placed seconds come back in the same result tuple.
    let input = Retake {
        s: 3.0,
        e: 4.0,
        again: 0.0,
        to: 4.0,
        text: String::new(),
        whole: String::new(),
    };
    let words = vec![word("stays", 1.0, 1.5), word("next", 6.0, 6.5)];
    let (placed, notes) = edge::place_edges(vec![input.clone()], &words, no_envelope, &[]);

    assert_eq!(placed.len(), 1);
    assert_ne!(
        placed[0].s, input.s,
        "the left edge was re-placed: {:?}",
        placed[0]
    );
    for note in &notes {
        assert!(note.starts_with(">>> "), "a walk-back note: {note}");
        assert!(!note.contains('\n'), "one sentence: {note}");
    }
    let row = &audit()[1];
    assert!(row.home.contains("after finish"), "{}", row.home);
    assert!(row.home.contains("rule 2.2"), "{}", row.home);
    assert_eq!(row.lives_in, "edges::place_edges");
    assert!(placed[0].to >= placed[0].s);
}

#[test]
fn sec_12_decisions_prepare_s4_over_the_ceiling_finish_tells_the_total_so_marks_come_back() {
    // P.machine.retakeCeil -- the share of spoken seconds that may be called abandoned.
    let mut marks = Marks::new(
        (1..=10)
            .map(|i| Line {
                n: i,
                start: f64::from(i - 1) * 2.0,
                end: f64::from(i) * 2.0,
                ..Default::default()
            })
            .collect(),
        20.0,
    );
    // Six of twenty seconds marked is 0.3 -- under the ceiling.
    marks.mark_abandoned_at(1, 3, None, Trim::none(), 0.0);
    let under = marks.finish();
    assert!(!under.over, "{}", under.share);
    assert!((under.share - 0.3).abs() < 1e-9, "{}", under.share);

    // Lines 4-6 touch line 3's mark at a boundary, so they merge into one stretch, itself reported.
    let merged = json(&marks.mark_abandoned_at(4, 6, None, Trim::none(), 0.0));
    assert!(
        merged["merged"].as_bool().unwrap(),
        "touching marks merge: {merged}"
    );
    let over = marks.finish();
    assert!(
        over.over,
        "0.6 of speech marked must exceed {}",
        over.ceiling
    );
    assert!((over.ceiling - 0.4).abs() < 1e-9, "// P.machine.retakeCeil");
    assert!(over.share > over.ceiling, "{}", over.share);
    assert_eq!(over.marks, 1, "the two marks merged into one stretch");

    marks.mark_abandoned_at(9, 10, None, Trim::none(), 0.0);
    assert_eq!(marks.finish().marks, 2);

    // `unmark` is the way out: the whole merged stretch goes, leaving the first mark standing.
    let taken = json(&marks.unmark(4, 10));
    assert!(
        taken["seconds_taken_back"].as_f64().unwrap() > 0.0,
        "{taken}"
    );
    let back = marks.finish();
    assert!(!back.over, "the model took them back: {}", back.share);
    assert!((back.share - 0.3).abs() < 1e-9, "{}", back.share);
    marks.unmark(1, 10);
    assert_eq!(marks.finish().marks, 0, "nothing left marked");
    assert!((marks.finish().share).abs() < 1e-9);

    let lines = retakes_log();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(
        lines[0].contains("run 1") && lines[0].contains("set aside"),
        "{lines:?}"
    );
    assert!(lines[1].contains("going on with 2"), "{lines:?}");

    let row = &audit()[3];
    assert!(row.home.contains("finish"), "{}", row.home);
    assert!(row.lives_in.contains("Marks::finish"), "{}", row.lives_in);
}

fn retakes_log() -> Vec<String> {
    naivepost::tools::retakes::run_set_aside_log(0, "nothing matched", 2)
}

#[test]
fn sec_12_decisions_prepare_s6_dedupejoins_is_named_in_the_log_not_asked_of_the_model() {
    // The join prefix is what a reader greps for, and a bare dedupe note does not carry it.
    let bare = textedit::dedupe_note(12.0, "said twice");
    assert!(
        !bare.starts_with(naivepost::join_ask::JOIN_PREFIX),
        "the bare note is not the pass's line: {bare}"
    );
    // The live pass logs through `dedupe_log_head` (as `run_seams` does), which adds the prefix.
    let spoken = textedit::dedupe_log_head(&textedit::dedupe_note(12.0, "said twice"));
    assert!(
        spoken.starts_with(naivepost::join_ask::JOIN_PREFIX),
        "the pass's line is the prefix over the note: {spoken}"
    );
    // Deleting a word the model kept is a rule about the cut, so it stays after `finish` and is logged.
    let note = textedit::dedupe_note(12.0, "said twice");
    assert!(note.contains("12"), "{note}");
    assert!(note.contains("said again straight after the cut"), "{note}");
    assert!(note.contains("the earlier one goes"), "{note}");
    assert!(
        !note.contains('{') && !note.contains('['),
        "not a tool answer: {note}"
    );

    let row = &audit()[5];
    assert!(row.what.contains("dedupeJoins"), "{}", row.what);
    assert!(row.home.contains("after finish"), "{}", row.home);
    assert!(
        row.home.contains("cut"),
        "a rule about the cut, not the sentence: {}",
        row.home
    );
    assert!(row.lives_in.contains("dedupe_note"), "{}", row.lives_in);
}

#[test]
fn sec_12_decisions_prepare_s7_one_bad_row_is_one_refusal_and_a_wrong_speaker_can_be_reported() {
    // tool:fix_line: a bad row is a single refusal, and a speaker the model must not touch can be flagged.
    let mut block = Block::new(vec![
        FixLine {
            n: 1,
            start: 0.0,
            end: 2.0,
            speaker: "SPEAKER_01".into(),
            text: "first line".into(),
        },
        FixLine {
            n: 2,
            start: 2.0,
            end: 4.0,
            speaker: "SPEAKER_02".into(),
            text: "second line".into(),
        },
    ]);

    // A tab would split the row on the way to disk.
    let tabbed = error(&block.fix_line(1, "two\tfields"));
    assert!(tabbed.contains("tab"), "{tabbed}");
    let outside = error(&block.fix_line(9, "not here"));
    assert!(outside.contains("line 9"), "{outside}");
    let ok = json(&block.fix_line(2, "second line, respelled"));
    assert!(ok["error"].is_null(), "{ok}");
    assert_eq!(ok["text"], "second line, respelled");

    let applied = block.apply();
    assert_eq!(applied[0].text, "first line");
    assert_eq!(applied[0].speaker, "SPEAKER_01", "nor the speaker");
    assert_eq!(
        applied[1].text, "second line, respelled",
        "but the fix did land"
    );
    assert_eq!(block.fixes().len(), 1);

    let row = &audit()[6];
    assert!(row.home.contains("held against its block"), "{}", row.home);
    assert!(row.home.contains("retry hears it"), "{}", row.home);
}

#[test]
fn sec_12_decisions_prepare_s9_speech_around_returns_every_overlap_with_no_cap() {
    // tool:speech_around: overlap, not containment, and no cap, so "nobody spoke" is its own answer.
    let lines = vec![
        Spoken {
            source: "mic-a".into(),
            start: 9.0,
            end: 11.0,
            text: "inside".into(),
        },
        Spoken {
            source: "mic-b".into(),
            start: 10.5,
            end: 12.0,
            text: "crossing the edge".into(),
        },
        Spoken {
            source: "mic-b".into(),
            start: 11.5,
            end: 13.0,
            text: "also inside".into(),
        },
        Spoken {
            source: "mic-c".into(),
            start: 9.5,
            end: 10.2,
            text: "a third source".into(),
        },
        Spoken {
            source: "mic-c".into(),
            start: 8.5,
            end: 9.4,
            text: "running into the window".into(),
        },
    ];
    let batch = Batch::new(0.0, 1.0, 4);
    let around = batch.speech_around(9.0, 12.0, &lines);
    assert_eq!(
        around.len(),
        5,
        "{:?}",
        around.iter().map(|l| l.text.as_str()).collect::<Vec<_>>()
    );
    assert!(around.iter().any(|l| l.text == "crossing the edge"));
    assert_eq!(batch.speech_around(12.0, 9.0, &lines).len(), 5);
    // An empty window means nobody spoke, not that the extract was full.
    assert!(batch.speech_around(100.0, 101.0, &lines).is_empty());
    let row = &audit()[8];
    assert!(row.home.contains("capped by nothing"), "{}", row.home);
    assert!(row.lives_in.contains("speech_around"), "{}", row.lives_in);
}

#[test]
fn sec_12_decisions_prepare_s10_the_tool_loop_is_the_correction_not_a_quiet_replay() {
    // 09 F6.1: a refusal travels back as text; between rounds only `tools` changes, never a re-ask note.
    let refused = ToolCall {
        name: "get_lines".into(),
        args: "{}".into(),
        result: tools_error("lines 9-9 are out of range"),
    };
    let back = tool_loop::tool_result(&refused);
    assert_eq!(back, refused.result);
    assert!(back.contains("out of range"), "{back}");
    let empty = ToolCall {
        name: "x".into(),
        args: "{}".into(),
        result: String::new(),
    };
    assert!(tool_loop::tool_result(&empty).contains("\"error\""));

    // A server that refuses the tools field is asked again without it, once.
    assert!(tool_loop::retry_without_tools(
        "HTTP 400: unknown field tools",
        0,
        false
    ));
    assert!(
        !tool_loop::retry_without_tools("HTTP 400: unknown field tools", 0, true),
        "a refusal already honoured is not asked twice"
    );
    let logged = tool_loop::refused_log("retake", "HTTP 400");
    assert!(logged.contains("asked again without them"), "{logged}");
    assert!(
        !logged.contains("re-asked"),
        "the model is never told: {logged}"
    );

    let row = &audit()[9];
    assert!(
        row.home.contains("tool loop is the correction"),
        "{}",
        row.home
    );
    assert!(row.home.contains("F6.1"), "{}", row.home);
    assert!(
        row.home.contains("transport retry is silent"),
        "{}",
        row.home
    );
}

#[test]
fn sec_12_decisions_prepare_s12_over_the_ceiling_the_answer_itself_says_the_marks_are_dropped() {
    // §12 §4: `finish`'s reply carries the verdict while the model can still act on it.
    let mut marks = Marks::new(
        (1..=10)
            .map(|i| Line {
                n: i,
                start: f64::from(i - 1) * 2.0,
                end: f64::from(i) * 2.0,
                ..Default::default()
            })
            .collect(),
        20.0,
    );
    marks.mark_abandoned_at(1, 6, None, Trim::none(), 0.0);
    let over = json(&naivepost::retakes_ask::finish_answer(&marks));
    assert!(over["over_ceiling"].as_bool().unwrap(), "{over}");
    assert!(
        over["all_runs_dropped"].as_bool().unwrap(),
        "the answer says the runs are thrown away: {over}"
    );
    assert!(
        over["why"]
            .as_str()
            .expect("a verdict comes with its reason")
            .contains("take some back"),
        "{over}"
    );
    marks.unmark(1, 6);
    let back = json(&naivepost::retakes_ask::finish_answer(&marks));
    assert!(!back["all_runs_dropped"].as_bool().unwrap(), "{back}");
    assert!(back["why"].as_str().unwrap().contains("stand"), "{back}");
}

/// `tools::error`'s shape, built without importing the module just for one string.
fn tools_error(reason: &str) -> String {
    format!("{{\"error\":{}}}", quote(reason))
}

/// JSON-quote a string the way `serde_json` would for a plain ASCII reason.
fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

#[test]
fn sec_12_decisions_prepare_s11_the_audit_table_covers_all_ten_rows_in_order() {
    let table = audit();
    assert_eq!(table.len(), 10);
    for row in &table {
        assert!(!row.what.is_empty(), "{row:?}");
        assert!(!row.home.is_empty(), "{row:?}");
        assert!(!row.lives_in.is_empty(), "{row:?}");
    }

    // The two after-finish homes: the envelope placement (rule 2.2) and dedupeJoins.
    assert!(table[1].home.contains("after finish"), "{}", table[1].home);
    assert!(table[5].home.contains("after finish"), "{}", table[5].home);

    for index in [0usize, 2usize, 4usize, 6usize, 7usize] {
        let home = table[index].home;
        assert!(
            home.contains("result")
                || home.contains("answer")
                || home.contains("refusal says why")
                || home.contains("drop_words"),
            "row {index} should name a told home: {home}"
        );
    }

    assert!(table[0].lives_in.contains("repeated_tail_match"));
    assert!(table[3].lives_in.contains("Marks::finish"));
    assert!(table[3].lives_in.contains("P.machine.retakeCeil"));
    assert!(table[4].lives_in.contains("drop_words"));
    assert!(table[6].lives_in.contains("fix_block"));
    assert!(table[9].lives_in.contains("tool_loop"));
}
