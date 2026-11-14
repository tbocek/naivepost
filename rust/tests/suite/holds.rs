//! 04 F1.6 S7 (new): held pictures, the stretches in which a recording shows the frame before again.

use naivepost::holds::{self, Hold};

/// Frames at 60 a second with these changes.
fn frames(changes: &[f64]) -> Vec<(f64, f64)> {
    changes.iter().enumerate().map(|(i, change)| (i as f64 / 60.0, *change)).collect()
}

#[test]
fn f1_6_s7_a_run_of_repeated_frames_is_a_hold() {
    // Moving, then the same picture for 6 frames (100 ms), then moving again.
    let mut changes = vec![0.4; 10];
    changes.extend([0.0; 6]);
    changes.extend([0.9, 0.4, 0.4]);
    let found = holds::holds(&frames(&changes));
    assert_eq!(found.len(), 1);
    assert!((found[0].at - 10.0 / 60.0).abs() < 1e-9 && (found[0].seconds - 0.1).abs() < 1e-9, "{found:?}");

    // One repeated frame is a 30 fps camera in a 60 fps file, not a stutter.
    let mut camera = Vec::new();
    for _ in 0..30 { camera.extend([0.4, 0.0]); }
    assert!(holds::holds(&frames(&camera)).is_empty());

    // A picture that stands for two seconds is a slide, not a stutter.
    let mut slide = vec![0.4; 5];
    slide.extend([0.0; 120]);
    slide.push(0.4);
    assert!(holds::holds(&frames(&slide)).is_empty());
}

#[test]
fn f1_6_s7_the_scan_is_read_and_a_choppy_recording_is_said() {
    let out = "frame:0    pts:0       pts_time:0\nlavfi.signalstats.YAVG=0.5\nframe:1    pts:16      pts_time:0.016667\nlavfi.signalstats.YAVG=0.000000\n";
    assert_eq!(holds::parse_scan(out), vec![(0.0, 0.5), (0.016667, 0.0)]);

    let found = vec![Hold { at: 10.0, seconds: 0.567 }, Hold { at: 18.0, seconds: 0.3 }];
    // 0.867 s held of 22 s is 3.9%: over the 3% line. Of 60 s it is 1.4%: an ordinary recording.
    assert!(holds::is_choppy(&found, 22.0));
    assert!(!holds::is_choppy(&found, 60.0));
    assert_eq!(
        holds::choppy_log("13-57-03", &found, 22.0),
        "!!! [13-57-03] choppy: the picture stands still 2 time(s), 4% of the recording, for up to 567 ms (the longest at 00:10)"
    );
    assert_eq!(holds::parse_tsv(&holds::tsv(&found)), found);
    assert!(holds::scan_plan().iter().any(|arg| arg.contains("tblend=all_mode=difference")));
}
