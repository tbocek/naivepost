//! F3.2 Aspect ratio (`spec/06-effects.md`).

use crate::cut::{Cut, Fx};
use crate::fx_zoom;

pub const SOURCE: &str = "source";

/// Shape order (source first, then tallest to widest), not alphabetical: sorting would move words under a pointer.
pub const ASPECTS: [&str; 5] = ["source", "9:16", "1:1", "4:5", "16:9"];

/// Verbatim from spec/inventory/effects.md §B.
pub const DROPDOWN_HELP: &str = concat!(
    "the shape of the finished video \u{2014} source is the footage's own, 9:16 is a vertical short. ",
    "The whole frame fits inside it (bars either side) until \u{25AD} View frames a region; ",
    "the outline on the preview is what the finished video shows"
);

pub const HOLD_SECONDS: f64 = 1.0;

const FIRST_SECOND: &str = "0:00";

pub fn stored(choice: &str) -> String {
    if choice == SOURCE {
        return String::new();
    }
    choice.to_string()
}

const SOURCE_STATUS: &str =
    "aspect: the source's own \u{2014} the video comes out the shape it was filmed";

#[derive(Debug, Clone, PartialEq)]
pub struct Chosen {
    pub aspect: String,
    pub zoom: Option<Fx>,
    pub status: String,
}

pub fn choose(current: &Cut, choice: &str) -> Chosen {
    if choice == SOURCE {
        return Chosen {
            aspect: String::new(),
            zoom: None,
            status: SOURCE_STATUS.to_string(),
        };
    }

    if fx_zoom::a_staying_zoom_exists(&current.fx) {
        return Chosen {
            aspect: stored(choice),
            zoom: None,
            status: format!(
                "aspect {} \u{2014} the zooms on the lane decide the framing",
                choice
            ),
        };
    }

    // The whole frame, centred, from the first second: [`fx_zoom::SETTLED`] as a rect, so it cannot drift from F3.1's.
    Chosen {
        aspect: stored(choice),
        zoom: Some(fx_zoom::new_zoom(
            (
                fx_zoom::SETTLED.cx,
                fx_zoom::SETTLED.cy,
                fx_zoom::SETTLED.hf,
            ),
            0.0,
            HOLD_SECONDS,
            true,
            0,
        )),
        status: format!(
            "aspect {} \u{2014} a \u{2295} zoom at {FIRST_SECOND} holds the whole frame, centred",
            choice
        ),
    }
}

pub fn apply(cut: &mut Cut, choice: &str) -> String {
    let chosen = choose(cut, choice);
    cut.aspect = chosen.aspect;
    if let Some(zoom) = chosen.zoom {
        cut.fx.push(zoom);
    }
    chosen.status
}
