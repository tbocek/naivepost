//! F3.13 Audio shift by hand — `spec/06-effects.md` F3.13: a camera's sound and picture brought into step.
//!
//! The rule half: which camera a press takes, which stretch of that camera one effect covers, which of several wins,
//! what it moves (the picture by default, 2026-11-20, or the sound), and the record the form writes. The page half is
//! [`crate::ui::cut_audio_shift_hand`]; the players read [`player_at`], the render [`steps_for_piece`],
//! [`lead_for_piece`] and [`split_at_leads`].

use crate::cut::{Cut, Fx, Seg};
use crate::cut_cam;
use crate::ms_stepper;
use crate::tools;

/// The kind as `cut.json` spells it.
pub const KIND: &str = "audioshift";

/// F3.13 (`bounded to ±5 s`): `// effects.audioShiftMaxMs` — the furthest the stepper moves a sound either way,
/// in milliseconds. A camera whose sound is seconds off is not lagging, it is out of sync: that is Prepare's
/// sync job, not an effect's.
pub const MAX_MS: i64 = 5000;

/// F3.13: `// effects.audioShiftMarkSeconds` — an audio shift is a point in time; this is the record's length, kept
/// short so the lane draws it as its kind's icon at that point.
pub const MARK_SECONDS: f64 = 1.0;

/// F3.13 S1: no scene to take a camera from.
pub const NO_SCENE: &str =
    "click a scene or put the line on one first \u{2014} an audio shift takes its \
                            camera from that scene";

/// F3.13 S3: the stepper's tooltip.
pub const SHIFT_HELP: &str =
    "how far this camera's sound is off its picture: + the sound later than the picture, \
                              \u{2212} earlier, 0 as filmed \u{2014} a shift placed after another one on this camera \
                              takes over from its start, so 0 ends the one before. Shown in ms under 0.1 s, else in \
                              seconds";

/// F3.13 S3: the start field's tooltip.
pub const START_HELP: &str =
    "where the effect starts (mm:ss.s on the session clock). For one scene: the scene \
                              this lies in, or the next one shown from this camera";

/// F3.13 S3: the reach, one choice of three, as the record spells it and the form's buttons name it, left to right.
/// Each starts at the marker `t`, on the effect's camera: from it to the end of the video, the whole scene of that
/// camera it lies in (or the next one), or from it to that scene's end (2026-11-19: the person replaced the four
/// counted-scene choices with these three).
pub const REACHES: [(&str, &str); 3] = [
    (REACH_ON, "From here on"),
    (REACH_SCENE, "This scene"),
    (REACH_REST, "Rest of this scene"),
];
/// F3.13 S3 (2026-11-20): what a shift moves, as the record spells it (`Fx::moves`) and the form's buttons name it.
/// The picture is the default: the camera's sound stays on the session clock, in step with every other camera's,
/// so a cut to or from it does not make the sound jump (the person's report on the first build, which moved the
/// sound: "the audio jumps by 1 sec").
pub const MOVES: [(&str, &str); 2] = [(MOVES_PICTURE, "The picture"), (MOVES_SOUND, "The sound")];
pub const MOVES_PICTURE: &str = "";
pub const MOVES_SOUND: &str = "sound";

/// A `moves` as a record may spell it: `"sound"`, else the picture.
pub fn moves_of(spelled: &str) -> &'static str {
    if spelled == MOVES_SOUND {
        MOVES_SOUND
    } else {
        MOVES_PICTURE
    }
}

/// The widget-name word of a `moves` choice.
pub fn moves_id(spelled: &str) -> &'static str {
    if moves_of(spelled) == MOVES_SOUND {
        "sound"
    } else {
        "picture"
    }
}

/// F3.13 S3: the tooltip of a `moves` choice.
pub fn moves_help(spelled: &str) -> &'static str {
    if moves_of(spelled) == MOVES_SOUND {
        "the camera's sound is moved against its picture: it jumps by the shift where the video cuts to or from \
         this camera"
    } else {
        "the camera's picture is moved against its sound: the sound stays in step with the other cameras, and the \
         picture is read the shift further on in its file"
    }
}

pub const REACH_ON: &str = "on";
pub const REACH_SCENE: &str = "scene";
pub const REACH_REST: &str = "rest";

/// A reach as a record may spell it, read as one of the three: the older `"all"`, `"start"` and `"end"` are From
/// here on, the older one-scene `""` is This scene; anything else unknown is From here on.
pub fn reach_of(spelled: &str) -> &'static str {
    match spelled {
        "" | REACH_SCENE => REACH_SCENE,
        REACH_REST => REACH_REST,
        _ => REACH_ON,
    }
}

/// F3.13: an older record's reach rewritten in the new spelling, so only those are ever written (cut::Fx::migrate).
pub fn migrate(fx: &mut Fx) {
    if is_shift(fx) {
        fx.reach = reach_of(&fx.reach).to_string();
    }
}

/// F3.13 S3: a reach button's tooltip.
pub fn reach_help(reach: &str, cam: i32) -> String {
    let camera = camera_name(cam);
    match reach_of(reach) {
        REACH_ON => format!("every second of {camera} from the start on, to the end of the video"),
        REACH_SCENE => format!("the whole scene of {camera} the start lies in (or the next one), from its first second to its last"),
        _ => format!("from the start to the end of the scene of {camera} it lies in (or the next one)"),
    }
}

/// The reach as the lane's caption and the badge's tooltip say it, after the signed shift.
pub fn reach_words(reach: &str) -> &'static str {
    match reach_of(reach) {
        REACH_ON => "from here on",
        REACH_SCENE => "this scene",
        _ => "rest of this scene",
    }
}

/// The camera a row number names in a sentence, counting from one.
pub fn camera_name(cam: i32) -> String {
    format!("camera {}", cam + 1)
}

/// F3.13 S3 (`Form "Audio shift, camera N"`).
pub fn form_title(cam: i32) -> String {
    format!("Audio shift, {}", camera_name(cam))
}

/// The start as the form shows it: `mm:ss.s`.
pub fn clock(t: f64) -> String {
    let tenths = (t.max(0.0) * 10.0).round() as u64;
    format!(
        "{:02}:{:02}.{}",
        tenths / 600,
        (tenths / 10) % 60,
        tenths % 10
    )
}

/// Is this record an audio shift?
pub fn is_shift(fx: &Fx) -> bool {
    fx.kind == KIND
}

fn footage(seg: &Seg) -> bool {
    seg.ins.is_empty()
}

// --- S1: the camera ------------------------------------------------------------------------------------------

/// F3.13 S1: the scene a press takes its camera from — the held scene, else the one under the marked
/// stretch's start, else the one under the line. `None` refuses.
pub fn pressed_scene(
    cut: &Cut,
    held: Option<&Seg>,
    band_start: Option<f64>,
    line: Option<f64>,
) -> Option<usize> {
    if held.is_some() {
        if let Some(index) = cut_cam::held_or_line_scene(cut, None, held) {
            return Some(index);
        }
    }
    band_start
        .and_then(|at| cut_cam::held_or_line_scene(cut, Some(at), None))
        .or_else(|| line.and_then(|at| cut_cam::held_or_line_scene(cut, Some(at), None)))
}

/// F3.13 S1/S2: the record a press opens the form with — that scene's camera, at that scene's first second, From
/// here on, no shift yet: a camera whose picture lags its sound lags it from there on.
pub fn initial(cut: &Cut, scene: usize, at: Option<f64>) -> Option<Fx> {
    let seg = cut.segs.get(scene)?;
    // The marker stands where the person is: the marked stretch's start or the line, when it lies in that scene;
    // else the scene's first second (a held scene carries no moment of its own).
    let t = at.filter(|at| seg.s <= *at && *at < seg.e).unwrap_or(seg.s);
    Some(Fx {
        kind: KIND.into(),
        t,
        dur: MARK_SECONDS,
        cam: cut_cam::scene_row(seg),
        reach: REACH_ON.into(),
        ..Default::default()
    })
}

// --- what a shift covers ---------------------------------------------------------------------------------------

/// F3.13 (`This scene`, `Rest of this scene`): the scene a shift at `t` belongs to on camera `cam` — the footage
/// scene shown from that camera that `t` lies in, else the next one shown from it that starts after `t`.
pub fn target_scene(segs: &[Seg], cam: i32, t: f64) -> Option<usize> {
    let of_cam = || {
        segs.iter()
            .enumerate()
            .filter(move |(_, seg)| footage(seg) && cut_cam::scene_row(seg) == cam)
    };
    of_cam()
        .find(|(_, seg)| seg.s <= t && t < seg.e)
        .or_else(|| {
            of_cam()
                .filter(|(_, seg)| seg.s >= t)
                .min_by(|a, b| a.1.s.total_cmp(&b.1.s))
        })
        .map(|(index, _)| index)
}

/// F3.13: the stretch of session seconds `[from, to)` a shift covers on its camera: From here on `[t, ∞)`, This
/// scene the whole scene at `t` (or the next one of the camera), Rest of this scene `[t, that scene's end)`. `None`
/// when it is not a shift, or a scene reach finds no scene.
pub fn stretch(fx: &Fx, segs: &[Seg]) -> Option<(f64, f64)> {
    if !is_shift(fx) {
        return None;
    }
    let reach = reach_of(&fx.reach);
    if reach == REACH_ON {
        return Some((fx.t, f64::INFINITY));
    }
    let seg = &segs[target_scene(segs, fx.cam, fx.t)?];
    Some(if reach == REACH_SCENE {
        (seg.s, seg.e)
    } else {
        (fx.t, seg.e)
    })
}

/// Is stretch `a` shorter than `b`? Two open-ended stretches: the one starting later.
fn shorter(a: (f64, f64), b: (f64, f64)) -> std::cmp::Ordering {
    match (a.1.is_finite(), b.1.is_finite()) {
        (true, true) => (a.1 - a.0).total_cmp(&(b.1 - b.0)),
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        (false, false) => b.0.total_cmp(&a.0),
    }
}

/// F3.13 (`which one wins`): the shift heard at session second `at` on camera `cam` — of the shifts on that camera
/// whose stretch covers `at`, the one with the SHORTEST stretch, and of equals the later record in the list (the last
/// placed). `None` where none covers it.
pub fn winner_at<'a>(segs: &[Seg], fx: &'a [Fx], cam: i32, at: f64) -> Option<&'a Fx> {
    fx.iter()
        .enumerate()
        .filter(|(_, one)| is_shift(one) && one.cam == cam)
        .filter_map(|(index, one)| Some((index, one, stretch(one, segs)?)))
        .filter(|(_, _, (from, to))| *from <= at && at < *to)
        .min_by(|(ia, _, a), (ib, _, b)| shorter(*a, *b).then(ib.cmp(ia)))
        .map(|(_, one, _)| one)
}

/// F3.13 (preview and render): the delay of camera `cam`'s sound behind its picture at session second `at`; 0 where
/// no shift covers it.
pub fn delay_at(segs: &[Seg], fx: &[Fx], cam: i32, at: f64) -> f64 {
    winner_at(segs, fx, cam, at).map_or(0.0, |fx| fx.delay)
}

/// F3.13 (2026-11-20): how far camera `cam`'s picture is read ahead of the session clock at `at` — the delay of a
/// winning shift that moves the picture, else 0.
pub fn lead_at(segs: &[Seg], fx: &[Fx], cam: i32, at: f64) -> f64 {
    winner_at(segs, fx, cam, at)
        .filter(|one| moves_of(&one.moves) == MOVES_PICTURE)
        .map_or(0.0, |one| one.delay)
}

/// F3.13: what the shift at session second `at` on camera `cam` asks of a player, `(lead, delay)`: the picture read
/// `lead` seconds further into its file than the session clock says, its sound `delay` seconds behind the picture.
/// A shift that moves the picture answers `(d, d)` — the sound lands back on the session clock; one that moves the
/// sound `(0, d)`; none `(0, 0)`. Every player (Cut's, Narrate's) and the render read this one answer.
pub fn player_at(segs: &[Seg], fx: &[Fx], cam: i32, at: f64) -> (f64, f64) {
    (lead_at(segs, fx, cam, at), delay_at(segs, fx, cam, at))
}

/// F3.13 (render): where the delay of camera `cam` changes inside `[from, to)`, as `(second, delay)` steps: the first
/// at `from`, each running to the next step or to `to`; neighbours of one delay are one step. Empty when no shift
/// touches the stretch, so a clip without a shift is rendered as before.
pub fn steps(segs: &[Seg], fx: &[Fx], cam: i32, from: f64, to: f64) -> Vec<(f64, f64)> {
    let mut cuts: Vec<f64> = vec![from];
    for one in fx.iter().filter(|one| is_shift(one) && one.cam == cam) {
        if let Some((a, b)) = stretch(one, segs) {
            cuts.extend([a, b].into_iter().filter(|at| *at > from && *at < to));
        }
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let mut out: Vec<(f64, f64)> = Vec::new();
    for at in cuts {
        let delay = delay_at(segs, fx, cam, at);
        if out
            .last()
            .is_none_or(|(_, was)| (*was - delay).abs() > 1e-9)
        {
            out.push((at, delay));
        }
    }
    if out.iter().all(|(_, delay)| delay.abs() < 1e-9) {
        return Vec::new();
    }
    out
}

/// F3.13 (render, 2026-11-20): the render's piece list cut where a shift that moves the picture starts or ends inside
/// a piece, so one clip reads its picture at one lead ([`lead_for_piece`]): the picture skips or repeats the shift
/// there, as a cut does. Pieces no picture shift touches are left whole.
pub fn split_at_leads(segs: &[Seg], fx: &[Fx], pieces: Vec<Seg>) -> Vec<Seg> {
    let mut out = Vec::with_capacity(pieces.len());
    for piece in pieces {
        if !footage(&piece) {
            out.push(piece);
            continue;
        }
        let cam = cut_cam::scene_row(&piece);
        let mut cuts: Vec<f64> = Vec::new();
        for one in fx
            .iter()
            .filter(|one| is_shift(one) && one.cam == cam && moves_of(&one.moves) == MOVES_PICTURE)
        {
            if let Some((a, b)) = stretch(one, segs) {
                cuts.extend(
                    [a, b]
                        .into_iter()
                        .filter(|at| *at > piece.s + 1e-6 && *at < piece.e - 1e-6),
                );
            }
        }
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        let mut from = piece.s;
        for at in cuts {
            if (lead_at(segs, fx, cam, at) - lead_at(segs, fx, cam, from)).abs() < 1e-9 {
                continue;
            }
            out.push(Seg {
                s: from,
                e: at,
                ..piece.clone()
            });
            from = at;
        }
        out.push(Seg { s: from, ..piece });
    }
    out
}

/// F3.13 (render, 2026-11-20): how far one clip of the render's list reads its picture ahead of the session clock —
/// the lead at its first second ([`split_at_leads`] made it one lead throughout); 0 for an insert.
pub fn lead_for_piece(segs: &[Seg], fx: &[Fx], piece: &Seg) -> f64 {
    if !footage(piece) {
        return 0.0;
    }
    lead_at(segs, fx, cut_cam::scene_row(piece), piece.s)
}

/// F3.13 (render): the steps of one clip of the render's list (a speed effect may have split it out of a scene), on
/// the clip's own seconds counted from its first: the cut before the split (`segs`) decides which scene a shift
/// belongs to. An insert has no camera sound to move.
pub fn steps_for_piece(segs: &[Seg], fx: &[Fx], piece: &Seg) -> Vec<(f64, f64)> {
    if !footage(piece) {
        return Vec::new();
    }
    let cam = cut_cam::scene_row(piece);
    steps(segs, fx, cam, piece.s, piece.e)
        .into_iter()
        .map(|(at, delay)| (at - piece.s, delay))
        .collect()
}

// --- S3/S4: the form ---------------------------------------------------------------------------------------------

/// F3.13 S3: what the form holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub t: f64,
    pub cam: i32,
    /// The stepper's value, whole milliseconds.
    pub delay_ms: i64,
    pub reach: String,
    /// What is moved: [`MOVES_PICTURE`] or [`MOVES_SOUND`].
    pub moves: String,
}

impl Form {
    pub fn of(fx: &Fx) -> Form {
        Form {
            t: fx.t,
            cam: fx.cam,
            delay_ms: (fx.delay * 1000.0).round() as i64,
            reach: reach_of(&fx.reach).to_string(),
            moves: moves_of(&fx.moves).to_string(),
        }
    }
}

/// F3.13 S4: the record the form writes, or the refusal: a point at the form's start, on its camera, with its
/// reach. Drawn on the lane as its kind's icon at that point, as every effect too short for a bar is.
///
/// A shift of nought is placed (2026-11-20, the person: "I want to set a new time, and cancel the other one, so 0 is
/// valid here"): it takes over from its start as any later shift on the camera does ([`winner_at`]), so the camera
/// plays as filmed from there; before, 0 was refused and the person typed +0.001 s to end a shift.
pub fn apply(form: &Form, segs: &[Seg]) -> Result<Fx, String> {
    let delay_ms = ms_stepper::clamp(form.delay_ms, -MAX_MS, MAX_MS);
    let t = form.t.max(0.0);
    if !segs
        .iter()
        .any(|seg| footage(seg) && cut_cam::scene_row(seg) == form.cam)
    {
        return Err(format!(
            "no scene is shown from {} \u{2014} nothing to shift",
            camera_name(form.cam)
        ));
    }
    let reach = reach_of(&form.reach);
    if reach != REACH_ON && target_scene(segs, form.cam, t).is_none() {
        return Err(format!(
            "no scene shown from {} lies at or after {} \u{2014} move the start onto one",
            camera_name(form.cam),
            clock(t)
        ));
    }
    Ok(Fx {
        kind: KIND.into(),
        t,
        dur: MARK_SECONDS,
        cam: form.cam,
        delay: delay_ms as f64 / 1000.0,
        reach: reach.to_string(),
        moves: moves_of(&form.moves).to_string(),
        ..Default::default()
    })
}

/// The shift as the lane and the sentences show it, signed: "+120ms", "-0.25s".
pub fn shift_label(fx: &Fx) -> String {
    let ms = (fx.delay * 1000.0).round() as i64;
    let shown = ms_stepper::format_ms(ms);
    if ms > 0 {
        format!("+{shown}")
    } else {
        shown
    }
}

/// F3.13: the caption the badge's tooltip and the lane say — the signed shift and how far it reaches:
/// "+5s from here on".
pub fn caption(fx: &Fx) -> String {
    format!("{} {}", shift_label(fx), reach_words(&fx.reach))
}

/// F3.13 S4: what the page says when an answer lands.
pub fn placed_status(fx: &Fx) -> String {
    let ms = (fx.delay * 1000.0).round() as i64;
    let how = if ms > 0 { "later" } else { "earlier" };
    let at = tools::mm_ss(fx.t);
    let reach = match reach_of(&fx.reach) {
        REACH_ON => format!("from {at} on"),
        REACH_SCENE => format!("in the scene at {at}"),
        _ => format!("from {at} to the end of its scene"),
    };
    let amount = ms_stepper::format_ms(ms.abs());
    if ms == 0 {
        return format!(
            "{} plays as filmed {reach} \u{2014} a shift before it on this camera ends there \u{2014} \u{21b6} Undo \
             takes it back",
            camera_name(fx.cam),
        );
    }
    if moves_of(&fx.moves) == MOVES_SOUND {
        format!(
            "the sound of {} plays {amount} {how} than its picture {reach} \u{2014} \u{21b6} Undo takes it back",
            camera_name(fx.cam),
        )
    } else {
        // The same relation, said from the picture's side: a sound later than its picture is a picture earlier.
        let shown = if ms > 0 { "earlier" } else { "later" };
        format!(
            "the picture of {} shows {amount} {shown} than its sound {reach}, the sound in step with the other \
             cameras \u{2014} \u{21b6} Undo takes it back",
            camera_name(fx.cam),
        )
    }
}
