//! §05-cut#1-screen — what the Cut page shows and what a press would do; no gtk here, so it is testable headless.

use crate::cut::Cut;
use crate::tools;

/// Horizontal padding of every Cut-toolbar button, in px; at 2 px the icons touched, and the bar must fit 1240 px.
pub const BUTTON_PADDING_PX: u32 = 6;

pub const BUTTON_MIN_WIDTH_PX: u32 = 32;

pub fn toolbar_css() -> String {
    format!(
        "#cut-toolbar button {{ padding-left: {px}px; padding-right: {px}px; min-width: {min}px; }}\n\
         #group-transport-row button {{ padding-left: {tpx}px; padding-right: {tpx}px; min-width: {tmin}px; }}\n\
         #play-recording-button label, #play-cut-button label, #review-cuts-button label {{ transform: translateY({pdrop}px); }}\n\
         #line-step-back-five label, #line-step-back label, #line-step-forward label, #line-step-forward-five label {{ transform: translateY({fdrop}px); }}",
        px = BUTTON_PADDING_PX,
        min = BUTTON_MIN_WIDTH_PX,
        tpx = TRANSPORT_PADDING_PX,
        tmin = TRANSPORT_MIN_WIDTH_PX,
        pdrop = PLAY_GLYPH_DROP_PX,
        fdrop = FRAME_LABEL_DROP_PX
    )
}

/// The transport buttons are pressed constantly, so they keep a wider target.
pub const TRANSPORT_MIN_WIDTH_PX: u32 = 36;
pub const TRANSPORT_PADDING_PX: u32 = 6;
/// Drop of the ▶ ▶✂ ▶✂✂ faces, which Noto Sans Symbols 2 draws above centre; a transform, so the bar's height stays.
pub const PLAY_GLYPH_DROP_PX: u32 = 2;
pub const FRAME_LABEL_DROP_PX: u32 = 1;

pub const TOOLBAR_GAP_PX: i32 = 6;

pub const VOLUME_ICON: &str = "audio-volume-high-symbolic";

/// The symbolic icon a toolbar button wears instead of its words; `None` keeps the words.
pub fn tool_icon(name: &str) -> Option<&'static str> {
    Some(match name {
        "add-button" => "list-add-symbolic",
        "split-button" => "edit-cut-symbolic",
        "remove-button" => "list-remove-symbolic",
        "copy-button" => "edit-copy-symbolic",
        "paste-button" => "edit-paste-symbolic",
        "undo-button" => "edit-undo-symbolic",
        "redo-button" => "edit-redo-symbolic",
        "revert-button" => "document-revert-symbolic",
        "clear-cut-button" => "edit-clear-all-symbolic",
        "zoom-out-button" => "zoom-out-symbolic",
        "zoom-in-button" => "zoom-in-symbolic",
        _ => return None,
    })
}

/// The smallest picture row: below it a face is a smudge.
pub const THUMB_MIN: u32 = 40;

pub const THUMB_MAX: u32 = 160;

pub const THUMB_AT_OPEN: u32 = 64;

/// After a grip drag; `rows` rows above the edge, itself included, grow equally. Clamped to 40..160.
pub fn thumb_dragged(was: u32, rows: usize, dy: f64) -> u32 {
    let grown = f64::from(was) + dy / rows.max(1) as f64;
    (grown.round().max(0.0) as u32).clamp(THUMB_MIN, THUMB_MAX)
}

pub const ZOOM_AT_OPEN: f64 = 4.0;

pub const ZOOM_MAX: f64 = 240.0;

/// §1: the buttons' factor, and the base of the wheel's `1.25^-dy`.
pub const ZOOM_STEP: f64 = 1.25;

/// The floor: the whole filmed session across `view_px` (gutter already off); empty answers [`ZOOM_AT_OPEN`].
pub fn fit_pps(filmed_seconds: f64, view_px: f64) -> f64 {
    if filmed_seconds <= 0.0 || view_px <= 0.0 {
        return ZOOM_AT_OPEN;
    }
    view_px / filmed_seconds
}

pub fn zoom_down(pps: f64, floor: f64) -> f64 {
    (pps / ZOOM_STEP).max(floor).min(ZOOM_MAX)
}

pub fn zoom_up(pps: f64, floor: f64) -> f64 {
    (pps * ZOOM_STEP).clamp(floor, ZOOM_MAX)
}

/// Zoom keeping the second under `anchor_x` in place (§A); `anchor_x` is a view pixel, `origin_x` the tape off screen.
pub fn zoom_around(pps: f64, factor: f64, anchor_x: f64, origin_x: f64, floor: f64) -> (f64, f64) {
    let time = (anchor_x + origin_x) / pps;
    let next = (pps * factor).clamp(floor, ZOOM_MAX);
    (next, (time * next - anchor_x).max(0.0))
}

pub const FRAME_STEP: i64 = 1;

pub const FRAME_STEP_SHIFT: i64 = 5;

pub fn frame_step(shift: bool) -> i64 {
    if shift {
        FRAME_STEP_SHIFT
    } else {
        FRAME_STEP
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelOver {
    Transport,
    Preview,
    Tracks,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Wheel {
    StepFrames { frames: i64 },
    Zoom { factor: f64, at_x: f64 },
    Pan { px: f64 },
}

/// An eighth of the view (§A); a fixed pixel pan would crawl at 240 px/s.
pub fn pan_px(view_px: f64) -> f64 {
    view_px / 8.0
}

/// `dy` is the notch (positive away from the user), `dx` a trackpad's sideways swipe, which pans.
pub fn wheel(over: WheelOver, shift: bool, dy: f64, dx: f64, view_px: f64) -> Wheel {
    match over {
        WheelOver::Transport | WheelOver::Preview => {
            let step = frame_step(shift);
            // The sign comes from the vertical notch; a pure sideways swipe steps nowhere.
            let direction = if dy < 0.0 {
                -1
            } else if dy > 0.0 {
                1
            } else {
                0
            };
            Wheel::StepFrames {
                frames: step * direction,
            }
        }
        WheelOver::Tracks => {
            if shift || dx.abs() > dy.abs() {
                let direction = if dx < 0.0 {
                    -1.0
                } else if dx > 0.0 {
                    1.0
                } else {
                    dy.signum()
                };
                Wheel::Pan {
                    px: pan_px(view_px) * direction,
                }
            } else {
                Wheel::Zoom {
                    factor: ZOOM_STEP.powf(-dy),
                    at_x: 0.0,
                }
            }
        }
    }
}

/// One frame of a notch's glide: a share of the way left, so it starts quickly and settles; lands within half a pixel.
pub fn glide_step(origin: f64, target: f64) -> f64 {
    const SHARE: f64 = 0.25;
    if (target - origin).abs() < 0.5 {
        target
    } else {
        origin + (target - origin) * SHARE
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Preview {
    pub cut_only: bool,
    pub reviewing: bool,
}

pub fn can_play_cut(cut: &Cut) -> bool {
    !cut.segs.is_empty()
}

/// ▶✂✂ needs joins to review (§A: "sensitive with ≥2 clips"); a card is not a clip.
pub fn can_review(cut: &Cut) -> bool {
    cut.segs.iter().filter(|seg| !seg.is_insert()).count() >= 2
}

pub fn play_cut_lit(preview: &Preview) -> bool {
    preview.cut_only && !preview.reviewing
}

pub fn review_lit(preview: &Preview) -> bool {
    preview.reviewing
}

pub const PLAY_CUT_TIP: &str = "play the CUT instead of the recording: the removed stretches are \
skipped, so this runs the finished video. The clock reads the cut's own time while it does. Changes \
nothing that is saved.";

pub const REVIEW_TIP: &str = "review every cut in one go: plays 10 s of the finished video before \
each join and 10 s after it, one join after the other, and stops after the last. The removed \
stretches are skipped as under ▶✂. Changes nothing that is saved.";

pub const FRAME_TIP: &str = "step the red line by a frame (pauses) — Shift holds five";

pub const ZOOM_OUT_TIP: &str = "zoom the timeline out around the red line, which stays where it \
stands (one off screen comes to the middle); it stops where the whole session is on screen";

pub const ZOOM_IN_TIP: &str = "zoom the timeline in around the red line, which stays where it \
stands (one off screen comes to the middle); it stops at 240 px a second";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tool {
    pub name: &'static str,
    pub label: &'static str,
    pub tip: &'static str,
}

pub const PLAY_GLYPH_RECORDING: &str = "\u{25b6}";
pub const PLAY_GLYPH_CUT: &str = "\u{25b6}\u{2702}";
pub const PLAY_GLYPH_REVIEW: &str = "\u{25b6}\u{2702}\u{2702}";

/// Transport, §1 items 5 → 8: glyphs only, as words clipped the verbs off a 1260 px window.
pub const TRANSPORT_BUTTONS: [Tool; 7] = [
    Tool {
        name: "play-recording-button",
        label: PLAY_GLYPH_RECORDING,
        tip: "Play the recording from the red line \u{2014} every second of it, cuts and all",
    },
    Tool {
        name: "play-cut-button",
        label: PLAY_GLYPH_CUT,
        tip: PLAY_CUT_TIP,
    },
    Tool {
        name: "review-cuts-button",
        label: PLAY_GLYPH_REVIEW,
        tip: REVIEW_TIP,
    },
    Tool {
        name: "line-step-back-five",
        label: "\u{2039}\u{2039}f",
        tip: FRAME_TIP,
    },
    Tool {
        name: "line-step-back",
        label: "\u{2039}f",
        tip: FRAME_TIP,
    },
    Tool {
        name: "line-step-forward",
        label: "f\u{203a}",
        tip: FRAME_TIP,
    },
    Tool {
        name: "line-step-forward-five",
        label: "f\u{203a}\u{203a}",
        tip: FRAME_TIP,
    },
];

/// Verbs, §1 items 10 → 15; this only orders them, `cut_verbs::BUTTONS` and `cut_copy::BUTTONS` hold the rest.
pub const VERB_BUTTONS: [Tool; 6] = [
    Tool {
        name: "add-button",
        label: "\u{ff0b} Add",
        tip: "keep the selection as scenes \u{2014} one per filmed run",
    },
    Tool {
        name: "split-button",
        label: "| Split",
        tip: "a border at each end of the selection \u{2014} nothing is removed",
    },
    Tool {
        name: "remove-button",
        label: "\u{ff0d} Remove",
        tip: "drop exactly the selection \u{2014} the cut keeps everything else until you undo",
    },
    Tool { name: "copy-button", label: "\u{29c9} Copy", tip: "take the selection in hand \u{2014} a second at least; the band keeps showing it" },
    Tool {
        name: "paste-button",
        // §A's long form scrolled the verbs out of the bar; the rest of the sentence is in the tooltip.
        label: "\u{29c9} Paste",
        tip: "put what is in hand where the red line is \u{2014} footage splices in, sound lays over kept footage",
    },
    INSERT_TOOL,
];

pub const INSERT_TOOL: Tool = Tool {
    name: "insert-button",
    label: "Insert",
    tip:
        "put a clip, image, animation or sound into the cut \u{2014} between the footage or over it",
};

pub const EFFECT_MENU_TITLE: &str = "\u{271a} Effect \u{2713}";

/// §1 item 17's entries; the third field is a kind id `cut::EffectKind::parse` accepts (a stop is a speed).
pub const EFFECT_ITEMS: [Tool; 7] = [
    Tool {
        name: "effect-item-zoom",
        label: "\u{2295} Zoom",
        tip: "zoom",
    },
    Tool {
        name: "effect-item-text",
        label: "\u{275d} Text",
        tip: "text",
    },
    Tool {
        name: "effect-item-svg",
        label: "\u{25a8} Image",
        tip: "svg",
    },
    Tool {
        name: "effect-item-speed",
        label: "\u{23e9} Speed",
        tip: "speed",
    },
    Tool {
        name: "effect-item-volume",
        label: "\u{1f50a} Volume",
        tip: "volume",
    },
    Tool {
        name: "effect-item-label",
        label: "\u{1f3f7} Label",
        tip: "label",
    },
    Tool {
        name: "effect-item-audioshift",
        label: "\u{21c6} Audio shift",
        tip: "audioshift",
    },
];

/// History, §1 items 18 → 21; the key chords live in the tooltips.
pub const HISTORY_BUTTONS: [Tool; 4] = [
    Tool {
        name: "undo-button",
        label: "Undo",
        tip: "Undo \u{2014} take back the last Add, Remove or Suggest (Ctrl+Z)",
    },
    Tool {
        name: "redo-button",
        label: "Redo",
        tip: "Redo \u{2014} put it back again (Ctrl+Shift+Z, or Ctrl+Y)",
    },
    Tool {
        name: "revert-button",
        label: "Revert",
        tip: "Revert edits \u{2014} drop everything you added or removed by hand and go back to the last \
suggestion, or to the cut this page opened with if you have not suggested yet",
    },
    Tool {
        name: "clear-cut-button",
        label: "\u{2717}",
        tip: "Clear: take every kept stretch and every effect off the timeline, leaving the recordings \
as they were loaded (\u{21b6} Undo brings them back)",
    },
];

pub fn effect_item_tip(kind: &str) -> String {
    match kind {
        "zoom" => "add a zoom \u{2014} drag a box on the video".to_string(),
        "text" => "add a caption \u{2014} words in a box on the picture".to_string(),
        "svg" => "add an image \u{2014} a drawing or a picture over the video".to_string(),
        "speed" => "add a speed change or a stop".to_string(),
        "volume" => "add a volume change".to_string(),
        "label" => "add a label \u{2014} a name for a moment".to_string(),
        "audioshift" => "add an audio shift".to_string(),
        other => format!("add {other}"),
    }
}

pub const ZOOM_BUTTONS: [Tool; 2] = [
    Tool {
        name: "zoom-out-button",
        label: "\u{2212}",
        tip: ZOOM_OUT_TIP,
    },
    Tool {
        name: "zoom-in-button",
        label: "+",
        tip: ZOOM_IN_TIP,
    },
];

/// In [`HISTORY_BUTTONS`]' order; `undo_left`/`redo_left` are the counts either side of `cut::History`'s pointer.
pub fn history_buttons_enabled(undo_left: usize, redo_left: usize, ever_edited: bool) -> [bool; 4] {
    [
        undo_left > 0,
        // Nothing above it: the last new edit threw the branch away (§A).
        redo_left > 0,
        // With no edit the screen IS the base.
        ever_edited,
        // Clear earns its colour only once there is something to lose.
        ever_edited,
    ]
}

pub const IDLE_FORM_ROWS: [&str; 7] = [
    "Aspect ratio",
    "Playhead",
    "Selection",
    "Cut",
    "Cut at 1\u{00d7}",
    "Source",
    "Segments",
];

/// The widget name for one reading: non-alphanumerics become `-`, `×` spelled first so "Cut at 1×" ≠ "Cut at 1".
pub fn readout_widget(label: &str) -> String {
    let spelled = label.replace('\u{00d7}', " times");
    let slug: String = spelled
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let slug = slug.trim_matches('-').replace("--", "-");
    format!("cut-readout-{slug}")
}

#[derive(Debug, Clone, PartialEq)]
pub struct Readout {
    pub label: &'static str,
    pub value: String,
}

/// A cut with no `aspect` shows this, the shape recordings are made in.
pub const ASPECT_DEFAULT: &str = "16:9";

/// As the render makes it: a clip for what it shows, a card for its `dur`, footage at its speed effects' rate.
pub fn cut_seconds(cut: &Cut) -> f64 {
    crate::cut_speed_split::sped_cut(cut)
        .iter()
        .map(crate::narrate_pass::on_screen)
        .sum()
}

pub fn cut_seconds_at_1x(cut: &Cut) -> f64 {
    cut.segs
        .iter()
        .map(|seg| {
            if seg.is_insert() {
                seg.dur
            } else {
                seg.e - seg.s
            }
        })
        .sum()
}

pub fn segment_count(cut: &Cut) -> usize {
    cut.segs.len()
}

/// Unset shows the default; shared by `idle_readouts` and F3.2's refresh.
pub fn aspect_shown(aspect: &str) -> String {
    if aspect.is_empty() {
        ASPECT_DEFAULT.to_string()
    } else {
        aspect.to_string()
    }
}

pub fn idle_readouts(
    aspect: &str,
    playhead: f64,
    selection: Option<(f64, f64)>,
    cut: &Cut,
    source_seconds: f64,
) -> Vec<Readout> {
    let aspect = aspect_shown(aspect);
    // No selection reads as silence, not a prompt (§A gives it no wording).
    let selection = match selection {
        Some((start, end)) => format!("{} \u{2013} {}", tools::mm_ss(start), tools::mm_ss(end)),
        None => String::new(),
    };
    vec![
        Readout {
            label: "Aspect ratio",
            value: aspect,
        },
        Readout {
            label: "Playhead",
            // The preview's own clock face (inventory §D: "mm:ss.d").
            value: crate::preview::clock(Some(playhead)),
        },
        Readout {
            label: "Selection",
            value: selection,
        },
        Readout {
            label: "Cut",
            value: tools::mm_ss(cut_seconds(cut)),
        },
        Readout {
            label: "Cut at 1\u{00d7}",
            value: tools::mm_ss(cut_seconds_at_1x(cut)),
        },
        Readout {
            label: "Source",
            value: tools::mm_ss(source_seconds),
        },
        Readout {
            label: "Segments",
            value: segment_count(cut).to_string(),
        },
    ]
}

/// The gutter: fold-all badge, sound switches, empty-row ✕ (§A: "first 30 px of timeline space").
pub const GUTTER_PX: f64 = 30.0;

pub const EFFECT_ROW_PX: f64 = 26.0;

pub const EFFECT_MENU_TIP: &str =
    "add an effect over the seconds under the red line \u{2014} zoom, text, \
a drawing, a speed change, a volume or a label";
