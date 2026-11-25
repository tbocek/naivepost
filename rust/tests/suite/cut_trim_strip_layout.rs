// F2.8 (Trim and move) — the geometry the Cut page's strip paints, hand-computed at 4 px per second
// (`cut_screen::ZOOM_AT_OPEN`); the draw callback holds no arithmetic of its own.

use naivepost::cut_trim as trim;

use crate::common;
use common::clip;

const PPS: f64 = 4.0;

#[test]
fn f2_8_s1_clip_boxes_map_seconds_to_pixels_at_the_strips_zoom() {
    let segs = vec![clip(0.0, 9.5), clip(10.0, 30.0), clip(40.0, 70.0)];
    let boxes = trim::clip_boxes(&segs, PPS);

    assert_eq!(boxes.len(), 3, "one box per segment, none dropped");
    assert_eq!((boxes[0].x, boxes[0].w, boxes[0].index), (0.0, 38.0, 0));
    assert_eq!((boxes[1].x, boxes[1].w, boxes[1].index), (40.0, 80.0, 1));
    assert_eq!((boxes[2].x, boxes[2].w, boxes[2].index), (160.0, 120.0, 2));
    assert!(
        boxes.iter().all(|b| !b.insert),
        "footage segments are drawn as trimmable clips"
    );
}

#[test]
fn f2_8_s1_a_zero_or_backwards_segment_draws_no_width() {
    let boxes = trim::clip_boxes(&[clip(20.0, 20.0), clip(30.0, 25.0)], PPS);
    assert_eq!(boxes[0].w, 0.0);
    assert_eq!(
        boxes[1].w, 0.0,
        "backwards length clamps to zero, never negative"
    );
    assert_eq!(
        boxes[1].x, 120.0,
        "its left edge still reads from its own start"
    );
}

/// F2.8 S1: the ruler row, spelled like `spec/img/05-trim.png`: `0:00`, `0:30`, `1:00`, no tenth.
#[test]
fn f2_8_s1_ruler_ticks_are_whole_second_marks_laid_out_at_the_same_zoom() {
    let ticks = trim::ruler_ticks(90.0, PPS, 30.0);
    let labels: Vec<&str> = ticks.iter().map(|(_, l)| l.as_str()).collect();
    assert_eq!(
        labels,
        vec!["00:00", "00:30", "01:00", "01:30"],
        "the picture's spelling, minus the playhead's tenth"
    );
    let xs: Vec<f64> = ticks.iter().map(|(x, _)| *x).collect();
    assert_eq!(
        xs,
        vec![0.0, 120.0, 240.0, 360.0],
        "a tick every 30 s is a tick every 120 px at 4 px/s"
    );
}

/// A 0.2 s step stays on its own tenths however far it runs.
#[test]
fn f2_8_s1_sub_second_ticks_carry_their_tenth_and_never_repeat() {
    let half: Vec<String> = trim::ruler_ticks(2.0, PPS, 0.5)
        .into_iter()
        .map(|(_, label)| label)
        .collect();
    assert_eq!(
        half,
        ["00:00.0", "00:00.5", "00:01.0", "00:01.5", "00:02.0"]
    );
    let fifth: Vec<String> = trim::ruler_ticks(60.0, PPS, 0.2)
        .into_iter()
        .map(|(_, label)| label)
        .collect();
    let mut unique = fifth.clone();
    unique.dedup();
    assert_eq!(unique.len(), fifth.len(), "no two ticks read the same");
    assert_eq!(
        fifth.last().map(String::as_str),
        Some("01:00.0"),
        "no drift"
    );
}

/// A mark with no footage under it is dropped; a nonsense span, zoom or spacing gives no ticks instead of looping.
#[test]
fn f2_8_s1_ruler_ticks_stop_at_the_end_and_survive_nonsense() {
    let ticks = trim::ruler_ticks(65.0, PPS, 30.0);
    assert_eq!(
        ticks.len(),
        3,
        "0, 30, 60 — 90 is past the end and does not appear"
    );
    assert_eq!(ticks.last().unwrap().0, 240.0);

    assert_eq!(
        trim::ruler_ticks(0.0, PPS, 30.0).len(),
        0,
        "no recording, no ruler"
    );
    assert_eq!(trim::ruler_ticks(-5.0, PPS, 30.0).len(), 0);
    assert_eq!(
        trim::ruler_ticks(60.0, 0.0, 30.0).len(),
        0,
        "zero zoom would loop forever"
    );
    assert_eq!(
        trim::ruler_ticks(60.0, PPS, 0.0).len(),
        0,
        "zero spacing likewise"
    );
}
