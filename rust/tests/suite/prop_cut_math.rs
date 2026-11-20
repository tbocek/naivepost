//! Property tests for the cut's time math: the three clocks (session, ruler, cut), the kept runs, the line's
//! advance over removed stretches, border clamping, the splice of cards into footage, and the hold file.
//!
//! Every input is generated: a cut is a sorted list of non-overlapping footage clips built from gap and length
//! draws, so no case depends on a hand-picked number.

use naivepost::cut::{self, Seg};
use naivepost::cut_play::{self, At};
use naivepost::cut_select::MIN_SCENE_SECONDS;
use naivepost::cut_trim::{self, Border};
use naivepost::holds::{self, Hold};
use naivepost::timeline;
use naivepost::tools::short_seconds;
use proptest::prelude::*;

const EPS: f64 = 1e-6;

/// Clips laid end to end: each draw is (gap before, length), in tenths of a second so sums stay exact enough.
fn clips() -> impl Strategy<Value = Vec<Seg>> {
    prop::collection::vec((0u32..50, 1u32..300), 0..12).prop_map(|draws| {
        let mut at = 0.0;
        draws
            .into_iter()
            .map(|(gap, len)| {
                let s = at + f64::from(gap) / 10.0;
                let e = s + f64::from(len) / 10.0;
                at = e;
                Seg {
                    s,
                    e,
                    dur: e - s,
                    ..Default::default()
                }
            })
            .collect()
    })
}

/// Filmed runs on the session clock: sorted, disjoint, each at least a tenth long.
fn runs() -> impl Strategy<Value = Vec<(f64, f64)>> {
    clips().prop_map(|segs| segs.iter().map(|seg| (seg.s, seg.e)).collect())
}

fn kept_length(segs: &[Seg]) -> f64 {
    segs.iter().map(|seg| seg.e - seg.s).sum()
}

proptest! {
    /// The ruler counts filmed seconds only; `clock_at` takes a ruler reading back to the session clock.
    #[test]
    fn ruler_and_session_clock_round_trip(runs in runs(), pick in 0.0f64..1.0) {
        let total: f64 = runs.iter().map(|(s, e)| e - s).sum();
        prop_assume!(total > 0.0);
        let filmed = pick * total;
        let clock = timeline::clock_at(&runs, filmed);
        prop_assert!((timeline::filmed_seconds(&runs, clock) - filmed).abs() < EPS);
        // A reading always lands inside a filmed run, never in the night between two.
        prop_assert!(runs.iter().any(|(s, e)| clock >= s - EPS && clock <= e + EPS));
    }

    /// Later on the session clock is never earlier on the ruler.
    #[test]
    fn the_ruler_never_runs_backwards(runs in runs(), a in 0.0f64..400.0, b in 0.0f64..400.0) {
        let (early, late) = if a <= b { (a, b) } else { (b, a) };
        prop_assert!(timeline::filmed_seconds(&runs, early) <= timeline::filmed_seconds(&runs, late) + EPS);
    }

    /// Kept runs are sorted, apart from one another, and cover exactly the kept clips.
    #[test]
    fn kept_runs_cover_the_clips_once(segs in clips()) {
        let runs = cut_play::kept_runs(&segs);
        for pair in runs.windows(2) {
            prop_assert!(pair[0].1 < pair[1].0, "runs touch or overlap: {:?}", pair);
        }
        let covered: f64 = runs.iter().map(|(s, e)| e - s).sum();
        prop_assert!((covered - kept_length(&segs)).abs() < EPS);
        for seg in &segs {
            prop_assert!(runs.iter().any(|(s, e)| *s <= seg.s && seg.e <= *e));
        }
    }

    /// The cut's own clock: inside a clip it is the kept length before that second; in a removed stretch there is
    /// none; and it never reaches the cut's length.
    #[test]
    fn cut_time_counts_kept_seconds_only(segs in clips(), t in 0.0f64..400.0) {
        let inside = segs.iter().position(|seg| seg.s <= t && t < seg.e);
        match (cut_play::cut_time(&segs, t), inside) {
            (Some(at), Some(index)) => {
                let before = kept_length(&segs[..index]);
                prop_assert!((at - (before + t - segs[index].s)).abs() < EPS);
                prop_assert!(at < kept_length(&segs) + EPS);
            }
            (None, None) => {}
            (got, want) => prop_assert!(false, "cut_time {:?} for a second inside clip {:?}", got, want),
        }
    }

    /// The line moves over kept seconds, jumps a removed stretch to the next clip's start, and ends past the last.
    #[test]
    fn advance_lands_on_kept_material(segs in clips(), from in 0.0f64..400.0, step in 0.0f64..5.0) {
        let target = from + step;
        match cut_play::advance(&segs, from, step) {
            At::Kept { t } => {
                prop_assert!((t - target).abs() < EPS);
                prop_assert!(segs.iter().any(|seg| seg.s <= t && t < seg.e));
            }
            At::JumpTo { t } => {
                prop_assert!(t > target);
                prop_assert!(segs.iter().any(|seg| (seg.s - t).abs() < EPS));
                // Nothing kept lies between where the line wanted to be and where it jumps.
                prop_assert!(!segs.iter().any(|seg| seg.e > target && seg.s < t));
            }
            At::Ended => prop_assert!(!segs.iter().any(|seg| seg.e > target)),
        }
    }

    /// A dragged border stops at the shortest scene and at its neighbours, and is otherwise left where it is.
    #[test]
    fn a_dragged_border_respects_its_walls(segs in clips(), pick in 0usize..12, t in -50.0f64..450.0, end in any::<bool>()) {
        prop_assume!(!segs.is_empty());
        let index = pick % segs.len();
        let held = &segs[index];
        let (rec_start, rec_end) = (0.0, segs.last().map_or(0.0, |seg| seg.e) + 10.0);
        let after = segs.get(index + 1).map_or(f64::INFINITY, |seg| seg.s);
        let before = if index == 0 { f64::NEG_INFINITY } else { segs[index - 1].e };
        let border = if end { Border::End } else { Border::Start };
        let at = cut_trim::clamp_edge(&segs, index, border, t, rec_start, rec_end);
        if end {
            prop_assert!(at >= held.s + MIN_SCENE_SECONDS - EPS);
            prop_assert!(at <= rec_end.min(after).max(held.s + MIN_SCENE_SECONDS) + EPS);
        } else {
            prop_assert!(at <= held.e - MIN_SCENE_SECONDS + EPS);
            prop_assert!(at >= rec_start.max(before).min(held.e - MIN_SCENE_SECONDS) - EPS);
        }
        let free = if end {
            t >= held.s + MIN_SCENE_SECONDS && t <= rec_end.min(after)
        } else {
            t <= held.e - MIN_SCENE_SECONDS && t >= rec_start.max(before)
        };
        if free {
            prop_assert!((at - t).abs() < EPS, "a border inside its walls moved: {} -> {}", t, at);
        }
    }

    /// A card spliced into footage cuts that footage open at the card's start; the footage seconds are kept and the
    /// list comes out in play order.
    #[test]
    fn splicing_a_card_keeps_every_footage_second(segs in clips(), pick in 0.0f64..1.0) {
        prop_assume!(!segs.is_empty());
        let end = segs.last().map_or(0.0, |seg| seg.e);
        let at = (pick * end * 10.0).round() / 10.0;
        let card = Seg { s: at, e: at, dur: 3.0, ins: "assets/card.svg".to_string(), ..Default::default() };
        let mut all = segs.clone();
        all.push(card);
        let out = cut::spliced(all);
        for pair in out.windows(2) {
            prop_assert!(pair[0].s <= pair[1].s);
        }
        let footage: Vec<&Seg> = out.iter().filter(|seg| !seg.is_insert()).collect();
        let kept: f64 = footage.iter().map(|seg| seg.e - seg.s).sum();
        prop_assert!((kept - kept_length(&segs)).abs() < EPS);
        prop_assert!(!footage.iter().any(|seg| seg.s < at && at < seg.e), "footage still runs over the card at {}", at);
        prop_assert_eq!(out.iter().filter(|seg| seg.is_insert()).count(), 1);
    }

    /// `holds.tsv` keeps every hold to the millisecond.
    #[test]
    fn the_hold_file_round_trips(draws in prop::collection::vec((0u32..100_000, 1u32..2_000), 0..20)) {
        let written: Vec<Hold> = draws
            .iter()
            .map(|(at, len)| Hold { at: f64::from(*at) / 1000.0, seconds: f64::from(*len) / 1000.0, late: *at % 2 == 0 })
            .collect();
        let read = holds::parse_tsv(&holds::tsv(&written));
        prop_assert_eq!(read.len(), written.len());
        for (a, b) in read.iter().zip(&written) {
            prop_assert!((a.at - b.at).abs() < 5e-4 && (a.seconds - b.seconds).abs() < 5e-4 && a.late == b.late);
        }
    }

    /// A rate is a rate: never negative, always finite, whatever the freezes claim.
    #[test]
    fn the_freeze_rate_is_a_rate(draws in prop::collection::vec((0u32..600, 1u32..600), 0..20), length in 1u32..600) {
        let found: Vec<Hold> = draws
            .iter()
            .map(|(at, len)| Hold { at: f64::from(*at) / 10.0, seconds: f64::from(*len) / 100.0, late: false })
            .collect();
        let rate = holds::per_minute(&found, f64::from(length));
        prop_assert!(rate >= 0.0);
        prop_assert!(rate.is_finite());
        prop_assert!(holds::fillable(&found).len() <= found.len());
    }

    /// Seconds as the logs spell them: at most two decimals, no trailing zeros, and the value read back.
    #[test]
    fn short_seconds_spells_the_value(hundredths in 0u32..10_000_000) {
        let value = f64::from(hundredths) / 100.0;
        let text = short_seconds(value);
        prop_assert!((text.parse::<f64>().unwrap() - value).abs() < 0.006, "{} -> {}", value, text);
        if let Some((_, decimals)) = text.split_once('.') {
            prop_assert!(decimals.len() <= 2 && !decimals.ends_with('0'), "{}", text);
        }
    }
}

#[test]
fn short_seconds_spells_whole_and_part_seconds() {
    assert_eq!(short_seconds(3.0), "3");
    assert_eq!(short_seconds(2.5), "2.5");
    assert_eq!(short_seconds(0.25), "0.25");
    assert_eq!(short_seconds(0.0), "0");
    assert_eq!(
        short_seconds(1.999),
        "2",
        "a value that rounds to a whole number is spelled bare"
    );
    assert_eq!(short_seconds(10.001), "10");
}

#[test]
fn an_empty_cut_has_no_time_and_no_runs() {
    assert!(cut_play::kept_runs(&[]).is_empty());
    assert_eq!(cut_play::cut_time(&[], 5.0), None);
    assert!(matches!(cut_play::advance(&[], 0.0, 1.0), At::Ended));
    assert_eq!(
        timeline::filmed_seconds(&[], 7.5),
        7.5,
        "with nothing filmed the ruler is the session clock"
    );
    assert_eq!(timeline::clock_at(&[], 7.5), 7.5);
}
