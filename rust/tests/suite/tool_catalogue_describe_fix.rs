//! §02-services §3 directive B, 3.2 Describe and 3.3 Fix: one bad row is refused alone rather than dropped
//! silently or costing the whole block.

use naivepost::tools::describe::{Batch, MissingReason, Spoken};
use naivepost::tools::fix::{Block, Line};

/// Four frames one second apart, from 12 s into the session.
fn batch() -> Batch {
    Batch::new(12.0, 1.0, 4)
}

/// Replaces a second recording of the same frame, and refuses a frame outside the batch.
#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s2_record_event_names_the_frame() {
    let mut b = batch();

    // 1-based: frame 3 is 14 s into the session, and the second comes back rather than the index.
    let body = b.record_event(3, "the slide changes", false);
    assert!(body.contains("\"frame\":3"), "{body}");
    assert!(body.contains("14"), "{body}");
    assert!(body.contains("the slide changes"), "{body}");
    assert!(body.contains("\"replaced\":false"), "{body}");

    // A plain ok would leave the model believing its first words were still there.
    let again = b.record_event(3, "the speaker stands up", false);
    assert!(again.contains("\"replaced\":true"), "{again}");
    assert_eq!(b.events().len(), 1);
    assert_eq!(b.events()[0].text, "the speaker stands up");

    // Refused, not clamped: filing the words on the last frame would invent an event nobody described.
    for off in [0, 5, 9] {
        let body = b.record_event(off, "words", false);
        let parsed: serde_json::Value = serde_json::from_str(&body).expect("a refusal is JSON");
        let reason = parsed["error"].as_str().unwrap();
        assert!(reason.contains(&off.to_string()), "{reason}");
        assert!(reason.contains("1..=4"), "{reason}");
    }
    assert_eq!(b.events().len(), 1, "a refused frame records nothing");

    let body = b.record_event(2, "nothing changes", true);
    assert!(body.contains("\"calm\":true"), "{body}");

    let mut b = batch();
    b.record_event(4, "late", false);
    b.record_event(1, "early", false);
    let frames: Vec<usize> = b.events().iter().map(|e| e.frame).collect();
    assert_eq!(frames, vec![4, 1]);
    let sorted: Vec<usize> = b.events_sorted().iter().map(|e| e.frame).collect();
    assert_eq!(sorted, vec![1, 4]);
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s2_an_empty_state_clears_it() {
    let mut b = batch();
    let body = b.set_state("a lecture hall, one speaker at a lectern");
    assert!(body.contains("lecture hall"), "{body}");
    assert_eq!(b.state(), Some("a lecture hall, one speaker at a lectern"));

    // A state that outlives what it describes is read forward through every later chunk.
    let body = b.set_state("");
    assert!(body.contains("\"cleared\":true"), "{body}");
    assert_eq!(b.state(), None);

    b.set_state("still here");
    b.set_state("   \n  ");
    assert_eq!(b.state(), None);

    b.set_state("lap 3 of 5,\nthe red car last");
    assert_eq!(b.state().unwrap(), "lap 3 of 5, the red car last");
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s2_speech_around_takes_every_source() {
    let b = batch();
    // One recording has six lines in range: a cap would silently drop four.
    let lines = vec![
        Spoken {
            source: "cam".into(),
            start: 8.0,
            end: 10.0,
            text: "before the window".into(),
        },
        Spoken {
            source: "cam".into(),
            start: 13.0,
            end: 14.0,
            text: "inside".into(),
        },
        Spoken {
            source: "mic".into(),
            start: 15.0,
            end: 16.0,
            text: "other recording".into(),
        },
        Spoken {
            source: "mic".into(),
            start: 12.5,
            end: 13.5,
            text: "straddling the edge".into(),
        },
        Spoken {
            source: "mic".into(),
            start: 40.0,
            end: 41.0,
            text: "far away".into(),
        },
        Spoken {
            source: "cam".into(),
            start: 20.0,
            end: 21.0,
            text: "after".into(),
        },
    ];

    let found = b.speech_around(12.0, 16.0, &lines);
    let texts: Vec<&str> = found.iter().map(|line| line.text.as_str()).collect();
    // Overlap, not containment.
    assert!(texts.contains(&"straddling the edge"), "{texts:?}");
    assert_eq!(
        found.iter().filter(|l| l.source == "mic").count(),
        2,
        "{texts:?}"
    );
    assert_eq!(
        found.iter().filter(|l| l.source == "cam").count(),
        1,
        "{texts:?}"
    );
    assert!(!texts.contains(&"before the window"), "{texts:?}");
    assert!(!texts.contains(&"far away"), "{texts:?}");
    assert!(!texts.contains(&"after"), "{texts:?}");

    assert_eq!(b.speech_around(16.0, 12.0, &lines).len(), found.len());
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s2_finish_asks_for_the_gaps() {
    let mut b = batch();
    b.record_event(2, "a hand reaches off frame", false);
    let missing = b.finish();
    let frames: Vec<usize> = missing.iter().map(|m| m.frame).collect();
    assert_eq!(frames, vec![1, 3, 4]);
    // The opening second is asked for as itself: with nothing before it, "same" points nowhere.
    assert_eq!(missing[0].reason, MissingReason::FirstFrameWithNoHistory);
    assert_eq!(missing[1].reason, MissingReason::NoEvent);
    assert_eq!(
        missing[0].at, 12.0,
        "the missing frame is named by its session second"
    );

    let mut b = batch();
    for frame in 2..=4 {
        b.record_event(frame, "moving on", false);
    }
    b.record_event(1, "Same.", false);
    let missing = b.finish();
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert_eq!(missing[0].frame, 1);
    assert_eq!(missing[0].reason, MissingReason::FirstFrameWithNoHistory);

    let mut b = batch().with_history();
    for frame in 1..=4 {
        let text = if frame == 1 { "same view" } else { "moving on" };
        b.record_event(frame, text, false);
    }
    assert!(b.finish().is_empty(), "{:?}", b.finish());

    let mut b = batch();
    for frame in 1..=4 {
        b.record_event(frame, "something happens", false);
    }
    assert!(b.finish().is_empty());
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s3_one_bad_row_is_one_refusal() {
    let mut block = Block::new(vec![
        Line {
            n: 1,
            start: 0.0,
            end: 2.0,
            speaker: "1".into(),
            text: "asr one".into(),
        },
        Line {
            n: 2,
            start: 2.0,
            end: 4.0,
            speaker: "2".into(),
            text: "asr two".into(),
        },
        Line {
            n: 3,
            start: 4.0,
            end: 6.0,
            speaker: "1".into(),
            text: "asr three".into(),
        },
    ]);

    let body = block.fix_line(2, "respelled two");
    assert!(body.contains("\"line\":2"), "{body}");
    // A line no fix_line named keeps its ASR text.
    let applied = block.apply();
    assert_eq!(applied[0].text, "asr one");
    assert_eq!(applied[1].text, "respelled two");
    assert_eq!(applied[2].text, "asr three");

    // The other two lines keep their fixes rather than being thrown away with it.
    let body = block.fix_line(9, "somewhere else");
    let reason = serde_json::from_str::<serde_json::Value>(&body).unwrap()["error"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(reason.contains("9"), "{reason}");
    assert!(reason.contains("1..=3"), "{reason}");
    assert_eq!(block.fixes().len(), 1);

    // A tab is transcript.txt's field separator: it would arrive on disk as two rows.
    let body = block.fix_line(2, "two\tfields");
    let reason = serde_json::from_str::<serde_json::Value>(&body).unwrap()["error"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(reason.contains("tab"), "{reason}");
    assert!(reason.contains("line 2"), "{reason}");
    assert_eq!(
        block.fixes()[0].1,
        "respelled two",
        "the refusal changed nothing"
    );

    // `fix_line` takes a number and words only, so a fix cannot move a line in time or reassign it.
    block.fix_line(1, "respelled one");
    let applied = block.apply();
    assert_eq!((applied[0].start, applied[0].end), (0.0, 2.0));
    assert_eq!(applied[0].speaker, "1");

    block.fix_line(1, "respelled again");
    assert_eq!(block.fixes().iter().filter(|(n, _)| *n == 1).count(), 1);
    assert_eq!(block.apply()[0].text, "respelled again");

    // An empty block says so instead of refusing every number with a range it cannot print.
    let mut none = Block::new(Vec::new());
    let body = none.fix_line(1, "anything");
    assert!(body.contains("no lines"), "{body}");
}
