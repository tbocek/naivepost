//! F3.5 ▨ Image by hand (`spec/06-effects.md`, `spec/inventory/effects.md` §A.5): an SVG drawing or a raster laid
//! over the video, kind `svg` on disk. Mostly [`crate::fx_text`]'s rules; the file is asked for first, before arming.

use std::collections::HashMap;

use crate::cut::Fx;
use crate::cut_speed;
use crate::fx_text::{self, BoxChoice, Box_};
use crate::fx_zoom;
use crate::tools;

/// Deliberately its own wording, not [`fx_zoom::NO_LINE`]'s.
pub const NO_LINE: &str = "click a track first \u{2014} the drawing needs a moment to appear at";

pub const CHOOSE_TITLE: &str = "Choose a picture or drawing to lay over the video";

pub const CHOOSE_FILTER: &str = "Pictures and drawings";

pub const CHOOSE_PATTERNS: [&str; 7] = ["svg", "png", "jpg", "jpeg", "webp", "gif", "bmp"];

/// A raster is decoded as it is; a drawing is rasterised by ffmpeg's librsvg first.
pub fn is_raster(path: &str) -> bool {
    crate::still_image::is_raster(path)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Press {
    OpenChooser,
    Refused(&'static str),
}

/// The line is asked for before the file, so no chooser trip is wasted.
pub fn press(line: Option<f64>) -> Press {
    match line {
        None => Press::Refused(NO_LINE),
        Some(_) => Press::OpenChooser,
    }
}

pub const NO_FILE: &str = "choose a picture or drawing and it goes on the video";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chose {
    Armed(String),
    Refused(&'static str),
}

/// A file back arms and never toggles off, so no `already_armed` (unlike [`fx_zoom::arm`]).
pub fn chose(file: Option<&str>) -> Chose {
    match file.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => Chose::Armed(name.to_string()),
        None => Chose::Refused(NO_FILE),
    }
}

pub const ARM_WORDS: &str =
    "Drag the box {} goes in \u{2014} anywhere on the picture, any shape; the image keeps \
                             its own shape inside it. A click puts one across the middle. ";

pub fn arm_words(file: &str, marked: Option<(f64, f64)>) -> String {
    format!("{}{}", arm_head(file), fx_zoom::arm_tail(marked))
}

pub fn arm_head(file: &str) -> String {
    ARM_WORDS.replace("{}", file)
}

/// §A.5/§1: an untouched drawing goes in the middle, not [`fx_text::LOWER_THIRD`].
pub const MIDDLE: Box_ = Box_ {
    cx: 0.5,
    cy: 0.5,
    wf: 0.6,
    hf: 0.6,
};

/// A logo laid on the picture (F2.12 S5): top-right, [`CORNER_WIDTH`] wide, as tall as `aspect` asks on a
/// `frame_aspect` frame (0 reads as square and 16:9); a picture too tall is narrowed to fit.
pub fn corner_box(aspect: f64, frame_aspect: f64) -> Box_ {
    let frame_aspect = if frame_aspect > 0.0 {
        frame_aspect
    } else {
        16.0 / 9.0
    };
    let aspect = if aspect > 0.0 { aspect } else { 1.0 };
    // The same pixel margin on both edges: as a share of the height it is the width's times the frame's shape.
    let (mx, my) = (CORNER_MARGIN, CORNER_MARGIN * frame_aspect);
    let mut wf = CORNER_WIDTH;
    let mut hf = wf * frame_aspect / aspect;
    let most = (1.0 - 2.0 * my).max(fx_text::MIN_HEIGHT_FRACTION);
    if hf > most {
        wf *= most / hf;
        hf = most;
    }
    Box_ {
        cx: 1.0 - mx - wf / 2.0,
        cy: my + hf / 2.0,
        wf,
        hf,
    }
    .clamp()
}

/// A still that fills the frame; with [`Fx::fill`] the rest of the box is black, hiding the camera past its edges.
pub const FULL_FRAME: Box_ = Box_ {
    cx: 0.5,
    cy: 0.5,
    wf: 1.0,
    hf: 1.0,
};

pub const CORNER_WIDTH: f64 = 0.2;

pub const CORNER_MARGIN: f64 = 0.03;

pub fn form_title(t: f64) -> String {
    format!("Image at {}", tools::mm_ss(t))
}

pub const FORM_FIELDS: [&str; 5] = ["File", "Length (s)", "Fade in (s)", "Fade out (s)", "Curve"];

pub const CHOOSE_BUTTON: &str = "Choose\u{2026}";

#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub t: f64,
    pub dur: f64,
    pub trans: f64,
    pub tout: f64,
    pub curve: String,
    pub file: String,
    pub on: Box_,
    /// The box painted black behind the picture (F2.12 S5); not shown, an answer keeps the record's.
    pub fill: bool,
}

/// F3.5 S4: an empty `src` is refused, else a bar draws nothing; otherwise [`fx_text::apply`]'s rules, words empty.
pub fn apply(form: &Form) -> Result<Fx, String> {
    if form.file.trim().is_empty() {
        return Err(NO_FILE.to_string());
    }
    if form.dur < fx_text::MIN_SECONDS {
        return Err(format!(
            "an image on screen for {:.2} s is shorter than the shortest one this form takes ({}) s",
            form.dur, fx_text::MIN_SECONDS
        ));
    }
    let (trans, tout) = cut_speed::clamp_fades(form.trans, form.tout, form.dur);
    let (cx, cy, hf, wf) = form.on.clamp().stored();
    Ok(Fx {
        kind: "svg".into(),
        t: form.t,
        dur: form.dur,
        trans,
        tout,
        cx: Some(cx),
        cy: Some(cy),
        hf: Some(hf),
        wf: Some(wf),
        src: form.file.trim().to_string(),
        ease: fx_zoom::curve_stored(&form.curve).to_string(),
        fill: form.fill,
        ..Default::default()
    })
}

/// Seconds as [`fx_text::place`]; a drag under [`fx_zoom::DRAG_MIN_PX`] takes the middle; no line or file, nothing.
pub fn place(
    choice: BoxChoice,
    file: &str,
    line: Option<f64>,
    selection: Option<(f64, f64)>,
    frame: (f64, f64),
) -> Option<Fx> {
    let on = match choice {
        BoxChoice::Click => MIDDLE,
        BoxChoice::Dragged { w, h, .. } if w < fx_zoom::DRAG_MIN_PX || h < fx_zoom::DRAG_MIN_PX => {
            MIDDLE
        }
        BoxChoice::Dragged { x, y, w, h } => Box_::from_px(x, y, w, h, frame.0, frame.1).clamp(),
    };
    let (t, dur) = match (selection, line) {
        (Some((from, to)), _) => (from.min(to), (to - from).abs()),
        (None, Some(at)) => (at, fx_zoom::DEFAULT_SECONDS),
        (None, None) => return None,
    };
    apply(&Form {
        t,
        dur,
        trans: fx_text::FADE_SECONDS,
        tout: fx_text::FADE_SECONDS,
        curve: fx_zoom::CURVE_CHOICES[0].to_string(),
        file: file.to_string(),
        on,
        fill: false,
    })
    .ok()
}

/// The last `/` component kept whole (a card's `?S=Dust II` is part of it); blank gives `(no file)`.
pub fn base(path: &str) -> String {
    if path.trim().is_empty() {
        return "(no file)".to_string();
    }
    path.rsplit('/').next().unwrap_or(path).to_string()
}

/// `effects.previewRasterPx`: bigger than any preview box, small enough to keep.
pub const PREVIEW_RASTER_PX: f64 = 512.0;

/// librsvg's input options set the size (`-width`/`-height`, `-keep_ar 1`); rgba output keeps transparency.
pub fn ffmpeg_raster(ffmpeg: &str, path: &str, out: &str) -> Vec<String> {
    let px = PREVIEW_RASTER_PX as u32;
    vec![
        ffmpeg.to_string(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-width".into(),
        px.to_string(),
        "-height".into(),
        px.to_string(),
        "-keep_ar".into(),
        "1".into(),
        "-i".into(),
        path.to_string(),
        "-pix_fmt".into(),
        "rgba".into(),
        "-f".into(),
        "image2".into(),
        "-c:v".into(),
        "png".into(),
        out.to_string(),
    ]
}

/// Hashed, since two files may share a base name in different folders; `.png` for ffmpeg's muxer.
pub fn raster_file_name(path: &str) -> String {
    let digest = crate::llm_cache::key(&[serde_json::Value::String(path.to_string())]);
    let hex = digest.unwrap_or_else(|| "drawing".to_string());
    format!("{hex}.png")
}

/// Aspect kept, centred on the short axis, `(x, y, w, h)`; shared by preview and render. Unknown aspect: the box.
pub fn fit_inside(box_w: f64, box_h: f64, aspect: f64) -> (f64, f64, f64, f64) {
    if box_w <= 0.0 || box_h <= 0.0 || aspect <= 0.0 {
        return (0.0, 0.0, box_w.max(0.0), box_h.max(0.0));
    }
    let w = box_w.min(box_h * aspect);
    let h = w / aspect;
    ((box_w - w) / 2.0, (box_h - h) / 2.0, w, h)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Ready,
    Busy,
    Failed,
    NeedsRaster,
}

#[derive(Debug, Default)]
struct Entry {
    ready: bool,
    busy: bool,
    failed: bool,
    /// §A.5 "failure logged once": an unreadable drawing is asked about every frame.
    logged: bool,
    raster: Option<std::path::PathBuf>,
}

/// One per file (the same logo in six places is one ffmpeg run), keyed on the path as given.
#[derive(Debug, Default)]
pub struct Rasters {
    entries: HashMap<String, Entry>,
}

impl Rasters {
    /// The first call gets [`Slot::NeedsRaster`] and marks it busy, later ones [`Slot::Busy`]; failures stay failed.
    pub fn request(&mut self, path: &str) -> Slot {
        let entry = self.entries.entry(path.to_string()).or_default();
        if entry.ready {
            return Slot::Ready;
        }
        if entry.failed {
            return Slot::Failed;
        }
        if entry.busy {
            return Slot::Busy;
        }
        entry.busy = true;
        Slot::NeedsRaster
    }

    pub fn state(&self, path: &str) -> Slot {
        match self.entries.get(path) {
            Some(entry) if entry.ready => Slot::Ready,
            Some(entry) if entry.failed => Slot::Failed,
            Some(entry) if entry.busy => Slot::Busy,
            _ => Slot::NeedsRaster,
        }
    }

    pub fn done_with(&mut self, path: &str, file: &std::path::Path) {
        let key = path.to_string();
        let entry = self.entries.entry(key).or_default();
        entry.busy = false;
        entry.ready = true;
        entry.raster = Some(file.to_path_buf());
    }

    pub fn raster_of(&self, path: &str) -> Option<std::path::PathBuf> {
        self.entries
            .get(path)
            .and_then(|entry| entry.raster.clone())
    }

    /// `Some` only the first time.
    pub fn failure_line(&mut self, path: &str, reason: &str) -> Option<String> {
        let entry = self.entries.entry(path.to_string()).or_default();
        entry.busy = false;
        entry.failed = true;
        if entry.logged {
            return None;
        }
        entry.logged = true;
        Some(format!(
            "{}the drawing {} cannot be shown: {}",
            crate::effect_details::PREFIX,
            base(path),
            reason
        ))
    }
}
