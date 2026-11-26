//! F2.2: the leg ▶✂ drives while the cut preview runs: the one idle spare pipeline S5 arms ahead of each jump,
//! and the dimmed removed stretches (S6); [`crate::cut_play`] holds the rules.

use std::rc::Rc;

use crate::{
    cut::{Cut, Seg},
    cut_hear, cut_play,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tick {
    pub head: f64,
    pub clock: f64,
    pub ended: bool,
    pub armed_before: Option<f64>,
    pub jumped: bool,
    /// When the kept run ends inside this tick: the loop jumps at that moment, as the render cuts there.
    pub seam_in: Option<f64>,
}

/// S5: the timed crossing is still due: a kept run ends at `end`, and the player (if it can say) is within a tick.
pub fn seam_still_due(cut: &Cut, end: f64, player: Option<f64>) -> bool {
    let tick = crate::preview::TICK_MS as f64 / 1000.0;
    let runs_end_there = cut_play::kept_runs(&cut.segs)
        .iter()
        .any(|&(_, e)| (e - end).abs() < 1e-6);
    runs_end_there && player.is_none_or(|at| (at - end).abs() <= tick)
}

pub fn seam_within(cut: &Cut, from: f64, within: f64) -> Option<f64> {
    cut_play::kept_runs(&cut.segs)
        .into_iter()
        .find(|&(s, e)| from >= s && from < e)
        .map(|(_, e)| e - from)
        .filter(|left| *left < within)
}

/// S5: one tick; a jump reports the new head, and `clock` is the whole cut length once `ended`.
pub fn tick(cut: &Cut, from: f64, elapsed_ms: u64) -> Tick {
    let elapsed = elapsed_ms as f64 / 1000.0;
    let armed_before = peek_spare();
    if let Some(left) = seam_within(cut, from, elapsed) {
        return Tick {
            head: from,
            clock: cut_play::cut_time(&cut.segs, from).unwrap_or_else(|| kept_length(cut)),
            ended: false,
            armed_before,
            jumped: false,
            seam_in: Some(left),
        };
    }
    let moved = cut_play::advance(&cut.segs, from, elapsed);
    match moved {
        cut_play::At::Kept { t } | cut_play::At::JumpTo { t } => Tick {
            head: t,
            clock: cut_play::cut_time(&cut.segs, t).unwrap_or_else(|| kept_length(cut)),
            ended: false,
            armed_before,
            jumped: matches!(moved, cut_play::At::JumpTo { .. }),
            seam_in: None,
        },
        cut_play::At::Ended => {
            // Hold the line on the last kept end rather than where the tick overshot.
            let last_end = last_kept_end(cut);
            Tick {
                head: last_end,
                clock: cut_play::cut_time(&cut.segs, last_end)
                    .or_else(|| cut_play::cut_time(&cut.segs, from))
                    .unwrap_or(kept_length(cut)),
                ended: true,
                armed_before,
                jumped: false,
                seam_in: None,
            }
        }
    }
}

/// S5: arm the one spare for the next jump, `P.eng.preloadLeadSeconds` ahead; the page starts the process.
pub fn arm_spare(cut: &Cut, t: f64) -> Option<f64> {
    let opened = cut_play::preload_ahead(&cut.segs, t);
    SPARE.with(|slot| *slot.borrow_mut() = opened);
    opened
}

pub fn arm_spare_page(cut: &Cut, t: f64, page: &dyn CutPreviewPage) -> Option<f64> {
    let opened = arm_spare(cut, t);
    // Only a changed armed second is worth a page call ([`cut_play::worth_arming`]).
    let worth = cut_play::worth_arming(previous_spare(), opened);
    let prerolled = match (worth, opened) {
        (true, Some(at)) => page.arm_spare_at(at),
        _ => false,
    };
    // Only a second the page really prerolled is held; a refused arm is asked again next tick.
    if prerolled || opened.is_none() {
        LAST_ARMED.with(|slot| *slot.borrow_mut() = opened);
    }
    opened
}

fn previous_spare() -> Option<f64> {
    LAST_ARMED.with(|slot| *slot.borrow())
}

pub fn peek_spare() -> Option<f64> {
    SPARE.with(|slot| *slot.borrow())
}

/// The armed second comes from the tick ([`Tick::armed_before`]); `P.eng.preloadToleranceSeconds` is float slack.
pub fn reached_spare(armed: Option<f64>, t: f64) -> bool {
    armed.is_some_and(|armed| (armed - t).abs() <= crate::preview::PRELOAD_TOLERANCE_SECONDS)
}

/// Paused, cut changed, or the review took the pipeline; the page's process goes with it.
pub fn clear_spare(page: &dyn CutPreviewPage) {
    SPARE.with(|slot| *slot.borrow_mut() = None);
    LAST_ARMED.with(|slot| *slot.borrow_mut() = None);
    page.drop_spare();
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Routings {
    pub still: bool,
    pub rate: f64,
    /// Slider × the cut's volume effects, in `0..=MAX_GAIN`; never written back as a slider percent.
    pub gain: f64,
}

pub fn route(cut: &Cut, t: f64, volume: f64) -> Routings {
    let under = cut_play::visible_seg_at(&cut.segs, t);
    let frame = frame(cut, under, t);
    Routings {
        still: frame.still,
        rate: frame.rate,
        gain: cut_hear::mix_gain(
            volume,
            if cut_hear::bed_silenced_under(&cut.fx, t) {
                0.0
            } else {
                cut_hear::gain_under(&cut.fx, t)
            },
        ),
    }
}

thread_local! {
    static SPARE: std::cell::RefCell<Option<f64>> = const { std::cell::RefCell::new(None) };
    static LAST_ARMED: std::cell::RefCell<Option<f64>> = const { std::cell::RefCell::new(None) };
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub still: bool,
    pub rate: f64,
    pub volume: bool,
}

pub fn frame(cut: &Cut, seg: Option<&Seg>, t: f64) -> Frame {
    Frame {
        still: cut_play::shows_a_still(cut, t),
        // A rate on the seg wins; the page's cut is never split by speed, so a ⏩ Speed is read off the effects, flat.
        rate: seg
            .filter(|seg| seg.rate > 0.0)
            .map(cut_play::played_rate)
            .unwrap_or_else(|| {
                if seg.is_some() {
                    crate::cut_speed_play::flat_rate_at(&cut.fx, t)
                } else {
                    cut_play::FLAT_RATE
                }
            }),
        volume: seg.map(cut_play::volume_applies).unwrap_or(true),
    }
}

/// S2's refusal for ways in that cannot switch the preview; `None` means toggle as usual.
pub fn other_way_in(cut: &Cut) -> Option<&'static str> {
    if cut_play::empty(cut) {
        Some(cut_play::EMPTY_CUT_REFUSAL)
    } else {
        None
    }
}

/// S5: the cut preview's tick loop, started once per window; a no-op unless the preview is the plain cut.
pub fn start_cut_preview_tick(page: Rc<dyn CutPreviewPage>) {
    glib::timeout_add_local(
        std::time::Duration::from_millis(crate::preview::TICK_MS),
        move || {
            if !page.alive() {
                return glib::ControlFlow::Break;
            }
            // Only a PLAYING ▶✂ drives this loop; a paused cut's line and picture stand.
            if !page.cut_only() || !page.playing() {
                return glib::ControlFlow::Continue;
            }
            let from = page
                .player_second()
                .or_else(|| page.playhead())
                .unwrap_or(0.0);
            let step = tick(&page.cut(), from, crate::preview::TICK_MS);
            if let Some(left) = step.seam_in {
                // The seam falls inside this tick: cross it when the player gets there, at the render's cut.
                let page = page.clone();
                let end = from + left;
                glib::timeout_add_local_once(
                    std::time::Duration::from_secs_f64(left.max(0.0)),
                    move || {
                        if !page.cut_only() || !page.playing() {
                            return;
                        }
                        let cut_ = page.cut();
                        // Only the timed crossing; a moved line, a jump already made or an edit is the next tick's.
                        if seam_still_due(&cut_, end, page.player_second()) {
                            let step = tick(&cut_, end, 0);
                            run_step(&*page, &cut_, step);
                        }
                    },
                );
            }
            let cut_ = page.cut();
            run_step(&*page, &cut_, step);
            glib::ControlFlow::Continue
        },
    );
}

pub fn run_step(page: &dyn CutPreviewPage, cut_: &Cut, step: Tick) {
    // The sound stops at the stretch's end in the stream; set before the line moves so a jump's cue installs it first.
    page.silence_after(
        if step.ended {
            None
        } else {
            stretch_end(cut_, step.head)
        },
        !step.jumped,
    );
    page.set_playhead(step.head);
    // S5 order: the swap first (the join must not wait), then the spare for the NEXT jump, then the three answers.
    let onto_the_spare = step.jumped
        || reached_spare(step.armed_before, step.head)
        || reached_spare(peek_spare(), step.head);
    if onto_the_spare {
        let found = page.cross_into_spare();
        if found {
            clear_spare(page);
        }
    }
    arm_spare_page(cut_, step.head, page);
    let answers = route(cut_, step.head, page.volume());
    let released = page.hold_still(answers.still);
    // Ask for a rate only when the process is not held on a stop's frame; a re-cue would lose the still.
    if changed_rate(answers.rate) && !released {
        page.play_rate(answers.rate, step.head);
    }
    page.apply_gain(answers.gain, step.head);
    page.say_clock(step.clock, step.ended);
    if step.ended {
        clear_spare(page);
        // Past the last clip the preview pauses, or every tick would move the line back and write all this again.
        page.pause_at_end();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StillStep {
    Hold,
    Release,
    Nothing,
}

/// The tick's step, and whether it released a still (the one tick whose rate waits: a re-cue loses the frame).
pub fn still_step(was_held: bool, hold: bool) -> (StillStep, bool) {
    match (was_held, hold) {
        (false, true) => (StillStep::Hold, false),
        (true, false) => (StillStep::Release, true),
        _ => (StillStep::Nothing, false),
    }
}

/// What the tick loop needs from the page; `src/ui/window.rs` implements it over its player and cut slots.
pub trait CutPreviewPage {
    /// Whether the page's window is still the app's; a closed one ends its tick.
    fn alive(&self) -> bool {
        true
    }
    fn cut_only(&self) -> bool;
    fn playing(&self) -> bool {
        true
    }
    fn playhead(&self) -> Option<f64>;
    fn set_playhead(&self, at: f64);
    fn cut(&self) -> Cut;
    fn say_clock(&self, clock: f64, ended: bool);
    fn pause_at_end(&self) {}
    fn volume(&self) -> f64;
    /// S5: preroll the spare at `at`; the page names the files. Answers whether a pipeline opened.
    fn arm_spare_at(&self, at: f64) -> bool;
    fn cross_into_spare(&self) -> bool;
    fn drop_spare(&self);
    fn hold_still(&self, hold: bool) -> bool;
    fn play_rate(&self, rate: f64, at: f64) -> bool;
    /// S5: this second's gain, never a slider percent (F2.5 S6); `at_secs` as playbin's volume is set at a second.
    fn apply_gain(&self, gain: f64, at_secs: f64);
    /// The player's session second, so the line cannot drift from the picture; `None` keeps the line's own.
    fn player_second(&self) -> Option<f64> {
        None
    }
    /// S5: silence the sound from this session second on, in the stream; `None` for nothing.
    fn silence_after(&self, _session: Option<f64>, _now: bool) {}
}

pub fn stretch_end(cut: &Cut, at: f64) -> Option<f64> {
    cut_play::kept_runs(&cut.segs)
        .into_iter()
        .find(|&(s, e)| at >= s - 1e-6 && at < e)
        .map(|(_, e)| e)
}

/// Thread-local, as each window's tick is the only writer; a re-cue costs one per rate change.
fn changed_rate(rate: f64) -> bool {
    thread_local! {
        static RATE: std::cell::Cell<f64> = const { std::cell::Cell::new(f64::NAN) };
    }
    RATE.with(|cell| {
        let previous = cell.get();
        cell.set(rate);
        (previous - rate).abs() > f64::EPSILON
    })
}

pub fn clock_line(clock: f64, ended: bool) -> String {
    let face = crate::preview::clock(Some(clock));
    if ended {
        format!(
            ">>> preview: {face} \u{2014} past the last clip, paused \u{b7} {}",
            cut_play::cut_clock_note()
        )
    } else {
        format!(">>> preview: {face} \u{b7} {}", cut_play::cut_clock_note())
    }
}

pub(crate) fn kept_length(cut: &Cut) -> f64 {
    cut.segs
        .iter()
        .filter(|seg| seg.e > seg.s)
        .map(|seg| seg.e - seg.s)
        .sum()
}

fn last_kept_end(cut: &Cut) -> f64 {
    cut.segs
        .iter()
        .filter(|seg| seg.e > seg.s)
        .map(|seg| seg.e)
        .fold(0.0, f64::max)
}
