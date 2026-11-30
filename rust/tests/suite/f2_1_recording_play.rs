//! F2.1 S3/S4: the recording preview's tick, driven as data: a table page stands in for the window, so
//! `cut_record_tick::step` is checked without GTK.

use std::cell::RefCell;

use naivepost::cut::{Cut, Seg};
use naivepost::preview;
use naivepost::ui::cut_record_tick::{self, RecordingPreviewPage};

/// One tick at §D's rate: 100 ms.
const TICK: f64 = preview::TICK_MS as f64 / 1000.0;

fn tape() -> Vec<(f64, f64)> {
    vec![(0.0, 120.0)]
}

/// `folds` is written back as folds open.
#[derive(Debug, Default)]
pub struct TablePage {
    pub playing: bool,
    pub head: RefCell<Option<f64>>,
    pub cut: RefCell<Cut>,
    pub said: RefCell<Vec<String>>,
}

impl RecordingPreviewPage for TablePage {
    fn is_recording_playing(&self) -> bool {
        self.playing
    }
    fn playhead(&self) -> Option<f64> {
        *self.head.borrow()
    }
    fn set_playhead(&self, at: f64) {
        *self.head.borrow_mut() = Some(at);
    }
    fn cut(&self) -> Cut {
        self.cut.borrow().clone()
    }
    fn unfold_at(&self, at: f64) -> Option<String> {
        let index = self
            .cut
            .borrow()
            .folds
            .iter()
            .position(|[start, end]| at >= *start && at < *end)?;
        self.cut.borrow_mut().folds.remove(index);
        Some(naivepost::preview::unfolded_status(at))
    }
    fn say(&self, line: &str) {
        self.said.borrow_mut().push(line.to_string());
    }
}

#[test]
fn f2_1_s3_the_line_walks_straight_through_a_stretch_the_cut_removed() {
    // The cut drops 30..60; under ▶ that stretch still plays, so the line crosses it without a jump.
    let page = TablePage {
        playing: true,
        head: RefCell::new(Some(29.95)),
        cut: RefCell::new(Cut {
            segs: vec![
                Seg {
                    s: 0.0,
                    e: 30.0,
                    ..Default::default()
                },
                Seg {
                    s: 60.0,
                    e: 90.0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        said: RefCell::new(Vec::new()),
    };
    cut_record_tick::step(&page, &tape(), TICK);
    assert_eq!(
        page.playhead(),
        Some(30.05),
        "the line crossed the removed stretch's start and kept walking"
    );
    for _ in 0..300 {
        cut_record_tick::step(&page, &tape(), TICK);
    }
    let head = page.playhead().expect("a line after 30 s of ticks");
    assert!(
        head > 60.0,
        "and walked out the far side of the hole: {head}"
    );
    assert!(
        head < 61.0,
        "one tick at a time, never skipping ahead: {head}"
    );
}

#[test]
fn f2_1_s3_at_a_recordings_end_the_line_walks_on_to_the_next_one() {
    // Two takes with a gap between: at the first one's end the line goes to the next one's start.
    let runs = vec![(0.0, 10.0), (20.0, 30.0)];
    let page = TablePage {
        playing: true,
        head: RefCell::new(Some(9.95)),
        cut: RefCell::new(Cut::default()),
        said: RefCell::new(Vec::new()),
    };
    cut_record_tick::step(&page, &runs, TICK);
    assert_eq!(
        page.playhead(),
        Some(20.0),
        "walked on to the next recording's start"
    );

    // A camera still rolling at that second keeps the line where it is — nothing to walk on to.
    let overlapping = vec![(0.0, 10.0), (5.0, 30.0)];
    let rolling = TablePage {
        playing: true,
        head: RefCell::new(Some(9.95)),
        cut: RefCell::new(Cut::default()),
        said: RefCell::new(Vec::new()),
    };
    cut_record_tick::step(&rolling, &overlapping, TICK);
    assert!(
        page_at(&rolling) < 10.1,
        "the other camera covers this second, so the line keeps walking inside the footage instead of \
         jumping to a start: {:?}",
        rolling.playhead()
    );
}

fn page_at(page: &TablePage) -> f64 {
    page.playhead().expect("a line after one tick")
}

#[test]
fn f2_1_s3_a_fold_the_line_reaches_opens_and_says_unfolded() {
    let page = TablePage {
        playing: true,
        head: RefCell::new(Some(39.95)),
        cut: RefCell::new(Cut {
            folds: vec![[40.0, 50.0]],
            ..Default::default()
        }),
        said: RefCell::new(Vec::new()),
    };
    let said =
        cut_record_tick::step(&page, &tape(), TICK).expect("the fold the line ran into answers");
    assert_eq!(
        said,
        preview::unfolded_status(40.0),
        "§B's sentence, verbatim"
    );
    assert!(
        !page.cut().folds.iter().any(|fold| fold[0] == 40.0),
        "the seam is open now: {:?}",
        page.cut().folds
    );
}

/// F2.1 S3: the file can run out after the tick read its second and before it asked whether it had ended (11-cloud,
/// 18-00-09 into 18-01-44: ▶ stopped at the take's end). ▶ goes on to the next recording, and stops past the last.
#[test]
fn f2_1_s3_a_file_that_runs_out_between_reads_walks_on_and_stops_only_past_the_last() {
    let runs = vec![(0.0, 10.0), (20.0, 30.0)];
    let page = TablePage {
        playing: true,
        head: RefCell::new(Some(9.97)),
        cut: RefCell::new(Cut::default()),
        said: RefCell::new(Vec::new()),
    };
    // The step read 9.97, still inside the take, so it did not walk on.
    cut_record_tick::step(&page, &runs, 0.0);
    assert_eq!(page.playhead(), Some(9.97));
    assert!(
        cut_record_tick::walk_past_end(&page, &runs, 10.0),
        "a recording follows, so ▶ goes on"
    );
    assert_eq!(page.playhead(), Some(20.0), "at the next recording's start");
    assert!(
        !cut_record_tick::walk_past_end(&page, &runs, 30.0),
        "past the last recording ▶ stops"
    );
    assert_eq!(page.playhead(), Some(20.0), "and the line stays");
}
