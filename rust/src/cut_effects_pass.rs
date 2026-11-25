//! F3.11 Decorations proposed by the model (after the cut) — `spec/06-effects.md` F3.11, steps S1–S5.

use crate::cut::Fx;
use crate::cut_captions;
use crate::cut_speed_pass;
use crate::fx_zoom;
use crate::tools::clips::Clips;

pub use crate::cut_speed_pass::{Answer, Reply};

/// [`brief_over`] with each clip's notes ([`clip_notes`]) under its line: who is on screen and what is said.
pub fn brief_with(
    clips: &Clips,
    speeds: &[(u32, f64)],
    rows: &[String],
    notes: &[(u32, Vec<String>)],
) -> String {
    let mut lines = crate::effect_overlap::brief_lines(rows)
        .into_iter()
        .collect::<Vec<_>>();
    lines.push(cut_captions::CLIPS_HEADER.to_string());
    for clip in clips.clips() {
        let mut line = cut_speed_pass::noted_clip_line(clips, clip.n, clip.length);
        if let Some((_, rate)) = speeds.iter().find(|(n, _)| *n == clip.n) {
            if *rate > 0.0 && *rate != 1.0 {
                line.push_str(&format!(", plays at {}", trim_number(*rate)));
                line.push('x');
            }
        }
        lines.push(line);
        if let Some((_, under)) = notes.iter().find(|(n, _)| *n == clip.n) {
            lines.extend(under.iter().cloned());
        }
    }
    lines.join("\n")
}

/// F3.11 S1: under each clip, the camera it is shown from (recording, and person per `prepare/who.json`) and each
/// transcript line over it by offset and speaker; `cameras[row]` is the recording on row `row`.
pub fn clip_notes(
    clips: &Clips,
    segs: &[crate::cut::Seg],
    cameras: &[String],
    people: &[crate::who::Person],
    said: &[crate::textfmt::SessionLine],
) -> Vec<(u32, Vec<String>)> {
    let name_of_speaker = |label: &str| {
        people
            .iter()
            .find(|person| person.speaker == label && !person.name.trim().is_empty())
            .map_or(label.to_string(), |person| person.name.clone())
    };
    let person_on = |recording: &str| {
        people
            .iter()
            .find(|person| {
                !person.camera.is_empty()
                    && (recording == person.camera
                        || recording.starts_with(&format!("{}.", person.camera)))
            })
            .map(|person| person.name.clone())
    };
    let mut out = Vec::new();
    for clip in clips.clips() {
        let (from, to) = (clip.start, clip.start + clip.length);
        let mut lines = Vec::new();
        if let Some(scene) = segs
            .iter()
            .find(|seg| !seg.is_insert() && (seg.s - from).abs() < 1e-6)
        {
            let row = crate::cut_cam::scene_row(scene).max(0) as usize;
            let mut shown = format!("  SHOWN: camera {}", row + 1);
            if let Some(recording) = cameras.get(row).filter(|name| !name.is_empty()) {
                shown.push_str(&format!(" ({recording})"));
                if let Some(person) = person_on(recording) {
                    shown.push_str(&format!(" \u{2014} {person}"));
                }
            }
            lines.push(shown);
        }
        // Each camera's transcript spells the line its own way; it is said once.
        let mut seen: Vec<(i64, String)> = Vec::new();
        for line in said
            .iter()
            .filter(|line| crate::who::is_speaker(&line.who) && line.start < to && line.end > from)
        {
            let plain: String = line
                .text
                .to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric() || c.is_whitespace())
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let key = ((line.start * 10.0).round() as i64, plain);
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            lines.push(format!(
                "  [+{:.1}s] {}: {}",
                (line.start - from).max(0.0),
                name_of_speaker(&line.who),
                opening_words(line.text.trim())
            ));
        }
        if !lines.is_empty() {
            out.push((clip.n, lines));
        }
    }
    out
}

fn trim_number(value: f64) -> String {
    let mut text = format!("{value}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    text
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Call {
    pub clip: u32,
    pub kind: String,
    pub start: f64,
    pub end: f64,
    pub gain: Option<f64>,
    pub closer: Option<f64>,
    pub glide: Option<f64>,
    pub keep: Option<String>,
}

/// A proposed zoom's style; `None`/false is the default: centred, [`ZOOM_HEIGHT`] tall, [`glide`]'s seconds.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ZoomStyle {
    /// How much closer the camera comes: 1.3 shows the middle 1/1.3 of the picture.
    pub closer: Option<f64>,
    /// Seconds the camera takes to come in (and, ending inside its scene, to go back out).
    pub glide: Option<f64>,
    /// Keep the top of the picture (heads) and lose the bottom (the table, the hands).
    pub keep_top: bool,
}

impl ZoomStyle {
    pub fn of(call: &Call) -> Self {
        ZoomStyle {
            closer: call.closer,
            glide: call.glide,
            keep_top: call.keep.as_deref().map(str::trim) == Some("top"),
        }
    }
}

pub const CLOSER_RANGE: (f64, f64) = (1.05, 3.0);

pub fn place(clips: &Clips, calls: &[Call]) -> Reply {
    cut_speed_pass::place_each(clips, calls, |call| call.clip, place_one)
}

fn place_one(batch: &mut Clips, call: &Call) -> Answer {
    if is_no_change(call) {
        return Answer::Ignored;
    }
    // No box: this pass offers none, so every proposed zoom gets §F3.11's centred default.
    let answer = batch.add_effect(call.clip, &call.kind, call.start, call.end, call.gain, None);
    let body = match cut_speed_pass::tool_body(&answer) {
        Ok(body) => body,
        Err(reason) => return Answer::Refused(reason),
    };
    let (Some(kind), Some(span)) = (body.get("kind").and_then(|v| v.as_str()), span_of(&body))
    else {
        return Answer::Refused(answer);
    };
    let gain = body.get("gain").and_then(|v| v.as_f64());
    let at = batch
        .clips()
        .iter()
        .find(|c| c.n == call.clip)
        .expect("S2 checked membership")
        .start;
    Answer::Placed(defaults_styled(kind, at, span, gain, &ZoomStyle::of(call)))
}

/// F3.11 S3: a volume of 1 or none asks no change; checked before the tool so it is silence, not a refusal.
fn is_no_change(call: &Call) -> bool {
    call.kind == "volume" && matches!(call.gain, None | Some(1.0))
}

fn span_of(body: &serde_json::Value) -> Option<(f64, f64)> {
    let span = body.get("span")?.as_array()?;
    Some((span.first()?.as_f64()?, span.get(1)?.as_f64()?))
}

pub const ZOOM_HEIGHT: f64 = 0.6;

pub const STOP_FADE_CAP_SECONDS: f64 = 0.3;

/// F3.11 S4 (`glides min(1, d/3)`): [`fx_zoom::GLIDE_SECONDS`] shrunk to fit; without a glide a zoom is a jump cut.
pub fn glide(dur: f64) -> f64 {
    fx_zoom::GLIDE_SECONDS.min(dur / 3.0)
}

pub fn stop_fade(dur: f64) -> f64 {
    STOP_FADE_CAP_SECONDS.min(dur / 4.0)
}

/// F3.11 S4 (`volume ramps min(1, d/4)`): the same 1 s cap as a proposed speed's ramp.
pub fn ramp(dur: f64) -> f64 {
    cut_speed_pass::PROPOSED_RAMP_SECONDS.min(dur / 4.0)
}

/// [`defaults`] with a zoom's [`ZoomStyle`] applied: `closer` sets the height (1/closer, in [`CLOSER_RANGE`]),
/// `keep_top` hangs the window from the picture's top edge, `glide` sets both glides (each at most half the zoom).
pub fn defaults_styled(
    kind: &str,
    at: f64,
    span: (f64, f64),
    gain: Option<f64>,
    style: &ZoomStyle,
) -> Fx {
    let dur = span.1 - span.0;
    let t = at + span.0;
    match kind {
        "zoom" => {
            let glide = style
                .glide
                .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
                .map_or(glide(dur), |seconds| seconds.min(dur / 2.0));
            // §9's model-pass clause is the one source of the framing.
            let (cx, cy, hf) = crate::effect_overlap::suggested_zoom_is_centred();
            let hf = style
                .closer
                .filter(|closer| closer.is_finite())
                .map_or(hf, |closer| {
                    1.0 / closer.clamp(CLOSER_RANGE.0, CLOSER_RANGE.1)
                });
            let cy = if style.keep_top { hf / 2.0 } else { cy };
            Fx {
                kind: "zoom".into(),
                t,
                dur,
                cx: Some(cx),
                cy: Some(cy),
                hf: Some(hf),
                cam: crate::effect_overlap::SUGGESTED_ROW,
                trans: glide,
                tout: glide,
                ease: fx_zoom::EASE_IN_OUT.to_string(),
                ..Default::default()
            }
        }
        "stop" => {
            let fade = stop_fade(dur);
            Fx {
                kind: "speed".into(),
                t,
                dur,
                rate: 0.0,
                trans: fade,
                tout: fade,
                cam: crate::effect_overlap::SUGGESTED_ROW,
                ..Default::default()
            }
        }
        _ => {
            let ramp = ramp(dur);
            let placed = Fx {
                kind: "volume".into(),
                t,
                dur,
                gain: gain.unwrap_or(1.0),
                trans: ramp,
                tout: ramp,
                cam: crate::effect_overlap::SUGGESTED_ROW,
                ..Default::default()
            };
            debug_assert!(
                crate::fx_record::rides_whole_bed(&placed),
                "a proposed volume must duck the whole bed"
            );
            placed
        }
    }
}

/// F3.11 S4 / §9: each zoom goes on the camera of the scene it starts in; one running to a scene's end where the
/// picture cuts away stays close into the cut instead of gliding out.
pub fn fit_to_scenes(effects: &mut [Fx], segs: &[crate::cut::Seg]) {
    let mut scenes: Vec<&crate::cut::Seg> = segs.iter().filter(|seg| !seg.is_insert()).collect();
    scenes.sort_by(|a, b| a.s.total_cmp(&b.s));
    for fx in effects
        .iter_mut()
        .filter(|fx| fx.effect_kind() == Some(crate::cut::EffectKind::Zoom))
    {
        let Some(at) = scenes
            .iter()
            .position(|seg| seg.s <= fx.t + 1e-6 && fx.t < seg.e)
        else {
            continue;
        };
        let scene = scenes[at];
        let row = crate::cut_cam::scene_row(scene);
        fx.cam = row;
        let ends_with_scene = fx.t + fx.dur >= scene.e - 0.05;
        let carries_on = scenes.get(at + 1).is_some_and(|next| {
            (next.s - scene.e).abs() < 1e-6 && crate::cut_cam::scene_row(next) == row
        });
        if ends_with_scene && !carries_on {
            fx.tout = 0.0;
        }
    }
}

/// Words of a transcript line the brief quotes: a sentence's start places a zoom, and whole lines overran the budget.
pub const NOTE_WORDS: usize = 10;

fn opening_words(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() <= NOTE_WORDS {
        return words.join(" ");
    }
    format!("{} \u{2026}", words[..NOTE_WORDS].join(" "))
}

pub const MAX_PROPOSED_EFFECTS: usize = 1000;

pub fn counts_against_effect_cap(kind: crate::cut::EffectKind) -> usize {
    if crate::cut_suggest::is_speed_effect(kind) {
        0
    } else {
        1
    }
}

pub fn proposed_effect_count(fx: &[crate::cut::Fx]) -> usize {
    fx.iter()
        .map(|effect| match effect.effect_kind() {
            Some(kind) => counts_against_effect_cap(kind),
            None => 1,
        })
        .sum()
}

#[derive(Debug, Clone, PartialEq)]
pub struct CapVerdict {
    pub allowed: bool,
    pub reason: String,
}

/// §6's density ceiling on one proposed list; `reason` is the log's sentence when it is refused.
pub fn effect_cap_allows_reply(fx: &[crate::cut::Fx]) -> CapVerdict {
    let count = proposed_effect_count(fx);
    if effect_cap_allows(count) {
        return CapVerdict {
            allowed: true,
            reason: String::new(),
        };
    }
    CapVerdict {
        allowed: false,
        reason: format!(
            "the reply proposes {count} effects, over P.machine.maxProposedEffects ({MAX_PROPOSED_EFFECTS})"
        ),
    }
}

pub fn effect_cap_allows(count: usize) -> bool {
    count <= MAX_PROPOSED_EFFECTS
}

pub fn no_answer() -> String {
    "!!! effects: no usable answer -- the cut stands without them".to_string()
}

pub fn placed(count: usize) -> String {
    format!(">>> effects: {count} decoration(s)")
}

pub fn rejected(problem: &str) -> String {
    format!(">>> effects rejected: {problem}")
}

pub const DENSITY_GUIDE: &str = "three or four across five minutes of finished video";

/// The guide's band: decorations per [`FIVE_MINUTES_SECONDS`] of finished video.
pub const DENSITY_PER_FIVE_MINUTES: (u32, u32) = (3, 4);

pub const FIVE_MINUTES_SECONDS: f64 = 300.0;

/// The guide scaled to an edit this long: 300 s → `(3, 4)`, 600 s → `(6, 8)`, 60 s → `(1, 1)`.
pub fn expected_decorations(finished_seconds: f64) -> (u32, u32) {
    if finished_seconds <= 0.0 {
        return (0, 0);
    }
    let scale = finished_seconds / FIVE_MINUTES_SECONDS;
    let low = (DENSITY_PER_FIVE_MINUTES.0 as f64 * scale).floor() as u32;
    let high = (DENSITY_PER_FIVE_MINUTES.1 as f64 * scale).ceil() as u32;
    (low.max(1), high.max(low.max(1)))
}

pub fn above_density_guide(count: usize, finished_seconds: f64) -> bool {
    count > expected_decorations(finished_seconds).1 as usize
}
