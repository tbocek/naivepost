//! §05 F2.7: ＋ Add's silence snap reads the sound of the recording the band stands over on its row, not the nth
//! footage source. First rewrite: row 0 always read the first source, whatever take the band was on.

use naivepost::cut_wave_edges::lane_for_band;
use naivepost::timeline::Recording;

fn rec(base: &str, start: f64, end: f64) -> Recording {
    Recording {
        base: base.to_string(),
        start,
        end,
    }
}

#[test]
fn f2_7_the_add_snap_reads_the_row_s_recording() {
    // Two takes on camera 0, one after the other, and camera 1 beside the second.
    let recordings = vec![
        rec("take-a", 0.0, 60.0),
        rec("take-b", 60.0, 120.0),
        rec("cam2", 50.0, 120.0),
    ];
    let rows = vec![0, 0, 1];
    assert_eq!(
        lane_for_band(&recordings, &rows, 0, 70.0, 80.0).as_deref(),
        Some("take-b")
    );
    assert_eq!(
        lane_for_band(&recordings, &rows, 0, 10.0, 20.0).as_deref(),
        Some("take-a")
    );
    assert_eq!(
        lane_for_band(&recordings, &rows, 1, 70.0, 80.0).as_deref(),
        Some("cam2")
    );
    // Mostly on take-b: its sound.
    assert_eq!(
        lane_for_band(&recordings, &rows, 0, 58.0, 75.0).as_deref(),
        Some("take-b")
    );
    assert_eq!(
        lane_for_band(&recordings, &rows, 1, 10.0, 20.0),
        None,
        "nothing filmed there"
    );
}
