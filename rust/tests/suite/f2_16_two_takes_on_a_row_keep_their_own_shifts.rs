//! §05 F2.16 sync check: a camera row holding two takes one after the other gets each take's measure over that
//! take's own seconds. First rewrite: each take's verdict replaced the whole row's shifts, so the last one measured
//! moved the other take's picture too.

use std::path::PathBuf;

use naivepost::cut::{Cut, Seg};
use naivepost::fx_audio_shift::delay_at;
use naivepost::sync_check::{corrected_over, take_span, Camera};

fn take(stem: &str, start: f64) -> Camera {
    Camera {
        stem: stem.into(),
        file: PathBuf::from(format!("{stem}.mkv")),
        start,
        row: 0,
    }
}

#[test]
fn f2_16_two_takes_on_a_row_keep_their_own_shifts() {
    let cameras = vec![take("a", 0.0), take("b", 100.0)];
    assert_eq!(take_span(&cameras, &cameras[0]), (0.0, 100.0));
    assert_eq!(take_span(&cameras, &cameras[1]), (100.0, f64::INFINITY));
    let cut = Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 100.0,
                ..Default::default()
            },
            Seg {
                s: 100.0,
                e: 200.0,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let after_a = corrected_over(&cut, 0, 1.2, 0.0, 100.0);
    let after_b = corrected_over(&after_a, 0, -0.5, 100.0, f64::INFINITY);
    let at = |t: f64| delay_at(&after_b.segs, &after_b.fx, 0, t);
    assert!(
        (at(50.0) - 1.2).abs() < 1e-9,
        "take a keeps its +1.2 s: {}",
        at(50.0)
    );
    assert!(
        (at(150.0) + 0.5).abs() < 1e-9,
        "take b has its own -0.5 s: {}",
        at(150.0)
    );
    // And b measured first, a after: a's answer does not reach into b's seconds.
    let b_first = corrected_over(&cut, 0, -0.5, 100.0, f64::INFINITY);
    let then_a = corrected_over(&b_first, 0, 1.2, 0.0, 100.0);
    let at = |t: f64| delay_at(&then_a.segs, &then_a.fx, 0, t);
    assert!(
        (at(50.0) - 1.2).abs() < 1e-9 && (at(150.0) + 0.5).abs() < 1e-9,
        "{:?}",
        then_a.fx
    );
}
