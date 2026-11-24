//! F2.2 S5 — the leg's spare arithmetic and the three "while playing" answers, against a page without a window.
//!
//! The spec's S5 says "next jump preloaded three seconds ahead in a spare pipeline so the join does not
//! freeze", and `spec/inventory/cut.md` §D spells out what that means mechanically: a pipeline taken to
//! PAUSED at exactly the next second, and `PlaySegment` SWAPPING it in when the head matches within 0.01 s.
//! The pipelines themselves are the built-in player's (`tests/suite/f2_2_built_in_spare.rs` swaps real ones);
//! this file pins what the leg asks of a page: one preroll per join, one swap at the jump, and the gain
//! and rate it routes. (Removed 2026-11-19: the same claims on a named player program's processes.)
//!
//! Everything runs in ONE `#[test]` in this binary: the leg's arm record is process-wide.

use std::cell::Cell;

use naivepost::{cut, cut_play_leg, cut_screen, preview};

/// A cut with one removed stretch: kept 0..10 and 20..30, so the jump to 20 is the join to preroll for and
/// `P.eng.preloadLeadSeconds` (3 s) says the spare should be waiting by second 7.
fn cut_with_one_hole() -> cut::Cut {
    cut::Cut {
        segs: vec![
            cut::Seg {
                s: 0.0,
                e: 10.0,
                ..Default::default()
            },
            cut::Seg {
                s: 20.0,
                e: 30.0,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// The real tick step prerolls the join once, before the head gets there, and swaps onto it once at the jump.
fn s5_the_tick_arms_once_per_join_and_records_it() {
    let cut_ = cut_with_one_hole();
    let page = WatchPage::new(cut_.clone());
    // Forget what a previous case armed, so the leg's "only arm a NEW second" rule measures only this case.
    cut_play_leg::clear_spare(&page);
    // The kept clip ends at 10 s and the cut jumps to 20 s; the line starts `P.eng.preloadLeadSeconds` (3 s) before.
    let mut head = 7.0;
    for _ in 0..40 {
        let step = cut_play_leg::tick(&cut_, head, preview::TICK_MS);
        cut_play_leg::run_step(&page, &cut_, step);
        head = step.head;
        // A clip ending inside this tick is crossed at its moment, as the loop's timer does.
        if let Some(left) = step.seam_in {
            let crossing = cut_play_leg::tick(&cut_, head + left, 0);
            cut_play_leg::run_step(&page, &cut_, crossing);
            head = crossing.head;
        }
        if head >= 20.0 {
            break;
        }
    }
    assert_eq!(
        page.prerolls.borrow().as_slice(),
        [20.0],
        "one preroll, at the jump's second, armed before the line arrived — not one per tick"
    );
    assert_eq!(
        page.swaps.get(),
        1,
        "the join that landed on the spare swaps exactly once"
    );
}

/// S5 "volume effects apply": the gain the tick routes is the slider's own number untouched over a plain
/// stretch, and the cut's own over an effect — one multiplication rule, `cut_hear::mix_gain`.
fn s5_the_routed_gain_follows_the_volume_effects() {
    let plain = cut_with_one_hole();
    // No slider touched: the preview's one volume is full, so these seconds' gain is the cut's own = 1.
    let routed = cut_play_leg::route(&plain, 5.0, naivepost::cut_hear::VOLUME_DEFAULT);
    assert!(!routed.still, "no stop here, so no still asked for");
    assert_eq!(
        routed.rate,
        naivepost::cut_play::FLAT_RATE,
        "a plain clip plays at the flat rate"
    );
    assert!(
        (routed.gain - 1.0).abs() < 1e-9,
        "over footage with no volume effect the gain is exactly the slider's, and the slider is full"
    );

    // A volume effect at half the slider's number: the routed gain is the product, the same rule F2.5's
    // page asks. (The slider is NOT moved by this: a gain goes to the player, never back into the slider.)
    let ducked = cut::Cut {
        segs: plain.segs.clone(),
        fx: vec![cut::Fx {
            kind: "volume".to_string(),
            t: 0.0,
            dur: 8.0,
            gain: 0.5,
            ..Default::default()
        }],
        ..Default::default()
    };
    let ducked_gain = cut_play_leg::route(&ducked, 5.0, 1.0).gain;
    assert!(
        (ducked_gain - 0.5).abs() < 1e-9,
        "a volume effect at 0.5 over full slider routes 0.5, not 1.0: {ducked_gain}"
    );

    // A rate written on the seg the line is on is the rate handed to the player.
    let sped = cut::Cut {
        segs: vec![cut::Seg {
            s: 0.0,
            e: 10.0,
            rate: 2.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(cut_play_leg::route(&sped, 5.0, 1.0).rate, 2.0);
    // The line in a REMOVED stretch has no clip of its own: flat rate, no still, so no re-cue is owed there.
    assert_eq!(
        cut_play_leg::route(&plain, 15.0, 1.0).rate,
        naivepost::cut_play::FLAT_RATE
    );
    assert!(!cut_play_leg::route(&plain, 15.0, 1.0).still);
}

/// A page that answers what a window does, without a window: a spare is a second it remembers, armed and taken
/// as the window's page arms and swaps the built-in player's.
struct WatchPage {
    cut_: cut::Cut,
    head: Cell<f64>,
    spare: Cell<Option<f64>>,
    prerolls: std::cell::RefCell<Vec<f64>>,
    swaps: Cell<usize>,
}

impl WatchPage {
    fn new(cut_: cut::Cut) -> Self {
        WatchPage {
            cut_,
            head: Cell::new(0.0),
            spare: Cell::new(None),
            prerolls: std::cell::RefCell::new(Vec::new()),
            swaps: Cell::new(0),
        }
    }
}

impl cut_play_leg::CutPreviewPage for WatchPage {
    fn cut_only(&self) -> bool {
        true
    }
    fn playhead(&self) -> Option<f64> {
        Some(self.head.get())
    }
    fn set_playhead(&self, at: f64) {
        self.head.set(at);
    }
    fn cut(&self) -> cut::Cut {
        self.cut_.clone()
    }
    fn say_clock(&self, _clock: f64, _ended: bool) {}
    fn volume(&self) -> f64 {
        naivepost::cut_hear::VOLUME_DEFAULT
    }
    // `cut_screen::can_play_cut` is the S1 gate a page checks before it starts anything.
    fn arm_spare_at(&self, at: f64) -> bool {
        if !cut_screen::can_play_cut(&self.cut_) {
            return false;
        }
        self.spare.set(Some(at));
        self.prerolls.borrow_mut().push(at);
        true
    }
    fn cross_into_spare(&self) -> bool {
        let found = self.spare.take().is_some();
        if found {
            self.swaps.set(self.swaps.get() + 1);
        }
        found
    }
    fn drop_spare(&self) {
        self.spare.set(None);
    }
    fn hold_still(&self, _hold: bool) -> bool {
        false
    }
    fn play_rate(&self, _rate: f64, _at: f64) -> bool {
        false
    }
    fn apply_gain(&self, _gain: f64, _at_secs: f64) {}
}

/// One binary, one test: the leg's arm record is process-wide.
#[test]
fn f2_2_s5_the_leg_arms_the_spare_once_per_join_and_routes_the_gain() {
    s5_the_tick_arms_once_per_join_and_records_it();
    s5_the_routed_gain_follows_the_volume_effects();
}
