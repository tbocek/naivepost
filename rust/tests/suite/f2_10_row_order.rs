//! F2.10 (spec/05-cut.md) — "a recording goes on the lowest-numbered row free for its whole span (row 1 at the top)":
//! `timeline::rows_for` and `cut_cam::row_name`.

use naivepost::cut::Cut;
use naivepost::cut_cam::row_name;
use naivepost::timeline::{row_count, rows_for, Recording};

fn tape(base: &str, start: f64, end: f64) -> Recording {
    Recording {
        base: base.to_string(),
        start,
        end,
    }
}

/// C overlaps B but not A, so it reuses A's row rather than stacking downwards.
#[test]
fn f2_10_s1_a_row_is_only_free_for_its_whole_span() {
    let cut = Cut::default();
    let recordings = vec![
        tape("cam-a", 0.0, 10.0),
        tape("cam-b", 5.0, 15.0),
        tape("cam-c", 12.0, 30.0),
    ];
    let rows = rows_for(&recordings, &cut);
    println!("SPAN a[0,10) b[5,15) c[12,30) -> rows {rows:?}");
    assert_eq!(
        rows,
        vec![0, 1, 0],
        "c overlaps b but not a, so the lowest row free for ALL of 12-30 is a's row 0"
    );
    assert_eq!(
        row_count(&recordings, &cut),
        2,
        "two rows were needed, and the page draws exactly those two"
    );
}

/// Spans are half-open, so a take ending at 10 and one starting at 10 share a row (keeps a camera on one row, §B).
#[test]
fn f2_10_s1_touching_spans_share_a_row() {
    let cut = Cut::default();
    let touching = vec![tape("cam-a", 0.0, 10.0), tape("cam-b", 10.0, 20.0)];
    let rows = rows_for(&touching, &cut);
    println!("TOUCH a[0,10) b[10,20) -> rows {rows:?}");
    assert_eq!(
        rows,
        vec![0, 0],
        "they touch at 10 and do not overlap: one camera's files share a row"
    );

    let overlapping = vec![tape("cam-a", 0.0, 10.0001), tape("cam-b", 10.0, 20.0)];
    let shifted = rows_for(&overlapping, &cut);
    println!("OVERLAP a[0,10.0001) b[10,20) -> rows {shifted:?}");
    assert_eq!(
        shifted,
        vec![0, 1],
        "one tenth of a millisecond of overlap is still both cameras filming at once"
    );
}

/// A fourth recording overlapping none drops back to the lowest free row instead of widening the band.
#[test]
fn f2_10_s1_the_third_overlap_costs_one_more_row() {
    let cut = Cut::default();
    let three = vec![
        tape("cam-a", 0.0, 30.0),
        tape("cam-b", 5.0, 25.0),
        tape("cam-c", 10.0, 20.0),
    ];
    let rows = rows_for(&three, &cut);
    println!("THREE-WAY -> rows {rows:?}");
    assert_eq!(
        rows,
        vec![0, 1, 2],
        "each of the three overlaps both others, so each needs its own row"
    );
    assert_eq!(row_count(&three, &cut), 3, "the band is three rows deep");

    let mut four = three.clone();
    four.push(tape("cam-d", 40.0, 50.0));
    let after = rows_for(&four, &cut);
    println!("FOURTH (40-50, overlaps nothing) -> rows {after:?}");
    assert_eq!(
        after,
        vec![0, 1, 2, 0],
        "the fourth goes back to the LOWEST-numbered free row, not below the deepest one"
    );
    assert_eq!(
        row_count(&four, &cut),
        3,
        "and the band stays three rows deep"
    );
}

#[test]
fn f2_10_s1_row_one_is_the_top_row() {
    let cut = Cut::default();
    let recordings = vec![
        tape("cam-a", 0.0, 30.0),
        tape("cam-b", 5.0, 25.0),
        tape("cam-c", 10.0, 20.0),
    ];
    let rows = rows_for(&recordings, &cut);
    let named: Vec<String> = (0..row_count(&recordings, &cut))
        .map(|index| format!("{index}:{}", row_name(index as i32, &recordings, &rows)))
        .collect();
    println!("NAMES top-down -> {}", named.join(" | "));
    // The earliest start wins the top row.
    assert_eq!(
        rows[0], 0,
        "the earliest recording sits on index 0, the top row"
    );
    assert_eq!(
        named,
        vec!["0:cam-a", "1:cam-b", "2:cam-c"],
        "the numbering runs 1..=n top-down and names each row by the recording lying on it"
    );
    assert_eq!(row_name(0, &[], &[]), "row 1");
    assert_eq!(row_name(2, &[], &[]), "row 3");
}
