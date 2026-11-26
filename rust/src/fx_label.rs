//! F3.7 Label by hand (`spec/06-effects.md`, `spec/inventory/effects.md` §A.7/§A.8).

use crate::cut::Fx;
use crate::cut_speed;
use crate::tools;

pub const NO_SECONDS: &str =
    "click a track or mark a stretch first \u{2014} a label names a moment, so it needs one";

pub const NO_NAME: &str = "type a name and it is marked \u{2014} nothing is placed until then";

/// `P.policy.effectDefaultSeconds` at the label's value (`line..+2 s`).
pub const LINE_SECONDS: f64 = 2.0;

/// F3.7 S3/S4: the form's typed floor.
pub const MIN_SECONDS: f64 = 0.4;

pub const NAME_MAX_CHARS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pressed {
    Stretched { t: f64, dur: f64 },
    MarkAtLine,
    Refused,
}

pub fn press(selection: Option<(f64, f64)>, line: Option<f64>) -> Pressed {
    if let Some((t, dur)) = cut_speed::marked_stretch(selection) {
        return Pressed::Stretched { t, dur };
    }
    match line {
        Some(_) => Pressed::MarkAtLine,
        None => Pressed::Refused,
    }
}

/// Put down before the name is given: `words` empty, the name being the question the form still asks.
pub fn initial(pressed: Pressed) -> Option<Fx> {
    let (t, dur) = match pressed {
        Pressed::Stretched { t, dur } => (t, dur),
        // 0.0 is a placeholder the page replaces with its red line; this module is given no playhead.
        Pressed::MarkAtLine => (0.0, LINE_SECONDS),
        Pressed::Refused => return None,
    };
    Some(Fx {
        kind: "label".into(),
        t,
        dur,
        ..Default::default()
    })
}

pub fn initial_at_line(line: f64) -> Fx {
    let mut fx = initial(Pressed::MarkAtLine).expect("a line is never refused");
    fx.t = line;
    fx
}

/// Titled by the one moment it marks, so only the start.
pub fn form_title(t: f64) -> String {
    format!("Label at {}", tools::mm_ss(t))
}

pub const FORM_FIELDS: [&str; 2] = ["Name", "Length (s)"];

/// The examples say a label is a personal name for a moment, not a filename or slug.
pub const NAME_HELP: &str = "what you call this moment -- \"the reveal\", \"boss fight\". It changes nothing in \
                            the video: it is written into the brief the narration writer is given\u{2026}";

/// A label's length is how wide the moment is drawn, so how far a kept clip must reach to carry it.
pub const LENGTH_HELP: &str =
    "how wide the marked moment is \u{2014} the stretch a clip must overlap";

/// The name as typed (in characters, the field's unit) and the seconds as typed.
#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub t: f64,
    pub name: String,
    pub dur: f64,
}

pub fn apply(form: &Form) -> Result<Fx, String> {
    let name = form.name.trim();
    if name.is_empty() {
        return Err(NO_NAME.to_string());
    }
    if form.dur < MIN_SECONDS {
        return Err(format!(
            "a label of {:.2} s is shorter than the shortest one this form takes ({}) s",
            form.dur, MIN_SECONDS
        ));
    }
    let clipped: String = name.chars().take(NAME_MAX_CHARS).collect();
    Ok(Fx {
        kind: "label".into(),
        t: form.t,
        dur: form.dur,
        text: clipped,
        ..Default::default()
    })
}

pub const NOTHING_CHANGES: &str = "nothing changes in the video; the narration is told about it";

/// §A.8: as the lane and the status line name it.
pub fn label(fx: &Fx) -> String {
    format!(
        "label \u{201c}{}\u{201d} at {}",
        fx.text,
        tools::mm_ss(fx.t)
    )
}

pub fn placed_status(fx: &Fx) -> String {
    format!("{} \u{2014} {NOTHING_CHANGES}", label(fx))
}
