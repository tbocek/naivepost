//! F3.6 Volume by hand (`spec/06-effects.md`, `spec/inventory/effects.md` §A.6).

use crate::cut::Fx;
use crate::cut_hear;
use crate::cut_speed;
use crate::fx_record;
use crate::fx_zoom;
use crate::tools;

pub const NO_SECONDS: &str =
    "click a track or mark a stretch first \u{2014} volume needs seconds to work on";

pub const DEFAULT_GAIN: f64 = 2.0;

pub const FADE_SECONDS: f64 = 0.25;

pub const LINE_SECONDS: f64 = 2.0;

/// `effects.volumeMinSeconds`: audible, and a band still wide enough to draw and grab again.
pub const MIN_SECONDS: f64 = 0.1;

/// Derived from playbin's ceiling, so the form's top cannot drift from it.
pub fn max_percent() -> f64 {
    fx_record::gain_ceiling() * 100.0
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pressed {
    Stretched { t: f64, dur: f64 },
    LoudAtLine,
    Refused,
}

pub fn press(selection: Option<(f64, f64)>, line: Option<f64>) -> Pressed {
    if let Some((t, dur)) = cut_speed::marked_stretch(selection) {
        return Pressed::Stretched { t, dur };
    }
    match line {
        Some(_) => Pressed::LoudAtLine,
        None => Pressed::Refused,
    }
}

pub fn initial(pressed: Pressed) -> Option<Fx> {
    let (t, dur) = match pressed {
        Pressed::Stretched { t, dur } => (t, dur),
        Pressed::LoudAtLine => (0.0, LINE_SECONDS),
        Pressed::Refused => return None,
    };
    Some(Fx {
        kind: "volume".into(),
        t,
        dur,
        gain: DEFAULT_GAIN,
        trans: FADE_SECONDS,
        tout: FADE_SECONDS,
        ..Default::default()
    })
}

pub fn initial_at_line(line: f64) -> Fx {
    let mut fx = initial(Pressed::LoudAtLine).expect("a line is never refused");
    fx.t = line;
    fx
}

pub fn form_title(t: f64, dur: f64) -> String {
    format!(
        "Volume {} \u{2013} {}",
        tools::mm_ss(t),
        tools::mm_ss(t + dur)
    )
}

pub const FORM_FIELDS: [&str; 5] = [
    "Volume %",
    "Length (s)",
    "Fade in (s)",
    "Fade out (s)",
    "Curve",
];

pub const VOLUME_HELP_FULL: &str = "how loud these seconds are played, against how they were recorded. 100 is \
                                    untouched, 50 half as loud, 0 silent, and up to 1000 for a passage recorded too \
                                    quietly to hear \u{2014} though a passage lifted that far brings its hiss up with it";

pub const FADE_IN_HELP: &str = "0 is the hard step, which on a big change is audible as a click";

pub const FADE_OUT_HELP: &str =
    "how long it takes to come back to the recorded loudness at the end, on the same terms";

#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub t: f64,
    /// The field's own unit, 100 untouched; [`gain_of_percent`] turns it into the record's gain.
    pub percent: f64,
    pub dur: f64,
    pub trans: f64,
    pub tout: f64,
    pub curve: String,
}

/// 100 untouched, 0 silence, [`max_percent`] at the ceiling.
pub fn percent_of(gain: f64) -> f64 {
    gain.clamp(0.0, fx_record::gain_ceiling()) * 100.0
}

pub fn gain_of_percent(percent: f64) -> f64 {
    (percent.clamp(0.0, max_percent()) / 100.0).min(fx_record::gain_ceiling())
}

pub fn apply(form: &Form) -> Result<Fx, String> {
    if form.dur < MIN_SECONDS {
        return Err(format!(
            "a volume change of {:.2} s is shorter than the shortest one this form takes ({}) s",
            form.dur, MIN_SECONDS
        ));
    }
    let (trans, tout) = cut_speed::clamp_fades(form.trans, form.tout, form.dur);
    Ok(Fx {
        kind: "volume".into(),
        t: form.t,
        dur: form.dur,
        trans,
        tout,
        gain: gain_of_percent(form.percent),
        ease: fx_zoom::curve_stored(&form.curve).to_string(),
        ..Default::default()
    })
}

pub const PICTURE_UNTOUCHED: &str = "the picture is untouched";

pub fn label(fx: &Fx) -> String {
    format!(
        "{} {} at {} for {:.1}s",
        tools::mm_ss(fx.t),
        verb(fx.gain),
        percent_label(fx),
        fx.dur
    )
}

pub fn verb(gain: f64) -> &'static str {
    match gain.clamp(0.0, fx_record::gain_ceiling()) {
        0.0 => "silent",
        g if g < 1.0 => "quieter",
        _ => "louder",
    }
}

/// Rounded: a lane bar is read at a glance.
pub fn percent_label(fx: &Fx) -> String {
    format!("{:.0}%", percent_of(fx.gain))
}

pub fn placed_status(fx: &Fx) -> String {
    format!("{} \u{2014} {PICTURE_UNTOUCHED}", label(fx))
}

pub fn heard_while_paused(fx: &[Fx], t: f64) -> f64 {
    if cut_hear::bed_silenced_under(fx, t) {
        return 0.0;
    }
    cut_hear::gain_under(fx, t)
}
