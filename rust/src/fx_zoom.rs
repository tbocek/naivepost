//! F3.1 Zoom by hand (`spec/06-effects.md`): ⊕ Zoom arms a drag, a box drawn on the preview becomes a zoom at the
//! red line, the form settles seconds and ending; plus the camera path. The widget layer only forwards presses.

use crate::cut::{Cut, EffectKind, Fx};
use crate::fx_record;
use crate::tools;

pub const NO_LINE: &str = "click a track first \u{2014} the effect needs a moment to happen at";

#[derive(Debug, Clone, PartialEq)]
pub enum Press {
    Armed,
    Disarmed,
    Refused(&'static str),
}

/// A toggle (§A.1): arming an arm already out takes it back.
pub fn arm(line: Option<f64>, already_armed: bool) -> Press {
    let Some(_) = line else {
        return Press::Refused(NO_LINE);
    };
    if already_armed {
        return Press::Disarmed;
    }
    Press::Armed
}

/// Promises "the box keeps the cut's shape", which S2 refuses (a free rectangle): the quoted UI string stays whole,
/// the behaviour follows S2 ([`free_rectangle`]). Neither half should be "fixed" to match the other.
pub const ARM_WORDS: &str = "Drag a box on the video: the picture zooms there and comes back out on its own, \
                             or stays on it \u{2014} the form that opens is where that is said. The box keeps \
                             the cut's shape; let go near the full width or height to snap to it. ";

/// The seconds are [`DEFAULT_SECONDS`]; the red line is named, not printed (§A.1).
pub fn arm_tail(marked: Option<(f64, f64)>) -> String {
    match marked {
        None => format!(
            "It starts at the red line and runs {} s; the form that opens says how long.",
            DEFAULT_SECONDS as i64
        ),
        Some((from, to)) => format!(
            concat!(
                "It covers the marked stretch \u{2014} {} \u{2013} {}, {:.1} s \u{2014} ",
                "which the form that opens can change."
            ),
            tools::mm_ss(from),
            tools::mm_ss(to),
            to - from
        ),
    }
}

/// `effects.dragMinPx`: below this a press is a click.
pub const DRAG_MIN_PX: f64 = 12.0;

/// Both axes must clear [`DRAG_MIN_PX`]: a 200 × 4 px swipe is a flick.
pub fn drag_counts(width_px: f64, height_px: f64) -> bool {
    width_px >= DRAG_MIN_PX && height_px >= DRAG_MIN_PX
}

/// Moving a drawn box (§F3.4 S5): either axis clearing [`DRAG_MIN_PX`] counts.
pub fn travel_one_axis(dx_px: f64, dy_px: f64) -> bool {
    dx_px >= DRAG_MIN_PX || dy_px >= DRAG_MIN_PX
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Either direction, no aspect lock or snap (see [`ARM_WORDS`]).
pub fn free_rectangle(from: (f64, f64), to: (f64, f64)) -> Option<Rect> {
    let (x0, y0) = (from.0.min(to.0), from.1.min(to.1));
    let (w, h) = ((from.0 - to.0).abs(), (from.1 - to.1).abs());
    if !drag_counts(w, h) {
        return None;
    }
    Some(Rect { x: x0, y: y0, w, h })
}

/// §06#1's fractions of the source frame; `hf` may exceed 1 (the render pads black).
pub fn to_fractions(rect: Rect, source_w: f64, source_h: f64) -> (f64, f64, f64) {
    let (cx, cy) = (
        (rect.x + rect.w / 2.0) / source_w,
        (rect.y + rect.h / 2.0) / source_h,
    );
    (cx, cy, rect.h / source_h)
}

/// `effects.rectHfMin` (§A.1, no §10 row): the smallest region worth a zoom.
pub const HF_MIN: f64 = 0.02;

pub const HF_MAX: f64 = 12.0;

/// `effects.rectCentreMin`/`Max`: how far off-frame a zoom may point.
pub const CENTRE_MIN: f64 = -2.0;

pub const CENTRE_MAX: f64 = 3.0;

/// §A.1's clamp, on the way in; only the three stored numbers are clamped.
pub fn clamp_rect(hf: f64, cx: f64, cy: f64) -> (f64, f64, f64) {
    (
        hf.clamp(HF_MIN, HF_MAX),
        cx.clamp(CENTRE_MIN, CENTRE_MAX),
        cy.clamp(CENTRE_MIN, CENTRE_MAX),
    )
}

/// A box drawn, moved or sized on the preview stays inside the picture; [`clamp_rect`] remains the reader's clamp
/// for hand-edited files that may hang off the source.
pub fn keep_inside(hf: f64, cx: f64, cy: f64) -> (f64, f64, f64) {
    let hf = hf.clamp(HF_MIN, 1.0);
    let half = hf / 2.0;
    (hf, cx.clamp(half, 1.0 - half), cy.clamp(half, 1.0 - half))
}

/// `P.policy.effectDefaultFades` at zoom's value.
pub const GLIDE_SECONDS: f64 = 1.0;

/// `P.policy.effectDefaultSeconds` at zoom's value.
pub const DEFAULT_SECONDS: f64 = 3.0;

/// Empty is the source's own shape; not [`crate::cut_screen::ASPECT_DEFAULT`], which only the readout prints.
pub fn aspect_is_set(cut: &Cut) -> bool {
    !cut.aspect.is_empty()
}

/// By the typed kind, so a stale `stay` on a text does not count.
pub fn a_staying_zoom_exists(fx: &[Fx]) -> bool {
    fx.iter()
        .any(|effect| effect.effect_kind() == Some(EffectKind::Zoom) && effect.stay)
}

/// The first zoom into a shaped video reframes it; later ones are passing close-ups.
pub fn stays_by_default(aspect_set: bool, staying_exists: bool) -> bool {
    aspect_set && !staying_exists
}

/// One wording for both doors that refuse a box under the floor.
pub fn too_small() -> String {
    format!("too small to zoom \u{2014} a box has to be at least {DRAG_MIN_PX:.0} px")
}

pub fn fades(stay: bool) -> (f64, f64) {
    if stay {
        return (0.0, 0.0);
    }
    (GLIDE_SECONDS, GLIDE_SECONDS)
}

pub fn place(marked: Option<(f64, f64)>, line: f64) -> (f64, f64) {
    match marked {
        Some((from, to)) => (from, to - from),
        None => (line, DEFAULT_SECONDS),
    }
}

/// `row` is the one it was drawn on (§06#1's `cam`); `ease` only for a zoom that glides, `wf` stays `None`.
pub fn new_zoom(centre: (f64, f64, f64), at: f64, dur: f64, stay: bool, row: usize) -> Fx {
    let (hf, cx, cy) = clamp_rect(centre.2, centre.0, centre.1);
    let (trans, tout) = fades(stay);
    Fx {
        kind: "zoom".into(),
        t: at,
        dur,
        trans,
        tout,
        stay,
        cx: Some(cx),
        cy: Some(cy),
        hf: Some(hf),
        cam: row as i32,
        // No glide, no `ease` key, so the file stays byte-identical.
        ease: if trans + tout > 0.0 {
            EASE_IN_OUT.to_string()
        } else {
            String::new()
        },
        ..Default::default()
    }
}

pub fn form_title(t: f64) -> String {
    format!("Zoom at {}", tools::mm_ss(t))
}

pub const FORM_FIELDS: [&str; 5] = [
    "Length (s)",
    "At the end",
    "Fade in (s)",
    "Fade out (s)",
    "Curve",
];

pub const PULL_BACK: &str = "Pull back";
pub const STAY_ON_IT: &str = "Stay on it";

pub fn end_choices(stay: bool) -> [&'static str; 2] {
    if stay {
        [STAY_ON_IT, PULL_BACK]
    } else {
        [PULL_BACK, STAY_ON_IT]
    }
}

/// The greying and its reason ([`NO_WAY_BACK`]) are one rule.
pub fn fade_out_greyed(stay: bool) -> bool {
    stay
}

pub const NO_WAY_BACK: &str = "A camera that stays has no way back, so no fade out.";

/// A staying zoom has no glide in either, so its Fade in is greyed with this reason.
pub const NO_GLIDE_IN: &str = "A camera that stays is on its frame at once, so no fade in.";

pub const CURVE_CHOICES: [&str; 1] = ["Linear"];

/// Eased first, a new zoom's default: a constant-speed glide starts at full speed and stops dead.
pub const ZOOM_CURVES: [&str; 2] = ["Ease in-out", "Linear"];

pub const EASE_IN_OUT: &str = "inout";

/// "Linear" stores no `ease` key (§06#1); a newer build's name is kept untouched.
pub fn curve_stored(name: &str) -> &str {
    if name == CURVE_CHOICES[0] {
        return fx_record::LINEAR_EASE;
    }
    if name == ZOOM_CURVES[0] {
        return EASE_IN_OUT;
    }
    name
}

pub fn curve_shown(stored: &str) -> &'static str {
    if stored == EASE_IN_OUT || stored == ZOOM_CURVES[0] {
        ZOOM_CURVES[0]
    } else {
        ZOOM_CURVES[1]
    }
}

/// Linear as it goes; Ease in-out is smoothstep (no speed at either end).
pub fn eased(share: f64, ease: &str) -> f64 {
    let share = share.clamp(0.0, 1.0);
    if ease == EASE_IN_OUT {
        share * share * (3.0 - 2.0 * share)
    } else {
        share
    }
}

// Field help, verbatim from spec/inventory/effects.md §A.1.
pub const LENGTH_HELP: &str = "how long the camera move lasts altogether, fades included";
pub const PULL_BACK_HELP: &str =
    "A passing close-up: the picture closes in, holds for its seconds and opens back \
                                  out on its own, leaving the rest of the video framed as it was.";
pub const STAY_ON_IT_HELP: &str = "A reframing: from here on the finished video shows this region. This is how a \
                                   vertical short is made out of widescreen footage \u{2014} say where the action \
                                   is, and say it again when it moves.";
pub const FADE_IN_HELP: &str = concat!(
    "how long the camera takes to arrive: 0 cuts straight to the region, ",
    "1 glides over a second"
);
pub const FADE_OUT_HELP: &str =
    "how long it takes to come back off the region again: 0 cuts straight back";
pub const CURVE_HELP: &str =
    "the shape both fades travel in. Ease in-out starts gently, is quickest in the middle and settles; Linear goes at one speed";

/// Every §S3 default rather than a blank sheet; the box arrives in picture pixels and leaves as source fractions.
/// `marked` is `None` from the UI (no marking seam yet).
pub fn form_from_drag(
    box_: Rect,
    source_w: f64,
    source_h: f64,
    at: f64,
    marked: Option<(f64, f64)>,
    fx: &[Fx],
    aspect_set: bool,
    row: usize,
) -> Form {
    let (_line, dur) = place(marked, at);
    let stay = stays_by_default(aspect_set, a_staying_zoom_exists(fx));
    let (trans, tout) = fades(stay);
    let (cx, cy, hf) = to_fractions(box_, source_w, source_h);
    let (hf, cx, cy) = keep_inside(hf, cx, cy);
    Form {
        at,
        dur,
        stay,
        trans,
        tout,
        curve: ZOOM_CURVES[0].to_string(),
        cx,
        cy,
        hf,
        row,
    }
}

/// `effects.zoomFloorSeconds`: §06 §6's form floor.
pub const MIN_SECONDS: f64 = 0.4;

#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub at: f64,
    pub dur: f64,
    pub stay: bool,
    pub trans: f64,
    pub tout: f64,
    pub curve: String,
    pub cx: f64,
    pub cy: f64,
    pub hf: f64,
    pub row: usize,
}

/// Refuses below [`MIN_SECONDS`]; staying means no glides, and a fade overrun is shared in proportion (`clampFades`).
pub fn apply(form: &Form) -> Result<Fx, String> {
    if form.dur < MIN_SECONDS {
        return Err(format!(
            "a camera move of {:.2} s is shorter than the shortest one this form takes ({MIN_SECONDS} s)",
            form.dur
        ));
    }
    let mut effect = new_zoom(
        (form.cx, form.cy, form.hf),
        form.at,
        form.dur,
        form.stay,
        form.row,
    );
    if !form.stay {
        let trans = form.trans.max(0.0);
        let tout = form.tout.max(0.0);
        let sum = trans + tout;
        let (trans, tout) = if sum > form.dur && sum > 0.0 {
            let share = form.dur / sum;
            (trans * share, tout * share)
        } else {
            (trans, tout)
        };
        effect.trans = trans;
        effect.tout = tout;
    }
    effect.ease = curve_stored(&form.curve).to_string();
    Ok(effect)
}

/// The status line's subject, distinct from the lane bar's `X.Xs` and [`zoom_plate`].
pub fn label(t: f64) -> String {
    format!("zoom at {}", tools::mm_ss(t))
}

pub fn placed_status(t: f64, stay: bool) -> String {
    let name = label(t);
    if stay {
        return format!(
            "{name} \u{2014} the video shows this region from here on; \u{21b6} Undo takes it back"
        );
    }
    format!("{name} \u{2014} \u{21b6} Undo takes it back")
}

pub fn re_frame_status(t: f64) -> String {
    format!(
        "{} re-framed \u{2014} \u{21b6} Undo takes it back",
        label(t)
    )
}

/// As `spec/img/06-zoom.png` shows it: "zoom at 1:21 for 3.0s (1.0s in, 1.0s out)".
pub fn zoom_plate(t: f64, dur: f64, trans: f64, tout: f64) -> String {
    format!(
        "{} for {:.1}s ({:.1}s in, {:.1}s out)",
        label(t),
        dur,
        trans,
        tout
    )
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PressPreview {
    TakesZoom(usize),
    DrawsNew,
}

/// Nothing armed or held, paused, camera settled, else the press reaches for the playhead; `None` box draws a new one.
pub fn preview_press(
    nothing_armed_or_held: bool,
    paused: bool,
    camera_settled: bool,
    box_under_pointer: Option<usize>,
) -> Option<PressPreview> {
    if !(nothing_armed_or_held && paused && camera_settled) {
        return None;
    }
    Some(match box_under_pointer {
        Some(index) => PressPreview::TakesZoom(index),
        None => PressPreview::DrawsNew,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub cx: f64,
    pub cy: f64,
    pub hf: f64,
}

/// The centred full-fill frame; every glide starts here unless a staying zoom replaced it.
pub const SETTLED: Camera = Camera {
    cx: 0.5,
    cy: 0.5,
    hf: 1.0,
};

fn zooms_in_order(fx: &[Fx]) -> Vec<&Fx> {
    let mut zooms: Vec<&Fx> = fx
        .iter()
        .filter(|effect| effect.effect_kind() == Some(EffectKind::Zoom))
        .collect();
    zooms.sort_by(|a, b| a.t.total_cmp(&b.t));
    zooms
}

/// §A.1's walk from [`SETTLED`]: each zoom glides in across `trans`, holds, glides back across `tout` unless it stays
/// (then it is the settled frame). An arrival wins any overlap, then the last zoom covering `t`, then settled.
pub fn camera_at(fx: &[Fx], t: f64) -> Camera {
    let zooms = zooms_in_order(fx);
    let start_of = |index: usize| -> Camera {
        let mut frame = SETTLED;
        for effect in zooms[..index].iter().filter(|z| z.stay) {
            frame = rect_of(effect);
        }
        frame
    };

    let arrival = (0..zooms.len())
        .filter(|&i| {
            let effect = zooms[i];
            effect.trans > 0.0 && t >= effect.t && t < effect.t + effect.trans
        })
        .min_by(|a, b| zooms[*a].t.total_cmp(&zooms[*b].t));
    if let Some(index) = arrival {
        let effect = *zooms
            .get(index)
            .expect("the filter just took it from this list");
        let share = (t - effect.t) / effect.trans;
        return mix(start_of(index), rect_of(effect), share, &effect.ease);
    }

    let covering = (0..zooms.len())
        .filter(|&i| {
            let (from, to) = zooms[i].spans();
            t >= from && t < to
        })
        .max_by(|a, b| zooms[*a].t.total_cmp(&zooms[*b].t));

    match covering {
        Some(index) => {
            let effect = *zooms
                .get(index)
                .expect("the filter just took it from this list");
            // A staying camera has no way back, so its fade-out is nought and this never runs for it.
            if !effect.stay && effect.tout > 0.0 && t > effect.spans().1 - effect.tout {
                // The share of the way back, from the region to the frame before it.
                let share = (t - (effect.spans().1 - effect.tout)) / effect.tout;
                return mix(rect_of(effect), start_of(index), share, &effect.ease);
            }
            rect_of(effect)
        }
        None => {
            let mut frame = SETTLED;
            for effect in zooms.iter().filter(|z| z.stay && z.spans().1 <= t) {
                frame = rect_of(effect);
            }
            frame
        }
    }
}

/// Clamped as read (hand-edited files); a missing fraction defaults to the whole source.
pub fn rect_of(effect: &Fx) -> Camera {
    let (hf, cx, cy) = clamp_rect(
        effect.hf.unwrap_or(SETTLED.hf),
        effect.cx.unwrap_or(SETTLED.cx),
        effect.cy.unwrap_or(SETTLED.cy),
    );
    Camera { cx, cy, hf }
}

/// The window's size goes geometrically (each frame the same share closer) and its centre in step, so it scales
/// about one fixed point.
fn mix(from: Camera, to: Camera, share: f64, ease: &str) -> Camera {
    let along = eased(share, ease);
    let hf = if from.hf > 0.0 && to.hf > 0.0 {
        from.hf * (to.hf / from.hf).powf(along)
    } else {
        from.hf + (to.hf - from.hf) * along
    };
    let moved = if (to.hf - from.hf).abs() > 1e-9 {
        (hf - from.hf) / (to.hf - from.hf)
    } else {
        along
    };
    let step = |a: f64, b: f64| a + (b - a) * moved;
    let camera = Camera {
        cx: step(from.cx, to.cx),
        cy: step(from.cy, to.cy),
        hf,
    };
    let (hf, cx, cy) = clamp_rect(camera.hf, camera.cx, camera.cy);
    Camera { cx, cy, hf }
}
