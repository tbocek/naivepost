//! §07 F4.3 / §1 fit warning: a clip's lines are fitted into its seconds ON SCREEN, the clip split where its speed
//! effects change the rate, as the render fits them. First rewrite: the footage length at 1×, so a sped-up clip said
//! a line fitted that the render then had to squeeze.

use naivepost::cut::{Fx, Seg};
use naivepost::narrate_screen::{fit_through_speeds, Fit};

#[test]
fn f4_3_a_sped_clip_s_lines_fit_its_seconds_on_screen() {
    let seg = Seg {
        s: 0.0,
        e: 20.0,
        ..Default::default()
    };
    // Twelve seconds of speech from 2 s in: room at 1×, none at ×2 (ten seconds on screen).
    let lines = vec![(0usize, 2.0, 12.0)];
    assert_eq!(
        fit_through_speeds(&seg, &[], &lines),
        Fit::Fits,
        "at 1× it fits"
    );
    let fast = Fx {
        kind: "speed".into(),
        t: 0.0,
        dur: 20.0,
        rate: 2.0,
        ..Default::default()
    };
    assert!(
        matches!(
            fit_through_speeds(&seg, &[fast], &lines),
            Fit::Overruns { .. } | Fit::Tight { .. }
        ),
        "at ×2 the same line no longer fits its seconds on screen"
    );
}
