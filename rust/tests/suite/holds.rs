//! 04 F1.6 S7: visible stutter, the freezes a viewer sees: the picture stands still while something moves, then
//! jumps. Found from each frame's time and its largest change against the frame before.

use naivepost::holds::{self, Hold};

const FPS: f64 = 60.0;

/// Frames at 60 a second with these largest changes (of 255).
fn frames(changes: &[f64]) -> Vec<(f64, f64)> {
    changes
        .iter()
        .enumerate()
        .map(|(i, change)| (i as f64 / FPS, *change))
        .collect()
}

/// A moving picture: live frames that change by about 8, a camera's noise and motion.
fn moving(n: usize) -> Vec<f64> {
    (0..n).map(|i| 6.0 + (i % 5) as f64).collect()
}

#[test]
fn f1_6_s7_repeated_frames_then_a_jump_is_a_visible_freeze() {
    // Moving, the same picture for 12 frames (200 ms, compressed again: changes of 1 or 2), then a jump.
    let mut changes = moving(30);
    changes.extend([2.0, 1.0, 2.0, 1.0, 1.0, 2.0, 1.0, 1.0, 2.0, 1.0, 1.0, 2.0]);
    changes.extend([60.0, 9.0, 8.0]);
    changes.extend(moving(30));
    let found = holds::holds(&frames(&changes));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        (found[0].at - 29.0 / FPS).abs() < 1e-9,
        "starts at the last new frame: {found:?}"
    );
    assert!((found[0].seconds - 13.0 / FPS).abs() < 1e-9, "{found:?}");
    assert!(!found[0].late, "frames repeat inside it");
}

#[test]
fn f1_6_s7_the_encoder_spreading_the_first_new_frame_still_counts_as_a_jump() {
    let mut changes = moving(30);
    changes.extend([1.0; 10]);
    changes.extend([13.0, 169.0, 29.0]);
    changes.extend(moving(20));
    assert_eq!(holds::holds(&frames(&changes)).len(), 1);
}

#[test]
fn f1_6_s7_a_late_frame_is_a_freeze_of_its_own_kind() {
    // A variable frame rate: frames every 33 ms, then one 450 ms late that lands with a jump.
    let mut list: Vec<(f64, f64)> = (0..30).map(|i| (i as f64 / 30.0, 8.0)).collect();
    let last = list.last().unwrap().0;
    list.push((last + 0.45, 90.0));
    list.extend((1..20).map(|i| (last + 0.45 + i as f64 / 30.0, 8.0)));
    let found = holds::holds(&list);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].late && (found[0].seconds - 0.45).abs() < 1e-9,
        "{found:?}"
    );
}

#[test]
fn f1_6_s7_what_a_viewer_does_not_see_is_not_counted() {
    // Two or three repeated frames.
    let mut short = moving(30);
    short.extend([1.0, 2.0, 1.0]);
    short.extend(moving(30));
    assert!(
        holds::holds(&frames(&short)).is_empty(),
        "50 ms is not seen"
    );

    // A slide that stands for two seconds.
    let mut slide = moving(30);
    slide.extend([1.0; 120]);
    slide.extend(moving(10));
    assert!(
        holds::holds(&frames(&slide)).is_empty(),
        "a still picture, not a stutter"
    );

    // The picture stands still and resumes without a jump: nothing was moving.
    let mut quiet = moving(30);
    quiet.extend([1.0; 12]);
    quiet.extend(moving(30));
    assert!(
        holds::holds(&frames(&quiet)).is_empty(),
        "no jump, nothing seen"
    );

    // A live picture whose largest change never falls to nothing: a moving face on a still slide.
    let face: Vec<f64> = (0..600).map(|i| 4.0 + (i % 3) as f64).collect();
    assert!(holds::holds(&frames(&face)).is_empty());
}

#[test]
fn f1_6_s7_a_recording_stutters_from_three_visible_freezes_a_minute() {
    let freeze = |at: f64, late: bool| Hold {
        at,
        seconds: 0.2,
        late,
    };
    let three: Vec<Hold> = (0..3).map(|i| freeze(f64::from(i) * 10.0, false)).collect();
    assert!(holds::stutters(&three, 60.0));
    assert!(!holds::stutters(&three, 61.0));
    assert!(
        holds::worth_smoothing(&three, 60.0),
        "short repeats are filled in"
    );

    // Late frames, or freezes longer than 250 ms, are named but not sent to the service.
    let late: Vec<Hold> = (0..6).map(|i| freeze(f64::from(i), true)).collect();
    assert!(holds::stutters(&late, 60.0) && !holds::worth_smoothing(&late, 60.0));
    let long: Vec<Hold> = (0..6)
        .map(|i| Hold {
            at: f64::from(i),
            seconds: 0.4,
            late: false,
        })
        .collect();
    assert!(!holds::worth_smoothing(&long, 60.0));

    assert_eq!(
        holds::stutter_log("cam1", &late, 60.0),
        "!!! [cam1] stutters: 6 visible freeze(s), 6 a minute, up to 200 ms (the longest at 00:00) -- the frames come \
         late or stand too long to be filled in: record at a steady frame rate"
    );
    assert_eq!(
        holds::stutter_log("13-57-03", &three, 60.0),
        "!!! [13-57-03] stutters: 3 visible freeze(s), 3 a minute, up to 200 ms (the longest at 00:00)"
    );
}

#[test]
fn f1_6_s7_the_scan_and_the_file() {
    let out = "frame:0    pts:0       pts_time:0\nlavfi.signalstats.YMAX=12\nframe:1    pts:16      pts_time:0.016667\nlavfi.signalstats.YMAX=1\n";
    assert_eq!(holds::parse_scan(out), vec![(0.0, 12.0), (0.016667, 1.0)]);
    let plan = holds::scan_plan().join(" ");
    assert!(
        plan.contains("format=gray,tblend=all_mode=difference") && plan.contains("YMAX"),
        "{plan}"
    );

    let found = vec![
        Hold {
            at: 10.0,
            seconds: 0.567,
            late: true,
        },
        Hold {
            at: 18.0,
            seconds: 0.3,
            late: false,
        },
    ];
    let text = holds::tsv(&found);
    assert!(text.starts_with("# freezes 2\n"), "{text}");
    assert!(holds::tsv_is_current(&text));
    assert_eq!(holds::parse_tsv(&text), found);
    // A file from the earlier measure (mean change, no first line) is made again.
    assert!(!holds::tsv_is_current("10.000\t0.567\n"));
}
