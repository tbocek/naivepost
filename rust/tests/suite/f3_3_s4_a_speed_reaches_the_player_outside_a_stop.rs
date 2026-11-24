// §05 F2.2 S5 / §06 F3.3 S4: ▶✂ hands a speed effect's rate to the player, and holds a stop's frame while the clock
// runs. 11-news (2026-11-21): the page resumed the player on every tick outside a stop and answered "released" each
// time, the tick skipped the rate on a released tick, so every sped-up clip played at 1×.

use naivepost::cut_play_leg::{still_step, StillStep};

#[test]
fn f3_3_s4_only_the_tick_a_stop_ends_is_a_release() {
    assert_eq!(
        still_step(false, false),
        (StillStep::Nothing, false),
        "playing, no stop: the rate goes through"
    );
    assert_eq!(
        still_step(false, true),
        (StillStep::Hold, false),
        "a stop begins: hold the frame"
    );
    assert_eq!(
        still_step(true, true),
        (StillStep::Nothing, false),
        "still under it: nothing changes"
    );
    assert_eq!(
        still_step(true, false),
        (StillStep::Release, true),
        "the stop ends: play on, rate next tick"
    );
}

#[test]
fn f3_3_s4_a_long_stretch_without_a_stop_never_releases() {
    let mut held = false;
    for _ in 0..50 {
        let (step, released) = still_step(held, false);
        assert!(
            !released && step == StillStep::Nothing,
            "every tick outside a stop hands the rate"
        );
        held = false;
    }
}
