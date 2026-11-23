//! 05 F2.6 S2 (2026-11-23): a selection's end snaps within 8 px to where a recording starts or ends, as it does to a
//! clip border, an effect's end and the red line. Until then only a cut lane's ends were among the marks, so with the
//! lanes gone no recording's end was. An effect's or an insert's end keeps its own marks (06 F3.8 S2), which hold no
//! recording ends.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;

use crate::common;
use common::{cut_window_with_footage as cut_window, settle};
use naivepost::cut::{Cut, Seg};
use naivepost::cut_select::{self, Part, Surface};
use naivepost::timeline::Recording;
use naivepost::ui;

static RAN: AtomicBool = AtomicBool::new(false);

/// Two takes on the session clock: one from 0:00 to 0:50, the next from 1:00 to 2:00.
fn recordings() -> Vec<Recording> {
    vec![
        Recording {
            base: "take-a".into(),
            start: 0.0,
            end: 50.0,
        },
        Recording {
            base: "take-b".into(),
            start: 60.0,
            end: 120.0,
        },
    ]
}

fn one_scene() -> Cut {
    Cut {
        segs: vec![Seg {
            s: 10.0,
            e: 30.0,
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn f2_6_s2_the_selection_s_marks_hold_every_recording_s_start_and_end() {
    let marks = cut_select::selection_snap_marks(&one_scene(), &recordings(), 33.0);
    for wanted in [0.0, 50.0, 60.0, 120.0, 10.0, 30.0, 33.0] {
        assert!(marks.contains(&wanted), "{wanted} is a mark: {marks:?}");
    }
    let mut sorted = marks.clone();
    sorted.sort_by(f64::total_cmp);
    sorted.dedup();
    assert_eq!(marks, sorted, "in order, once each");
    assert!(
        !cut_select::snap_marks(&one_scene(), 33.0).contains(&50.0),
        "an effect's own marks hold no recording end (06 F3.8 S2)"
    );
}

/// The page's own door: a selection end dragged a hair short of a take's end, or past the next take's start, lands
/// on it.
fn check_an_end_lands_on_a_recording_end(app: &adw::Application) {
    let window = cut_window(app);
    ui::set_session_recordings(&recordings());
    ui::seed_review_cut(&one_scene());
    settle();
    ui::draw_selection(&window, Surface::Ruler, None, 15.0, 25.0).expect("a band on the ruler");
    // 40 px a second: the 8 px reach is 0.2 s.
    let pps = 40.0;
    ui::nudge_selection(&window, Part::End, 49.9, pps);
    let band = ui::selection().expect("the band is still up");
    assert_eq!(band.end, 50.0, "the end lands on take-a's end: {band:?}");
    ui::nudge_selection(&window, Part::End, 60.15, pps);
    let band = ui::selection().expect("the band is still up");
    assert_eq!(band.end, 60.0, "and on take-b's start: {band:?}");
    ui::nudge_selection(&window, Part::End, 59.6, pps);
    let band = ui::selection().expect("the band is still up");
    assert_eq!(
        band.end, 59.6,
        "out of reach the hand keeps its second: {band:?}"
    );
    RAN.store(true, Ordering::SeqCst);
    window.close();
}

#[test]
fn f2_6_s2_a_selection_end_snaps_to_a_recording_end() {
    common::pin_private_cwd();
    common::one_app_round(check_an_end_lands_on_a_recording_end);
    assert!(RAN.load(Ordering::SeqCst), "the snap check never ran");
}
