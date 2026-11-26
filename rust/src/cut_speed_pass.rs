//! F3.10 Speeds proposed by the model (after the cut) — `spec/06-effects.md` F3.10, steps S1–S5.

use crate::cut::Fx;
use crate::cut_captions;
use crate::cut_speed;
use crate::tools;
use crate::tools::clips::Clips;

/// F3.10 S4 (`P.policy.speedGapSeconds`): four seconds apart reads as two runs, not one with a hiccup.
pub const GAP_SECONDS: f64 = 4.0;

/// F3.10 S1: tells the model how much there is to save, so "longer dull stretch → higher rate" has a denominator.
pub const FOOTAGE_HEADER: &str = "FOOTAGE:";

/// F3.10 S4: the ramp a proposed speed asks for at each edge, before F3.3 decides whether it can be built.
pub const PROPOSED_RAMP_SECONDS: f64 = 1.0;

/// F3.10 S3: how near to 1 a rate has to be to say nothing.
pub const NEUTRAL_TOLERANCE: f64 = 0.01;

/// F3.10 S1: the clips' own seconds added up, before any rate shortens them.
pub fn footage_total(clips: &Clips) -> f64 {
    clips.clips().iter().map(|clip| clip.length).sum()
}

pub fn noted_clip_line(clips: &Clips, n: u32, length: f64) -> String {
    let mut line = cut_captions::clip_line(n, length);
    let captions = clips.captions_of(n).len();
    if captions > 0 {
        line.push_str(&format!(", {captions} caption(s) -- runs at 1"));
    }
    line
}

#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub clip: u32,
    pub rate: f64,
}

/// One call's outcome, here and in the decorations pass; `Refused` costs no round, only [`Reply::fault`] does.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    Placed(Fx),
    Ignored,
    Refused(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub effects: Vec<Fx>,
    pub answers: Vec<Answer>,
    pub fault: Option<String>,
}

impl Reply {}

pub fn is_neutral(rate: f64) -> bool {
    (rate - 1.0).abs() < NEUTRAL_TOLERANCE
}

pub fn ramp(rate: f64, dur: f64) -> (f64, f64) {
    let asked = PROPOSED_RAMP_SECONDS.min(dur / 4.0);
    cut_speed::ramps(rate, dur, asked, asked)
}

pub fn place(clips: &Clips, calls: &[Call]) -> Reply {
    let mut reply = place_each(clips, calls, |call| call.clip, place_one);
    reply.effects = merge(&reply.effects);
    reply
}

fn place_one(batch: &mut Clips, call: &Call) -> Answer {
    if call.rate <= 0.0 || is_neutral(call.rate) {
        return Answer::Ignored;
    }
    let answer = batch.set_clip_speed(call.clip, call.rate);
    let body = match tool_body(&answer) {
        Ok(body) => body,
        Err(reason) => return Answer::Refused(reason),
    };
    // The rate as applied: §3.7 clamps what will not render, so the record never promises seconds it cannot give.
    let applied = body
        .get("applied")
        .and_then(|v| v.as_f64())
        .unwrap_or(call.rate);
    let clip = batch
        .clips()
        .iter()
        .find(|c| c.n == call.clip)
        .expect("S2 checked membership");
    let (trans, tout) = ramp(applied, clip.length);
    Answer::Placed(Fx {
        kind: "speed".into(),
        t: clip.start,
        dur: clip.length,
        rate: applied,
        trans,
        tout,
        ..Default::default()
    })
}

/// Both passes' walk: a clip outside the list loses the whole reply; calls land on a clone of the caller's clips.
pub fn place_each<C>(
    clips: &Clips,
    calls: &[C],
    clip_of: fn(&C) -> u32,
    one: fn(&mut Clips, &C) -> Answer,
) -> Reply {
    let count = clips.clips().len() as u32;
    for call in calls {
        if let Some(problem) = cut_captions::clip_outside(clip_of(call), 1, count) {
            return Reply {
                effects: Vec::new(),
                answers: Vec::new(),
                fault: Some(problem),
            };
        }
    }
    let mut batch = clips.clone();
    let mut answers = Vec::new();
    let mut effects = Vec::new();
    for call in calls {
        let answer = one(&mut batch, call);
        if let Answer::Placed(fx) = &answer {
            effects.push(fx.clone());
        }
        answers.push(answer);
    }
    Reply {
        effects,
        answers,
        fault: None,
    }
}

/// `Err` is the sentence to refuse the call with.
pub fn tool_body(answer: &str) -> Result<serde_json::Value, String> {
    let Ok(body) = serde_json::from_str::<serde_json::Value>(answer) else {
        return Err(answer.to_string());
    };
    if let Some(reason) = body.get("error").and_then(|e| e.as_str()) {
        return Err(reason.to_string());
    }
    Ok(body)
}

/// F3.10 S4: same-rate runs within [`GAP_SECONDS`] fold into one, taking the later one's fade out.
pub fn merge(fxs: &[Fx]) -> Vec<Fx> {
    let mut speeds: Vec<Fx> = fxs
        .iter()
        .filter(|fx| fx.effect_kind() == Some(crate::cut::EffectKind::Speed) && fx.rate > 0.0)
        .cloned()
        .collect();
    speeds.sort_by(|a, b| a.t.total_cmp(&b.t));

    let mut out: Vec<Fx> = Vec::new();
    for fx in speeds {
        match out.last_mut() {
            Some(prev)
                // §7: sound answers do not merge.
                if prev.rate == fx.rate
                    && prev.snd == fx.snd
                    && fx.t - (prev.t + prev.dur) < GAP_SECONDS =>
            {
                let end = (prev.t + prev.dur).max(fx.t + fx.dur);
                prev.dur = end - prev.t;
                prev.tout = fx.tout;
            }
            _ => out.push(fx),
        }
    }

    let rest = fxs
        .iter()
        .filter(|fx| !(fx.effect_kind() == Some(crate::cut::EffectKind::Speed) && fx.rate > 0.0))
        .cloned();
    out.extend(rest);
    out
}

/// F3.10 S5: the pass's success line, em dash (U+2014) as in the spec, clocks padded by [`tools::mm_ss`].
/// N counts clips running fast at their middle ([`cut_speed::rate_at`]), not merged stretches.
pub fn runs_fast(clips: &Clips, effects: &[Fx], footage: f64) -> String {
    let merged = merge(effects);
    let mut seconds = 0.0;
    let mut fast = 0usize;
    for clip in clips.clips() {
        let rate = cut_speed::rate_at(&merged, clip.start + clip.length / 2.0);
        if (rate - 1.0).abs() > NEUTRAL_TOLERANCE {
            fast += 1;
        }
        // The clip on screen: its own seconds at the rate covering it.
        seconds += clip.length / cut_speed::applied_rate(rate);
    }
    format!(
        ">>> speed: {fast} clip(s) run fast \u{2014} {} of video from {} of footage",
        tools::mm_ss(seconds),
        tools::mm_ss(footage)
    )
}

/// F3.10 S5: the pass gave up after its one retry; the cut carries no speeds.
pub fn no_answer() -> String {
    "!!! speed: no usable answer \u{2014} every clip plays at 1".to_string()
}

/// F3.10 S5: what is logged between the two attempts.
pub fn rejected(problem: &str) -> String {
    format!(">>> speed rejected: {problem}")
}
