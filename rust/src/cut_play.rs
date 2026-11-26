//! F2.2 — ▶✂: play the CUT instead of the recording.

use crate::{
    cut::{Cut, Seg},
    cut_review, cut_screen,
    preview::{self, Player},
};

/// S1's greyed rule from the logic side; [`cut_screen::can_play_cut`] answers it for the button.
pub fn empty(cut: &Cut) -> bool {
    !cut_screen::can_play_cut(cut)
}

pub const NOTHING_TO_PLAY: &str =
    "preview is the cut \u{2014} and the cut is empty, so \u{25b6}\u{2702} \
has nothing to play until a clip is added";

/// S2's refusal from the other ways in (Space, a picture click, the run bar), which cannot switch the preview.
pub const EMPTY_CUT_REFUSAL: &str =
    "the cut is empty \u{2014} add a clip to play it, or press \u{25b6} \
to play the recording instead";

pub const SWITCH_STATUS: &str = "preview is the cut \u{2014} the clock reads the finished video";

pub const REVIEW_ENDED_STATUS: &str =
    "the review is over \u{2014} playing the plain cut, every kept second and nothing else";

/// Cards (`e <= s`) carry no length and would make a clip of an instant; `shell::cut_seconds` filters the same.
fn visible(seg: &Seg) -> bool {
    seg.e > seg.s
}

/// The clip the line is on; `None` in a removed stretch, which has no rate or still of its own.
pub fn visible_seg_at(segs: &[Seg], t: f64) -> Option<&Seg> {
    segs.iter()
        .find(|seg| visible(seg) && t >= seg.s && t < seg.e)
}

pub fn snap_to_kept(segs: &[Seg], line: f64) -> f64 {
    let Some(last) = segs.iter().rfind(|seg| visible(seg)) else {
        return 0.0;
    };
    // Inside a kept clip already: the line stays where it is. Forward otherwise.
    if segs
        .iter()
        .any(|seg| visible(seg) && line >= seg.s && line < seg.e)
    {
        return line;
    }
    match segs.iter().find(|seg| visible(seg) && seg.s > line) {
        Some(seg) => seg.s,
        None => last.s,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pressed {
    Refused(&'static str),
    /// S2: the preview became the cut; `kept_playing` when it was already playing, else it starts from the line.
    SwitchedToCut {
        kept_playing: bool,
        status: String,
    },
    ReviewEnded {
        status: &'static str,
    },
    Toggled(Toggle),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Toggle {
    Paused,
    Playing { from: f64 },
}

pub fn pressed(player: &mut Player, cut: &Cut) -> Pressed {
    // S1: no clips. Greyed on the button, and refused outright when the press came another way.
    if empty(cut) {
        return Pressed::Refused(NOTHING_TO_PLAY);
    }

    // S2: the preview is the recording → switch to the cut, snapping the line onto kept material.
    if !player.cut_only && !player.reviewing {
        let kept_playing = player.transport.playing;
        player.cut_only = true;
        player.transport.started = true;
        player.transport.playing = true;
        let snapped = snap_to_kept(&cut.segs, player.playhead.unwrap_or(0.0));
        player.playhead = Some(snapped);
        return Pressed::SwitchedToCut {
            kept_playing,
            status: SWITCH_STATUS.to_string(),
        };
    }

    // S3: a review is running: end it; `switch_over` leaves the transport alone, which is "carry on".
    if player.reviewing {
        cut_review::switch_over(player);
        player.cut_only = true;
        player.transport.started = true;
        player.transport.playing = true;
        if let Some(line) = player.playhead {
            player.playhead = Some(snap_to_kept(&cut.segs, line));
        }
        return Pressed::ReviewEnded {
            status: REVIEW_ENDED_STATUS,
        };
    }

    if player.transport.playing {
        player.transport.playing = false;
        return Pressed::Toggled(Toggle::Paused);
    }
    let from = snap_to_kept(
        &cut.segs,
        player.playhead.unwrap_or_else(|| first_start(&cut.segs)),
    );
    player.transport.started = true;
    player.transport.playing = true;
    player.playhead = Some(from);
    Pressed::Toggled(Toggle::Playing { from })
}

/// The first kept start; `segs` is not sorted by `s`, so the minimum.
fn first_start(segs: &[Seg]) -> f64 {
    segs.iter()
        .filter(|seg| visible(seg))
        .map(|seg| seg.s)
        .min_by(f64::total_cmp)
        .unwrap_or(0.0)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum At {
    Kept { t: f64 },
    JumpTo { t: f64 },
    Ended,
}

pub fn advance(segs: &[Seg], from: f64, elapsed: f64) -> At {
    let target = from + elapsed;
    if segs
        .iter()
        .any(|seg| visible(seg) && target >= seg.s && target < seg.e)
    {
        return At::Kept { t: target };
    }
    match segs.iter().find(|seg| visible(seg) && seg.s > target) {
        Some(seg) => At::JumpTo { t: seg.s },
        None => At::Ended,
    }
}

/// The kept clips as merged runs, so back-to-back clips are one stretch rather than a fake jump.
pub fn kept_runs(segs: &[Seg]) -> Vec<(f64, f64)> {
    let mut clips: Vec<(f64, f64)> = segs
        .iter()
        .filter(|seg| visible(seg))
        .map(|seg| (seg.s, seg.e))
        .collect();
    clips.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut runs: Vec<(f64, f64)> = Vec::with_capacity(clips.len());
    for (start, end) in clips {
        match runs.last_mut() {
            // Touching counts as merged: no gap means no jump to preload for.
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => runs.push((start, end)),
        }
    }
    runs
}

pub fn preload_ahead(segs: &[Seg], t: f64) -> Option<f64> {
    preview::preload_target(&kept_runs(segs), t)
}

/// Whether an arm is worth a process: there is a jump to arm for, and the slot does not already hold its second.
pub fn worth_arming(armed_held: Option<f64>, wants: Option<f64>) -> bool {
    let Some(at) = wants else { return false };
    armed_held != Some(at)
}

/// The cut's own second for a session second; `None` in a removed stretch.
pub fn cut_time(segs: &[Seg], session_t: f64) -> Option<f64> {
    let mut out = 0.0;
    for seg in segs.iter().filter(|seg| visible(seg)) {
        if seg.s <= session_t && session_t < seg.e {
            return Some(out + (session_t - seg.s));
        }
        out += seg.e - seg.s;
    }
    None
}

/// [`cut_time`] backwards, clamped to the cut's first and last second.
pub fn session_time(segs: &[Seg], cut_t: f64) -> f64 {
    let mut out = 0.0;
    let mut last = None;
    for seg in segs.iter().filter(|seg| visible(seg)) {
        let length = seg.e - seg.s;
        if cut_t < out + length {
            return seg.s + (cut_t - out).max(0.0);
        }
        out += length;
        last = Some(seg.e);
    }
    last.unwrap_or(cut_t.max(0.0))
}

pub fn cut_clock_note() -> &'static str {
    "the clock reads the cut's own time, not the session's \u{2014} the removed stretches are not counted"
}

/// S5: speed effects play flat, no ramp; [`crate::cut_speed`] owns the rates.
pub const FLAT_RATE: f64 = 1.0;

/// §06 F3.3: a stop holds the frame for its own length, as the render does.
pub fn shows_a_still(cut: &Cut, session_t: f64) -> bool {
    cut.fx.iter().any(|fx| {
        fx.kind == "speed" && fx.rate == 0.0 && session_t >= fx.t && session_t < fx.t + fx.dur
    })
}

pub fn played_rate(seg: &Seg) -> f64 {
    if seg.rate > 0.0 {
        seg.rate
    } else {
        FLAT_RATE
    }
}

/// S5: volume effects always apply in the cut preview; named so the page reads a decision.
pub fn volume_applies(_seg: &Seg) -> bool {
    true
}
