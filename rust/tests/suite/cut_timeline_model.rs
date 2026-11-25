//! §05-cut#2 — rows, runs, cells, folds, x↔time: inventory/cut.md §B's four rules, held by [`naivepost::timeline`].

use std::collections::BTreeMap;

use naivepost::cut::Cut;
use naivepost::timeline::{self as timeline, Cell, Recording, Span};

fn rec(base: &str, start: f64, end: f64) -> Recording {
    Recording {
        base: base.to_string(),
        start,
        end,
    }
}

#[test]
fn sec_05_cut_2_model_summary_full_schema_in_01_project_and_filesmd_3_s1_rows_are_coloured_greedily_in_start_order(
) {
    let cut = Cut::default();
    let one = |base: &str, start: f64, end: f64| vec![rec(base, start, end)];

    let two_apart = vec![rec("cam1", 0.0, 60.0), rec("mic", 90.0, 120.0)];
    assert_eq!(
        timeline::rows_for(&two_apart, &cut),
        [0, 0],
        "footage that never meets shares a row"
    );

    let three = vec![
        rec("cam1", 0.0, 60.0),
        rec("cam2", 30.0, 90.0),
        rec("mic", 90.0, 120.0),
    ];
    assert_eq!(timeline::rows_for(&three, &cut), [0, 1, 0]);
    assert_eq!(timeline::row_count(&three, &cut), 2);

    // Start order decides the rows, not the order the files were read in.
    let shuffled = vec![
        rec("mic", 90.0, 120.0),
        rec("cam2", 30.0, 90.0),
        rec("cam1", 0.0, 60.0),
    ];
    let rows = timeline::rows_for(&shuffled, &cut);
    assert_eq!(rows[2], 0, "cam1 still row 0");
    assert_eq!(rows[1], 1, "cam2 still row 1");
    assert_eq!(rows[0], 0, "mic still row 0");

    // `nrows` is a floor under the count and moves nobody (§B).
    let floored = Cut {
        nrows: 3,
        ..Default::default()
    };
    assert_eq!(timeline::row_count(&three, &floored), 3);
    assert_eq!(timeline::rows_for(&three, &floored), [0, 1, 0]);

    assert!(timeline::rows_for(&[], &cut).is_empty());
    assert_eq!(
        timeline::row_count(&one("cam1", 0.0, 1.0), &Cut::default()),
        1
    );
}

#[test]
fn sec_05_cut_2_model_summary_full_schema_in_01_project_and_filesmd_3_s2_a_pin_puts_a_recording_on_the_row_the_file_named(
) {
    let cut = Cut {
        rows: BTreeMap::from([("cam2".to_string(), 1)]),
        ..Default::default()
    };
    let recordings = vec![rec("cam1", 0.0, 60.0), rec("cam2", 30.0, 90.0)];
    assert_eq!(
        timeline::rows_for(&recordings, &cut),
        [0, 1],
        "cam2 goes where the file said even though row 0 was free when it was asked"
    );

    // The pin costs one row, not the whole colouring.
    let three = vec![
        rec("cam1", 0.0, 60.0),
        rec("cam2", 30.0, 90.0),
        rec("mic", 70.0, 80.0),
    ];
    assert_eq!(
        timeline::rows_for(&three, &cut),
        [0, 1, 0],
        "row 0 is free again by 70 s: cam1 ends at 60 and the pin costs one row, not the colouring"
    );

    let after = vec![
        rec("cam1", 0.0, 60.0),
        rec("cam2", 30.0, 90.0),
        rec("mic", 95.0, 120.0),
    ];
    assert_eq!(
        timeline::rows_for(&after, &cut),
        [0, 1, 0],
        "row 0 is free again by 95 s"
    );

    // A pin may overlap what already sits on that row: it moves its own recording, not what is there.
    let pinned_over = Cut {
        rows: BTreeMap::from([("cam2".to_string(), 0)]),
        ..Default::default()
    };
    assert_eq!(timeline::rows_for(&recordings, &pinned_over), [1, 0]);
}

#[test]
fn sec_05_cut_2_model_summary_full_schema_in_01_project_and_filesmd_3_s3_filmed_runs_merge_touching_footage(
) {
    let runs = |list: &[(&str, f64, f64)]| {
        timeline::filmed_runs(
            &list
                .iter()
                .map(|(b, s, e)| rec(b, *s, *e))
                .collect::<Vec<_>>(),
        )
    };

    assert_eq!(
        runs(&[("a", 0.0, 10.0), ("b", 10.0, 20.0)]),
        vec![(0.0, 20.0)],
        "touching is one run"
    );
    assert_eq!(
        runs(&[("a", 0.0, 10.0), ("b", 12.0, 20.0)]),
        vec![(0.0, 10.0), (12.0, 20.0)],
        "a gap is a gap"
    );
    assert_eq!(
        runs(&[("a", 0.0, 15.0), ("b", 10.0, 20.0)]),
        vec![(0.0, 20.0)],
        "overlapping merges"
    );

    assert_eq!(
        runs(&[("b", 10.0, 20.0), ("a", 0.0, 30.0)]),
        vec![(0.0, 30.0)]
    );
    assert_eq!(
        runs(&[("c", 40.0, 50.0), ("a", 0.0, 10.0), ("b", 8.0, 12.0)]),
        vec![(0.0, 12.0), (40.0, 50.0)]
    );

    assert_eq!(runs(&[("a", 5.0, 5.0)]), Vec::<(f64, f64)>::new());
    assert_eq!(timeline::filmed_runs(&[]), Vec::<(f64, f64)>::new());
}

#[test]
fn sec_05_cut_2_model_summary_full_schema_in_01_project_and_filesmd_3_s4_a_fold_is_a_cell_of_zero_width(
) {
    // At 2 px/s, [0,60] with [20,30] folded is 40 s + 30 s of footage = 140 px, plus the 30 px gutter.
    let span = Span::new(timeline::cells(&[(0.0, 60.0)], &[[20.0, 30.0]]), 2.0, 30.0);
    assert_eq!(
        span.cells,
        vec![
            Cell {
                start: 0.0,
                end: 20.0,
                folded: false
            },
            Cell {
                start: 20.0,
                end: 30.0,
                folded: true
            },
            Cell {
                start: 30.0,
                end: 60.0,
                folded: false
            },
        ]
    );
    // 30 px of gutter and (20 + 30) s at 2 px/s.
    assert_eq!(
        span.total_px(),
        130.0,
        "the fold costs the band its ten seconds"
    );

    let plain = Span::new(timeline::cells(&[(0.0, 60.0)], &[]), 2.0, 30.0);
    assert_eq!(
        plain.cells,
        vec![Cell {
            start: 0.0,
            end: 60.0,
            folded: false
        }]
    );
    assert_eq!(plain.total_px(), 150.0);

    let whole = Span::new(timeline::cells(&[(0.0, 60.0)], &[[0.0, 60.0]]), 2.0, 30.0);
    assert!(
        whole.cells.iter().all(|cell| cell.folded),
        "the run is out of the way"
    );
    assert_eq!(
        whole.total_px(),
        30.0,
        "only the gutter is left to draw from"
    );

    let two = timeline::cells(&[(0.0, 100.0)], &[[20.0, 30.0], [60.0, 70.0]]);
    assert_eq!(two.iter().filter(|cell| cell.folded).count(), 2);
    assert_eq!(
        two.iter()
            .filter(|cell| !cell.folded)
            .map(|c| c.end - c.start)
            .sum::<f64>(),
        80.0
    );

    let edge = timeline::cells(&[(0.0, 30.0)], &[[20.0, 90.0]]);
    assert_eq!(
        edge.last(),
        Some(&Cell {
            start: 20.0,
            end: 30.0,
            folded: true
        })
    );
    assert_eq!(
        edge.first(),
        Some(&Cell {
            start: 0.0,
            end: 20.0,
            folded: false
        })
    );
}

#[test]
fn sec_05_cut_2_model_summary_full_schema_in_01_project_and_filesmd_3_s5_x_and_time_meet_at_the_seam_from_the_later_take(
) {
    let span = Span::new(
        timeline::cells(&[(0.0, 10.0), (20.0, 40.0)], &[]),
        4.0,
        30.0,
    );

    for t in [0.0, 2.5, 9.75, 20.0, 33.3, 39.99] {
        let back = span.t_at(span.x_of(t));
        assert!(
            (back - t).abs() < 1e-9,
            "{t} went to {} and came back as {back}",
            span.x_of(t)
        );
    }

    // The x of a second is measured from the gutter.
    assert_eq!(span.x_of(0.0), 30.0);
    let seam = span.x_of(10.0);
    assert_eq!(seam, 70.0, "ten seconds at 4 px/s after the gutter");
    // Half-open on the right (§B): a press exactly on a seam lands in the later take.
    assert_eq!(
        span.t_at(70.0),
        20.0,
        "the seam second belongs to the later take"
    );
    assert_eq!(span.t_at(69.0), 9.75, "before it is still the earlier take");
    assert_eq!(
        span.x_of(10.0),
        span.x_of(20.0),
        "one pixel, two takes, and the later one answers"
    );

    // The gap between the runs is not drawn: 10 s + 20 s at 4 px/s after the gutter.
    assert_eq!(span.t_at(0.0), 0.0);
    let end = span.total_px();
    assert_eq!(end, 30.0 + 30.0 * 4.0, "only filmed seconds take width");
    assert_eq!(span.x_of(9999.0), end);

    // A press on a fold's x lands in the footage after the fold.
    let folded = Span::new(timeline::cells(&[(0.0, 60.0)], &[[20.0, 30.0]]), 2.0, 30.0);
    assert_eq!(
        folded.x_of(25.0),
        70.0,
        "every second of the fold shares its seam"
    );
    assert_eq!(folded.x_of(20.0), 70.0);
    assert_eq!(
        folded.t_at(70.0),
        30.0,
        "the fold is passed over, not answered"
    );
    assert_eq!(folded.t_at(69.0), 19.5);

    // 40 s of footage across 800 px is 20 px/s (§2).
    let runs = timeline::filmed_runs(&[rec("a", 0.0, 10.0), rec("b", 20.0, 50.0)]);
    assert_eq!(timeline::floor_pps(&runs, 800.0), 20.0);
}
