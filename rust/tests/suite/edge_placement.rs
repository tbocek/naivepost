//! F1.11 Place the edges of a mark — word times fence the edge, the envelope chooses inside the fence; without them
//! the mono envelope alone. Envelopes are hand-written at 200 Hz (5 ms buckets): room 8 bytes, a word 120.

use naivepost::edges::{self as edge, Edges, Lane};
use naivepost::layout::Tree;
use naivepost::textfmt::Retake;
use naivepost::wave::{self};

use crate::common;
use common::word;

const HZ: f64 = 200.0;
const ROOM: u8 = 8;
const WORD: u8 = 120;

fn wave(total: f64, spans: &[(f64, f64, u8)]) -> naivepost::wave::Wave {
    common::wave(total, spans, HZ, ROOM)
}

fn edges(total: f64, spans: &[(f64, f64, u8)]) -> Edges {
    Edges::new(wave(total, spans), 0.0)
}

fn mark(s: f64, e: f64, again: f64, to: f64) -> Retake {
    Retake {
        s,
        e,
        again,
        to,
        text: String::new(),
        whole: String::new(),
    }
}

fn none(_: f64) -> Option<&'static Edges> {
    None
}

#[test]
fn f1_11_s1_the_cut_ends_after_the_last_word_that_stays() {
    // The word's tail is followed first: 1.5-1.62 at 90 bytes is still the word (tail level 120 - 44 = 76).
    let e = edges(8.0, &[(1.0, 1.5, WORD), (1.5, 1.62, 90)]);
    let w = word("stays", 1.0, 1.5);

    let end = e.end_after(&w, 3.0);
    assert!(end > w.e, "the edge leaves the aligner's time");
    assert!(end <= 3.0, "and never reaches the next word's start");
    assert_eq!(end, 1.62, "followed to where its own sound drops");

    let wide = edges(8.0, &[(1.0, 1.5, WORD), (1.5, 1.62, 90)]);
    assert_eq!(wide.end_after(&w, 4.0), 1.62);
}

#[test]
fn f1_11_s1_a_fence_with_no_width_never_asks_the_sound() {
    // The aligner returns words back to back: 72 of the 114 edges measured on the ETH lecture sit on an aligned time.
    let e = edges(8.0, &[(1.0, 2.0, WORD)]);
    assert_eq!(e.end_after(&word("stays", 1.0, 1.5), 1.5), 1.5);
    assert_eq!(
        e.end_after(&word("stays", 1.0, 1.5), 1.2),
        1.5,
        "not even past the limit"
    );
}

#[test]
fn f1_11_s1_without_an_envelope_a_hair_past_the_word_is_all_there_is() {
    // P.machine.wordPad
    assert_eq!(edge::WORD_PAD, 0.08);
    let w = word("stays", 1.0, 1.5);

    let (marks, notes) = edge::place_edges(
        vec![mark(3.0, 4.0, 0.0, 4.0)],
        std::slice::from_ref(&w),
        none,
        &[],
    );
    assert_eq!(marks[0].s, 1.58, "a pad after the last word that stays");
    assert_eq!(
        notes,
        vec![">>> 00:01: the cut ends 1.42s earlier, after the last word that stays".to_string()]
    );

    let (marks, _) = edge::place_edges(vec![mark(1.52, 4.0, 0.0, 4.0)], &[w], none, &[]);
    assert_eq!(marks[0].s, 1.52);
}

#[test]
fn f1_11_s2_nothing_said_between_lets_the_whole_gap_go() {
    let e = edges(8.0, &[(5.0, 5.4, WORD)]);
    let words = [word("first", 5.0, 5.4)];
    let lookup = |_: f64| Some(&e);

    let (marks, notes) = edge::place_edges(vec![mark(1.0, 4.0, 5.0, 4.0)], &words, lookup, &[]);
    // The cut resumes a pad (0.05 s) ahead of the first trough before the word, not 0.4 s of room earlier.
    assert_eq!(
        marks[0].to, 4.945,
        "a pad ahead of the word, in the quiet before it"
    );
    assert_eq!(
        notes,
        vec![
            ">>> 00:01: the cut resumes at 00:04, just before the retake's first word".to_string()
        ]
    );

    let (marks, _) = edge::place_edges(vec![mark(1.0, 4.0, 5.0, 4.0)], &words, none, &[]);
    assert_eq!(marks[0].to, 4.92);
}

#[test]
fn f1_11_s2_a_word_between_holds_the_edge_at_the_words() {
    let e = edges(8.0, &[(5.0, 5.4, WORD)]);
    // Something was said between the abandoned attempt and the retake, so only the words go.
    let words = [word("first", 5.0, 5.4), word("in between", 4.4, 4.8)];

    let (marks, notes) = edge::place_edges(
        vec![mark(1.0, 4.0, 5.0, 4.0)],
        &words,
        |_: f64| Some(&e),
        &[],
    );
    assert_eq!(marks[0].to, 4.0, "the mark keeps the width its words have");
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn f1_11_s3_the_cut_ends_where_the_sound_before_it_stops() {
    // P.machine.edgeReach, edgePad
    assert_eq!(edge::EDGE_REACH, 0.8);
    assert_eq!(edge::EDGE_PAD, 0.05);

    let e = edges(8.0, &[(2.0, 2.5, WORD)]);
    assert_eq!(e.end_before(2.9), 2.55);

    // Deep inside a long run there is nothing to step back to within the reach.
    let inside = edges(8.0, &[(1.6, 2.5, WORD)]);
    assert_eq!(inside.end_before(2.4), 2.4);
}

#[test]
fn f1_11_s3_a_late_stamp_moves_back_to_its_own_onset() {
    assert_eq!(edge::LATE_STAMP, 0.6);

    let e = edges(12.0, &[(4.0, 4.6, WORD)]);
    assert_eq!(e.start_at(4.35), 3.95);

    // Over half a second of quiet before the stamp: moving forward would clip the very word it names.
    let e = edges(12.0, &[(3.6, 4.2, WORD)]);
    assert_eq!(e.start_at(5.0), 5.0);
}

#[test]
fn f1_11_s3_nothing_within_reach_moves_the_edge_at_all() {
    let e = edges(8.0, &[(2.0, 2.5, WORD)]);
    let talking = edges(8.0, &[(1.0, 4.0, WORD)]);
    assert_eq!(talking.end_before(3.5), 3.5, "no quiet to step back into");
    assert_eq!(e.end_before(3.5), 3.5, "the sound is a whole second away");
    assert_eq!(e.start_at(1.0), 1.0);

    let short = edges(2.0, &[(0.5, 1.0, WORD)]);
    assert_eq!(short.end_before(9.0), 9.0);
    assert_eq!(short.start_at(-1.0), -1.0);
}

#[test]
fn f1_11_s4_the_floor_is_the_quiet_end_of_four_seconds_either_side() {
    // The floor is the 20th percentile of ±4 s, raised to max(3x, +8): 8 -> 24 bytes here.
    let spoken = edges(12.0, &[(3.6, 4.4, WORD)]);
    assert_eq!(spoken.floor(4.0), 24);

    // Mostly talking: the floor clamps to 255, so nothing counts as quiet and the words say where to cut.
    let loud = edges(12.0, &[(1.0, 7.0, WORD)]);
    assert_eq!(loud.floor(1.5), u8::MAX);

    let mixed = Edges::new(wave(12.0, &[(3.6, 4.4, WORD), (7.0, 8.0, 40)]), 0.0);
    assert_eq!(mixed.floor(4.0), 24);

    assert_eq!(spoken.floor(900.0), u8::MAX);
}

#[test]
fn f1_11_s4_a_tail_is_twelve_db_under_the_word_and_never_under_the_room() {
    // P.machine.edgeTailDb = 12 on the meter scale: 12 * 255 / 70 = 44 bytes.
    assert_eq!(edge::EDGE_TAIL_DB, 12.0);
    let e = edges(8.0, &[(1.0, 1.5, WORD)]);

    assert!(e.end_after(&word("stays", 1.0, 1.5), 3.0) >= 1.5);
    // A breath 20 dB or more under the word is under this; a trailing consonant a few dB under is not.
    let with_breath = edges(8.0, &[(1.0, 1.5, WORD), (1.55, 1.7, 30)]);
    assert_eq!(with_breath.end_after(&word("stays", 1.0, 1.5), 3.0), 1.5);
    let with_consonant = edges(8.0, &[(1.0, 1.5, WORD), (1.5, 1.7, 90)]);
    assert_eq!(with_consonant.end_after(&word("stays", 1.0, 1.5), 3.0), 1.7);
}

#[test]
fn f1_11_s5_the_byte_scale_is_treated_as_a_minus_seventy_dbfs_meter() {
    // The cache holds linear peaks while the tail level and floor read a byte as a -70...0 dBFS meter.
    let e = edges(8.0, &[(1.0, 1.5, WORD)]);
    assert!(e.floor(1.2) <= 148, "a room is far under the -30 dBFS line");

    let loud = edges(8.0, &[(1.0, 1.5, WORD), (1.5, 1.7, 148)]);
    assert_eq!(loud.end_after(&word("stays", 1.0, 1.5), 3.0), 1.7);
    let faint = Edges::new(wave(12.0, &[(1.0, 7.0, WORD), (7.0, 7.4, 20)]), 0.0);
    assert_eq!(faint.floor(7.2), 24, "the room is the talking's floor");
    assert!(
        20 < faint.floor(7.2),
        "20 bytes of hum is silence to this rule"
    );
}

#[test]
fn f1_11_s5_one_silent_bucket_at_a_word_s_end_stops_the_tail() {
    // A single silent 5 ms bucket is enough to stop the tail walk.
    let mut envelope = wave(8.0, &[(1.0, 1.5, WORD)]);
    envelope.chans[0][300] = 0;
    let e = Edges::new(envelope, 0.0);

    assert_eq!(e.end_after(&word("stays", 1.0, 1.5), 3.0), 1.5);
}

#[test]
fn f1_11_s6_both_edges_of_a_mark_land_on_the_sound() {
    let e = edges(12.0, &[(1.0, 1.5, WORD), (1.5, 1.62, 90), (5.0, 5.4, WORD)]);
    let words = [word("stays", 1.0, 1.5), word("again", 5.0, 5.4)];

    let (marks, notes) = edge::place_edges(
        vec![mark(2.0, 3.0, 5.0, 3.0)],
        &words,
        |_: f64| Some(&e),
        &[],
    );
    assert_eq!((marks[0].s, marks[0].to), (1.62, 4.945));
    assert_eq!(
        notes,
        vec![
            ">>> 00:01: the cut ends 0.38s earlier, after the last word that stays".to_string(),
            ">>> 00:01: the cut resumes at 00:04, just before the retake's first word".to_string(),
        ]
    );
}

#[test]
fn f1_11_s6_no_envelope_leaves_a_mark_without_word_times_alone() {
    let before = vec![mark(2.0, 3.0, 5.0, 3.0)];
    let (marks, notes) = edge::place_edges(before.clone(), &[], none, &[]);
    assert_eq!(
        marks[0].s, 2.0,
        "nothing to ask, nothing to move the cut's start"
    );
    // With no envelope `again` itself is where it resumes.
    assert_eq!(marks[0].to, 5.0);
    assert_eq!(
        notes,
        vec![">>> 00:02: the cut resumes at 00:05, where the retake starts to sound".to_string()]
    );

    let e = edges(12.0, &[(1.6, 1.9, WORD), (4.4, 5.0, WORD)]);
    let (moved, notes) = edge::place_edges(before, &[], |_: f64| Some(&e), &[]);
    assert!(moved[0].s < 2.0);
    assert_eq!(notes.len(), 2, "both edges moved");
    assert!(
        notes[0].contains("where the sound before it stops"),
        "{notes:?}"
    );
    assert!(notes[1].contains("where the retake starts to sound"));

    let (worded, word_notes) = edge::place_edges(
        vec![mark(2.0, 3.0, 5.0, 3.0)],
        &[word("stays", 1.0, 1.5), word("again", 5.0, 5.4)],
        |_: f64| Some(&e),
        &[],
    );
    assert!(word_notes[0].contains("after the last word that stays"));
    assert!(!word_notes
        .iter()
        .any(|n| n.contains("the sound before it stops")));
    // The word branch never moves an edge onto a sound the words did not release.
    assert_eq!(worded[0].s, 1.5);
}

#[test]
fn f1_11_s6_another_recording_speech_holds_the_resume_edge() {
    let e = edges(12.0, &[(5.0, 5.4, WORD)]);
    // Somebody else is talking in that gap on another recording: the mark cannot resume over them.
    let (marks, notes) = edge::place_edges(
        vec![mark(1.0, 4.0, 5.0, 3.0)],
        &[],
        |_: f64| Some(&e),
        &[(4.2, 4.9)],
    );
    assert_eq!(marks[0].to, 3.0);
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn f1_11_s6_the_reach_and_the_pads_are_the_scored_numbers() {
    // Scored against three hand-cut projects (ETH, admin, rep): kept exactly as measured.
    assert_eq!(edge::EDGE_REACH, 0.8);
    assert_eq!(edge::EDGE_PAD, 0.05);
    assert_eq!(edge::LATE_STAMP, 0.6);
    assert_eq!(edge::EDGE_TAIL_DB, 12.0);
    assert_eq!(edge::EDGE_TAIL_MAX, 0.25);
    assert_eq!(edge::TROUGH_REACH, 0.4);
}

/// Unique per process and tag, nothing shared between tests.
fn temp_tree(tag: &str) -> Tree {
    let dir = std::env::temp_dir().join(format!(
        "naivepost-edges-{tag}-{}-{}.naivepost",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    Tree::new(&dir).unwrap()
}

const STAMPED_SIZE: i64 = 4_096;
const STAMPED_MTIME: i64 = 1_700_000_000;

#[test]
fn f1_11_s6_a_cached_lane_is_read_and_a_missing_one_is_left_out() {
    let tree = temp_tree("lane-present");
    let w = wave(8.0, &[(2.0, 2.5, WORD)]);
    wave::write(&tree, "lecture", &w, STAMPED_SIZE, STAMPED_MTIME).unwrap();

    // No cache file: nothing contributed and no error (F1.11's "Without: mono envelope alone").
    let held = edge::load(
        &tree,
        &[
            Lane {
                key: "lecture".into(),
                off: 0.0,
                size: STAMPED_SIZE,
                mtime: STAMPED_MTIME,
            },
            Lane {
                key: "mic".into(),
                off: 30.0,
                size: 1,
                mtime: 1,
            },
        ],
    );
    assert_eq!(
        held.len(),
        1,
        "only the lane with a cache is held: {held:?}"
    );
    assert_eq!(held[0].0.key, "lecture");
    assert_eq!(
        held[0].1.off, 0.0,
        "the lane keeps its own place on the session clock"
    );
}

#[test]
fn f1_11_s6_a_stale_cache_is_no_envelope_at_all() {
    let tree = temp_tree("stale");
    let w = wave(8.0, &[(2.0, 2.5, WORD)]);
    wave::write(&tree, "lecture", &w, STAMPED_SIZE, STAMPED_MTIME).unwrap();

    // The recording was replaced (size differs): a stale envelope would move a cut onto sound no longer there.
    let held = edge::load(
        &tree,
        &[Lane {
            key: "lecture".into(),
            off: 0.0,
            size: STAMPED_SIZE + 1,
            mtime: STAMPED_MTIME,
        }],
    );
    assert!(
        held.is_empty(),
        "a cache stamped against another file is not this recording's"
    );

    // With nothing held, P.machine.wordPad = 0.08 s past the last word that stays (1.5 -> 1.58).
    let mut lookup = edge::finder(&held);
    let (marks, notes) = edge::place_edges(
        vec![mark(3.0, 4.0, 0.0, 4.0)],
        &[word("stays", 1.0, 1.5)],
        &mut lookup,
        &[],
    );
    assert_eq!(
        marks[0].s, 1.58,
        "the word pad, not the discarded envelope, placed the edge"
    );
    assert!(
        !notes
            .iter()
            .any(|n| n.contains("the sound before it stops")),
        "{notes:?}"
    );
}

#[test]
fn f1_11_s6_the_finder_picks_the_lane_that_is_actually_playing() {
    let tree = temp_tree("two-lanes");
    let first = wave(30.0, &[(2.0, 2.5, WORD)]);
    let second = wave(30.0, &[(2.0, 2.5, 200)]);
    wave::write(&tree, "cam-a", &first, STAMPED_SIZE, STAMPED_MTIME).unwrap();
    wave::write(&tree, "cam-b", &second, STAMPED_SIZE, STAMPED_MTIME).unwrap();

    let held = edge::load(
        &tree,
        &[
            Lane {
                key: "cam-a".into(),
                off: 0.0,
                size: STAMPED_SIZE,
                mtime: STAMPED_MTIME,
            },
            Lane {
                key: "cam-b".into(),
                off: 30.0,
                size: STAMPED_SIZE,
                mtime: STAMPED_MTIME,
            },
        ],
    );
    assert_eq!(held.len(), 2);
    let lookup = edge::finder(&held);

    let at = |t: f64| lookup(t).map(|e| e.off);
    assert_eq!(at(10.0), Some(0.0), "midway through the first take");
    // The boundary belongs to the take that starts then.
    assert_eq!(at(30.0), Some(30.0), "a take beginning at t owns t");
    assert_eq!(
        at(31.5),
        Some(30.0),
        "and everything after it until the next lane"
    );
    assert_eq!(at(-0.5), None);
}

#[test]
fn f1_11_s6_a_live_envelope_moves_the_mark_earlier_through_the_cache() {
    let tree = temp_tree("live-earlier");
    // No word times: P.eng.edgeReachSeconds covers the 0.5 s of quiet, the cut lands at 5.9 + 0.05, via the cache.
    let w = wave(12.0, &[(5.0, 5.9, WORD)]);
    wave::write(&tree, "lecture", &w, STAMPED_SIZE, STAMPED_MTIME).unwrap();

    let held = edge::load(
        &tree,
        &[Lane {
            key: "lecture".into(),
            off: 0.0,
            size: STAMPED_SIZE,
            mtime: STAMPED_MTIME,
        }],
    );
    assert_eq!(held.len(), 1);
    let mut lookup = edge::finder(&held);

    let (marks, notes) = edge::place_edges(vec![mark(6.4, 7.0, 0.0, 7.0)], &[], &mut lookup, &[]);
    assert_eq!(
        marks[0].s, 5.95,
        "off the last sound bucket plus the edge pad"
    );
    assert!(
        notes
            .iter()
            .any(|n| n.contains("the sound before it stops")),
        "the envelope branch says so: {notes:?}"
    );
}

#[test]
fn f1_11_s6_a_live_envelope_moves_the_resume_edge_later_through_the_cache() {
    let tree = temp_tree("live-resume");
    // The stamp is 0.4 s late, inside P.eng.lateStampSeconds = 0.6, so the cut resumes at the onset less the pad.
    let w = wave(16.0, &[(10.0, 11.0, WORD)]);
    wave::write(&tree, "lecture", &w, STAMPED_SIZE, STAMPED_MTIME).unwrap();

    let held = edge::load(
        &tree,
        &[Lane {
            key: "lecture".into(),
            off: 0.0,
            size: STAMPED_SIZE,
            mtime: STAMPED_MTIME,
        }],
    );
    assert_eq!(held.len(), 1);
    let mut lookup = edge::finder(&held);

    // again = 10.4 (the late stamp), to starts at 8.0: the resume edge has to travel forward.
    let (marks, notes) = edge::place_edges(vec![mark(2.0, 3.0, 10.4, 8.0)], &[], &mut lookup, &[]);
    assert_eq!(marks[0].to, 9.95, "the cached onset less the edge pad");
    assert!(
        notes.iter().any(|n| n.contains("the cut resumes at")),
        "the resume branch says so: {notes:?}"
    );
}
