//! F2.12 (insert a card, still, video or sound) — `spec/05-cut.md` F2.12, `spec/inventory/cut.md` §G.
//! Placed BETWEEN footage (video longer), OVER it (takes those seconds), or on a LANE; a sound only over kept footage.

use std::path::Path;

use crate::cut::{Cut, Seg};
use crate::cut_copy::footage_stretches;
use crate::cut_screen;
use crate::cut_select::{Scope, Selection, MIN_SCENE_SECONDS};
use crate::tools;

pub const NO_LINE_YET: &str = "click the timeline where the insert goes first";

/// F2.12 S1: a selection's start, else the red line; read once at the press, as the chooser is a window.
pub fn needs_place(line: Option<f64>, selection: Option<&Selection>) -> Result<f64, &'static str> {
    if let Some(band) = selection {
        return Ok(band.start.min(band.end));
    }
    line.ok_or(NO_LINE_YET)
}

pub const CHOOSER_TITLE: &str = "Insert a clip, image, animation or sound";

pub const CHOOSER_TITLE_SOUND: &str = "Insert a sound over the selected seconds";

pub fn chooser_title(selection: Option<&Selection>) -> &'static str {
    match selection {
        Some(band) if matches!(band.scope, Scope::Sound { .. }) => CHOOSER_TITLE_SOUND,
        _ => CHOOSER_TITLE,
    }
}

pub const CARD_GUIDE: &str = concat!(
    "# Writing a card\n",
    "\n",
    "This folder holds *cards*: SVG files that can be dropped into a cut as an insert.\n",
    "The footage stops, the card is on screen for a few seconds, the footage carries on.\n",
    "\n",
    "A card asks for its contents with holes in it:\n",
    "\n",
    "    {{title}}\n",
    "\n",
    "By default the insert dialog asks for each hole under its bare name. Say more by\n",
    "declaring it, one parameter per comment, in this order:\n",
    "\n",
    "    <!-- Input: title | Title | over the card, empty for none -->\n",
    "    <!-- Input: logo[logo] | Logo | a mark to sit beside the title -->\n",
    "\n",
    "Key, dialog label, hint. Brackets are flags: `logo` opens the Logo\u{2026} picker, `keep`\n",
    "means the value is a file rather than words. The dialog comes out of the file, so a\n",
    "hand-written SVG gets a form; what you type is kept on the end of the path\n",
    "(`card.svg?title=Best maps`), so one file is a different card every time.\n",
    "\n",
    "The file has to travel on its own. The render writes each frame of an animated\n",
    "card into a temporary folder and reads it back from there, so a relative `href`\n",
    "resolves against nothing and an absolute one is refused. Put an image in the\n",
    "document instead: `href=\"data:image/png;base64,...\"`.\n",
    "\n",
    "Fonts are the ones installed on the machine, named as a family list --\n",
    "\"DejaVu Sans, Liberation Sans, Helvetica, Arial, sans-serif\". No `@font-face`\n",
    "with a URL, no webfont. Nothing can measure text before it is drawn, so err\n",
    "small: about 0.58em of advance per character is a safe estimate for these faces.\n",
);

/// F2.12 S2: write the built-in cards and [`CARD_GUIDE`] into `dir`, never over an existing card.
pub fn seed_cards(dir: &Path, cards: &[(&str, &str)]) -> Vec<String> {
    let mut wrote = Vec::new();
    // A folder we cannot make must not lose the chosen file; the caller logs.
    if std::fs::create_dir_all(dir).is_err() {
        return wrote;
    }
    for (file, body) in cards {
        let path = dir.join(file);
        if path.exists() {
            continue;
        }
        if std::fs::write(&path, body).is_ok() {
            wrote.push((*file).to_string());
        }
    }
    let guide = dir.join(CARD_GUIDE_FILE);
    if !guide.exists() && std::fs::write(&guide, CARD_GUIDE).is_ok() {
        wrote.push(CARD_GUIDE_FILE.to_string());
    }
    wrote
}

pub const CARD_GUIDE_FILE: &str = "CARDS.md";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Video,
    Svg,
    /// Sound alone; its picture is the session's, so it is laid over footage, never between.
    Audio,
    Still,
}

pub fn kind(path: &str) -> Kind {
    let file = path.split(['?', '#']).next().unwrap_or_default();
    let ext = match file.rfind('.') {
        Some(at) => file[at + 1..].to_lowercase(),
        None => return Kind::Still,
    };
    match ext.as_str() {
        "mp4" | "mkv" | "mov" | "webm" | "avi" | "m4v" | "mpg" | "mpeg" | "ts" => Kind::Video,
        "svg" | "svgz" => Kind::Svg,
        "mp3" | "wav" | "ogg" | "oga" | "flac" | "m4a" | "aac" | "opus" => Kind::Audio,
        _ => Kind::Still,
    }
}

pub const DEFAULT_SECONDS: f64 = 4.0;

pub fn default_length(file_seconds: Option<f64>) -> f64 {
    match file_seconds {
        Some(seconds) if seconds > 0.0 => seconds,
        _ => DEFAULT_SECONDS,
    }
}

/// F2.12 S3: a selection asks for OVER with its normalised length; nothing asks for BETWEEN, length `None`.
pub fn default_modes(selection: Option<&Selection>) -> (bool, Option<f64>) {
    match selection {
        Some(band) if band.length() >= MIN_SCENE_SECONDS => (false, Some(band.length())),
        _ => (true, None),
    }
}

/// F2.12 S3: the radio lit when the form opens. A still goes by its pixels: see-through is an Image overlay in the
/// corner box, opaque fills the frame ([`Mode::Full`]). Anything else: a selection asks for OVER, nothing for BETWEEN.
pub fn default_mode(kind: Kind, transparent: Option<bool>, selection: Option<&Selection>) -> Mode {
    if kind == Kind::Still {
        return if transparent == Some(true) {
            Mode::Overlay
        } else {
            Mode::Full
        };
    }
    match default_modes(selection) {
        (true, _) => Mode::Between,
        (false, _) => Mode::Over,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub hint: String,
    pub value: String,
    pub logo: bool,
    pub keep: bool,
}

/// F2.12 S4: a card's holes in order, from its comments: `<!-- Input: S[keep logo] | Tier S | hint -->`.
/// Key, label, hint; brackets are flags. A repeated key (case-insensitive) is dropped.
pub fn card_fields(svg: &[u8]) -> Vec<Field> {
    let text = String::from_utf8_lossy(svg);
    let mut out: Vec<Field> = Vec::new();
    for rest in text.split("<!--").filter_map(|chunk: &str| {
        chunk
            .strip_prefix(" Input:")
            .or_else(|| chunk.strip_prefix("Input:"))
    }) {
        let Some(decl) = rest.split("-->").next() else {
            continue;
        };
        // Three parts at most: the hint keeps any bar it contains.
        let mut parts = decl.splitn(3, '|');
        let head = parts.next().unwrap_or_default().trim();
        if head.is_empty() {
            continue;
        }
        let mut field = Field {
            key: String::new(),
            label: parts.next().unwrap_or_default().trim().to_string(),
            hint: parts.next().unwrap_or_default().trim().to_string(),
            value: String::new(),
            logo: false,
            keep: false,
        };

        let key = match head.find('[') {
            Some(at) => {
                for flag in head[at..]
                    .trim_matches(|c| c == '[' || c == ']')
                    .split([',', ' '])
                {
                    match flag.trim().to_lowercase().as_str() {
                        "keep" => field.keep = true,
                        "logo" => field.logo = true,
                        _ => {}
                    }
                }
                head[..at].trim()
            }
            None => head,
        };
        if key.is_empty() {
            continue;
        }
        field.key = key.to_string();
        if field.label.is_empty() {
            field.label = key.to_string();
        }
        if out
            .iter()
            .any(|seen| seen.key.eq_ignore_ascii_case(&field.key))
        {
            continue;
        }
        out.push(field);
    }
    out
}

/// §G: the path with the form's answers on it, read by `cut_cards::split_path`; blank values write nothing (§5).
/// Existing keys are replaced in place, new ones follow in declared order.
pub fn answer_path(path: &str, answers: &[(String, String)]) -> String {
    let mut split = crate::cut_cards::split_path(path);
    for (key, value) in answers {
        let value = value.trim();
        if key.is_empty() || value.is_empty() {
            continue;
        }
        match split
            .args
            .iter_mut()
            .find(|(known, _)| known.eq_ignore_ascii_case(key))
        {
            Some(slot) => slot.1 = value.to_string(),
            None => split.args.push((key.clone(), value.to_string())),
        }
    }
    crate::cut_cards::join_path(&split)
}

pub fn answered_holes(doc: &str, args: &[(String, String)]) -> Vec<(String, String)> {
    crate::cut_cards::holes(doc)
        .into_iter()
        .filter_map(|hole| {
            args.iter()
                .find(|(key, value)| key == &hole.name && !value.is_empty())
                .map(|(_, value)| (hole.name, value.clone()))
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Between,
    Over,
    /// On the picture as an ▨ Image overlay (F3.5); the footage runs on under it. A picture only.
    Overlay,
    /// A still filling the frame, black behind it ([`crate::cut::Fx::fill`]); its sound plays on, nothing is cut.
    Full,
}

pub const BETWEEN_LABEL: &str = "Between \u{2014} the video gets longer";
pub const BETWEEN_SILENT_LABEL: &str =
    "between the footage, which is cut open for it, and silent \u{2014} the \
                                        selection was scoped to the picture alone";

pub const OVER_LABEL: &str = "Over the footage \u{2014} replaces those seconds";

pub const OVERLAY_LABEL: &str = "Overlay \u{2014} a box on the picture";

pub const FULL_LABEL: &str = "Over the footage \u{2014} fills the frame, sound plays on";

pub fn between_offered(kind: Kind) -> bool {
    kind != Kind::Still
}

pub fn overlay_offered(kind: Kind) -> bool {
    matches!(kind, Kind::Still | Kind::Svg)
}

pub fn full_offered(kind: Kind) -> bool {
    kind == Kind::Still
}

pub fn over_offered(kind: Kind) -> bool {
    kind != Kind::Still
}

/// F2.12 S4: a sound insert is the sound; spliced, only the file's sound is in play; over, either one's.
pub fn sound_open(
    kind: Kind,
    mode: Mode,
    file_has_sound: bool,
    footage_under_has_sound: bool,
) -> bool {
    // An overlay replaces nothing: the footage's sound plays as it did, and a picture brings none.
    if matches!(kind, Kind::Audio) || matches!(mode, Mode::Overlay | Mode::Full) {
        return false;
    }
    if mode == Mode::Between {
        return file_has_sound;
    }
    file_has_sound || footage_under_has_sound
}

pub const SILENT_LABEL: &str = "Silent";
pub const KEEP_LABEL: &str = "Keep the sound under it";

pub fn tick_label(splice: bool) -> &'static str {
    if splice {
        SILENT_LABEL
    } else {
        KEEP_LABEL
    }
}

pub fn seconds_accepts(seconds: f64) -> bool {
    seconds >= MIN_SCENE_SECONDS
}

/// F2.12 S4: the Seconds entry as one answer; not a number keeps `last`, under the floor is refused (as F3.8 S5).
pub fn seconds_answer(text: &str, last: f64) -> Result<f64, String> {
    match text.trim().replace(',', ".").parse::<f64>() {
        Ok(seconds) if seconds.is_finite() && seconds_accepts(seconds) => Ok(seconds),
        Ok(seconds) if seconds.is_finite() => Err(too_short(seconds)),
        _ => Ok(last),
    }
}

pub fn too_short(seconds: f64) -> String {
    format!(
        "an insert of {seconds:.2} s is shorter than the shortest one this form takes ({MIN_SCENE_SECONDS:.1} s)"
    )
}

#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub segs: Vec<Seg>,
    pub how: String,
    pub status: String,
}

/// F2.12 S5: BETWEEN is one segment with `s == e` and a `dur`; OVER takes the seconds as － Remove would, one
/// piece per kept stretch and no `dur`; a sound goes over kept footage. `silent` is [`Seg::mute`].
pub fn place(
    cut: &mut Cut,
    path: &str,
    at: f64,
    mode: Mode,
    length: f64,
    silent: bool,
) -> Result<Placed, String> {
    let was = cut_screen::cut_seconds(cut);
    if kind(path) == Kind::Audio {
        return place_sound(cut, path, at, length, was);
    }
    if matches!(mode, Mode::Overlay | Mode::Full) {
        return Err(OVERLAY_IS_AN_EFFECT.to_string());
    }
    let card = if mode == Mode::Between {
        Seg {
            s: at,
            e: at,
            ins: path.to_string(),
            dur: length,
            mute: silent,
            ..Default::default()
        }
    } else {
        Seg {
            s: at,
            e: at + length,
            ins: path.to_string(),
            mute: silent,
            ..Default::default()
        }
    };
    // `\` in a literal swallows the newline and indent.
    let how = match mode {
        Mode::Between if silent => BETWEEN_SILENT_LABEL,
        Mode::Between => "between the footage, which is cut open for it",
        _ => "over the footage \u{2014} drag its edges to retime it",
    }
    .to_string();

    let segs = if mode == Mode::Between {
        cut.segs.push(card.clone());
        cut.segs = crate::cut::spliced(std::mem::take(&mut cut.segs));
        vec![card]
    } else {
        if footage_stretches(cut, at, at + length).is_empty() {
            return Err(nothing_under(path, at));
        }
        lay_over_footage(cut, &card)
    };
    let now = cut_screen::cut_seconds(cut);
    // A still over the footage replaces the picture only: say that the camera's sound plays on, and where it stands.
    let status = if mode == Mode::Over && kind(path) == Kind::Still && !silent {
        over_still_status(path, at, at + length)
    } else {
        status_line(path, at, length, &how, now, was)
    };
    Ok(Placed {
        segs,
        how: how.clone(),
        status,
    })
}

pub fn nothing_under(path: &str, at: f64) -> String {
    format!(
        "the cut keeps no footage at {} \u{2014} there is nothing there for {} to play over",
        tools::mm_ss(at),
        base_name(path)
    )
}

pub fn over_still_status(path: &str, from: f64, to: f64) -> String {
    format!(
        "{} \u{2014} over {}\u{2013}{}, the camera's sound plays on \u{2014} \u{21b6} Undo takes it back",
        base_name(path),
        tools::mm_ss(from),
        tools::mm_ss(to)
    )
}

pub fn overlay_status(path: &str, from: f64, to: f64) -> String {
    format!(
        "{} \u{2014} transparent, placed as an overlay {}\u{2013}{} \u{2014} \u{21b6} Undo takes it back",
        base_name(path),
        tools::mm_ss(from),
        tools::mm_ss(to)
    )
}

pub fn laid_on_status(path: &str, from: f64, to: f64, transparent: bool) -> String {
    if transparent {
        return overlay_status(path, from, to);
    }
    format!(
        "{} \u{2014} placed as an overlay {}\u{2013}{} \u{2014} \u{21b6} Undo takes it back",
        base_name(path),
        tools::mm_ss(from),
        tools::mm_ss(to)
    )
}

pub const OVERLAY_IS_AN_EFFECT: &str =
    "an overlay is an \u{25a8} Image effect, not a scene \u{2014} it is placed on the effects lane";

/// F2.12 S5: a picture on the footage as an ▨ Image overlay from `at` for `length`, in [`crate::fx_svg::corner_box`].
pub fn overlay_effect(
    path: &str,
    at: f64,
    length: f64,
    aspect: f64,
    frame_aspect: f64,
) -> Result<crate::cut::Fx, String> {
    crate::fx_svg::apply(&crate::fx_svg::Form {
        t: at,
        dur: length,
        trans: crate::fx_text::FADE_SECONDS,
        tout: crate::fx_text::FADE_SECONDS,
        curve: crate::fx_zoom::CURVE_CHOICES[0].to_string(),
        file: path.to_string(),
        on: crate::fx_svg::corner_box(aspect, frame_aspect),
        fill: false,
    })
}

/// F2.12 S5: a sound over the kept footage, one piece per stretch with its own part of the file; none is the refusal.
fn place_sound(
    cut: &mut Cut,
    path: &str,
    at: f64,
    length: f64,
    was: f64,
) -> Result<Placed, String> {
    let to = at + length;
    let stretches = footage_stretches(cut, at, to);
    if stretches.is_empty() {
        return Err(format!(
            "the cut keeps no footage at {} \u{2014} {} is a sound, and one needs a picture under it",
            tools::mm_ss(at),
            base_name(path)
        ));
    }
    let pieces: Vec<Seg> = stretches
        .iter()
        .map(|(start, stop)| Seg {
            s: *start,
            e: *stop,
            ins: path.to_string(),
            ss: start - at,
            ..Default::default()
        })
        .collect();
    let mut out: Vec<Seg> = Vec::new();
    for seg in &cut.segs {
        if !seg.ins.is_empty() || seg.e <= at || seg.s >= to {
            out.push(seg.clone());
            continue;
        }
        if seg.s < at {
            out.push(Seg {
                s: seg.s,
                e: at,
                ..seg.clone()
            });
        }
        for piece in &pieces {
            if piece.s < seg.e && piece.e > seg.s {
                out.push(Seg {
                    cam: seg.cam,
                    ..piece.clone()
                });
            }
        }
        if seg.e > to {
            out.push(Seg {
                s: to,
                e: seg.e,
                split: false,
                ..seg.clone()
            });
        }
    }
    cut.segs = out;
    let how = if pieces.len() > 1 {
        format!(
            "over {} stretches of footage, which keep their frames",
            pieces.len()
        )
    } else {
        "over the footage, which keeps its frames \u{2014} drag its edges to retime it".to_string()
    };
    let now = cut_screen::cut_seconds(cut);
    Ok(Placed {
        segs: pieces,
        how: how.clone(),
        status: status_line(path, at, length, &how, now, was),
    })
}

/// F2.12 S5: the card over the footage, taking those seconds as － Remove would; returns one piece per kept stretch.
pub(crate) fn lay_over_footage(cut: &mut Cut, card: &Seg) -> Vec<Seg> {
    let (from, to) = (card.s, card.e);
    let stretches = footage_stretches(cut, from, to);
    let mut out: Vec<Seg> = Vec::new();
    let mut pieces: Vec<Seg> = Vec::new();
    for seg in &cut.segs {
        if !seg.ins.is_empty() || seg.e <= from || seg.s >= to {
            out.push(seg.clone());
            continue;
        }
        if seg.s < from {
            out.push(Seg {
                s: seg.s,
                e: from,
                ..seg.clone()
            });
        }
        if stretches
            .iter()
            .any(|(start, stop)| start < &seg.e && stop > &seg.s)
        {
            let mut piece = card.clone();
            piece.s = seg.s.max(from);
            piece.e = seg.e.min(to);
            // The camera it stands in for: its sound plays on under a picture, and [`take_out`] gives it back.
            piece.cam = seg.cam;
            pieces.push(piece.clone());
            out.push(piece);
        }
        if seg.e > to {
            // The footage after starts where the insert ends, unflagged, so taking the insert out joins it up again.
            out.push(Seg {
                s: to,
                e: seg.e,
                split: false,
                ..seg.clone()
            });
        }
    }
    cut.segs = out;
    pieces
}

/// F2.12 S5: §G's order; the finished length is stated, as a splice makes the video longer but not the timeline.
pub fn status_line(path: &str, at: f64, length: f64, how: &str, now: f64, was: f64) -> String {
    format!(
        "{} inserted at {} for {:.1} s, {how} \u{2014} the cut is now {} (was {}) \u{2014} \u{21b6} Undo takes it back",
        base_name(path),
        tools::mm_ss(at),
        length,
        tools::mm_ss(now),
        tools::mm_ss(was)
    )
}

pub fn base_name(path: &str) -> String {
    let file = path.split('?').next().unwrap_or_default();
    match file.rfind(['/', '\\']) {
        Some(at) => file[at + 1..].to_string(),
        None => file.to_string(),
    }
}

pub fn hold(seg: Option<&Seg>) -> bool {
    seg.is_some_and(Seg::is_insert)
}

/// F2.12 S6: by file (parameters included) and start, not index: the list may be renumbered meanwhile.
pub fn find_card(cut: &Cut, path: &str, at: f64) -> Option<usize> {
    cut.segs
        .iter()
        .position(|seg| seg.ins == path && (seg.s - at).abs() < 0.01)
}

/// §06 §2: take the insert at `index` out; a splice closes up, one laid OVER gives its seconds back to its camera.
/// `None` when `index` is not an insert.
pub fn take_out(cut: &mut Cut, index: usize) -> Option<Seg> {
    let seg = cut.segs.get(index)?.clone();
    if seg.ins.is_empty() {
        return None;
    }
    if seg.s == seg.e {
        cut.segs.remove(index);
    } else {
        cut.segs[index] = Seg {
            s: seg.s,
            e: seg.e,
            cam: seg.cam,
            ..Default::default()
        };
    }
    cut.segs = closed_up(std::mem::take(&mut cut.segs), seg.s, seg.e);
    Some(seg)
}

fn closed_up(segs: Vec<Seg>, from: f64, to: f64) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::with_capacity(segs.len());
    for seg in segs {
        if let Some(last) = out.last_mut() {
            let meets = last.e == seg.s && (seg.s == from || seg.s == to);
            let alike = last.ins.is_empty()
                && seg.ins.is_empty()
                && !seg.split
                && last.cam == seg.cam
                && last.mute == seg.mute
                && last.lane == seg.lane
                && last.rate == seg.rate;
            if meets && alike {
                last.e = seg.e;
                continue;
            }
        }
        out.push(seg);
    }
    out
}

pub fn taken_out_status(seg: &Seg) -> String {
    let back = if seg.s == seg.e {
        ""
    } else {
        " \u{2014} the footage under it is back"
    };
    format!(
        "removed {}{back} \u{2014} \u{21b6} Undo takes it back",
        insert_name(seg)
    )
}

pub fn insert_name(seg: &Seg) -> String {
    match seg.copy_seconds() {
        Some(from) => format!("the copy of {}", tools::mm_ss(from)),
        None => base_name(&seg.ins),
    }
}

pub const GONE: &str = "that card is no longer in the cut";

const NEAR_SECONDS: f64 = 0.01;

/// F2.12 S5: where a placed insert stands, so the live form's next answer replaces it instead of landing beside it.
#[derive(Debug, Clone, PartialEq)]
pub enum Placement {
    Segs { ins: String, from: f64, to: f64 },
    Overlay(Box<crate::cut::Fx>),
}

impl Placement {
    pub fn of_seg(seg: &Seg) -> Placement {
        Placement::Segs {
            ins: seg.ins.clone(),
            from: seg.s,
            to: seg.e,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Taken {
    Segs,
    Overlay(Box<crate::cut::Fx>, usize),
}

pub fn take_placement(cut: &mut Cut, placement: &Placement) -> Option<Taken> {
    match placement {
        Placement::Segs { ins, from, to } => {
            let ours = |seg: &Seg| {
                &seg.ins == ins && seg.s <= to + NEAR_SECONDS && seg.e >= from - NEAR_SECONDS
            };
            let mut took = false;
            while let Some(index) = cut.segs.iter().position(ours) {
                if take_out(cut, index).is_none() {
                    break;
                }
                took = true;
            }
            took.then_some(Taken::Segs)
        }
        Placement::Overlay(fx) => {
            let same_file =
                |effect: &crate::cut::Fx| effect.kind == fx.kind && effect.src == fx.src;
            let index = cut
                .fx
                .iter()
                .position(|effect| effect == fx.as_ref())
                .or_else(|| {
                    cut.fx
                        .iter()
                        .position(|effect| same_file(effect) && (effect.t - fx.t).abs() < 1e-3)
                })
                .or_else(|| {
                    // Moved on the band since: the one record of that file, if there is only one.
                    let mut found = cut.fx.iter().enumerate().filter(|(_, e)| same_file(e));
                    match (found.next(), found.next()) {
                        (Some((index, _)), None) => Some(index),
                        _ => None,
                    }
                })?;
            let old = cut.fx.remove(index);
            Some(Taken::Overlay(Box::new(old), index))
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub path: String,
    pub at: f64,
    pub mode: Mode,
    pub length: f64,
    pub silent: bool,
    pub aspect: f64,
    pub frame_aspect: f64,
    pub transparent: bool,
}

/// F2.12 S5: put one answer into `cut` in its mode's shape; an overlay keeps the replaced one's box and fades.
pub fn place_answer(
    cut: &mut Cut,
    answer: &Answer,
    taken: Option<&Taken>,
) -> Result<(Placement, String), String> {
    let file_kind = kind(&answer.path);
    // A still is never laid OVER as a scene: that answer fills the frame instead.
    let mode = if file_kind == Kind::Still && answer.mode == Mode::Over {
        Mode::Full
    } else {
        answer.mode
    };
    if matches!(mode, Mode::Overlay | Mode::Full) && file_kind != Kind::Audio {
        let full = mode == Mode::Full;
        let (fx, index) = match taken {
            // Re-placed in the same shape: its box, fades and start (moved on the band, perhaps) are kept.
            Some(Taken::Overlay(old, index)) if old.fill == full => (
                crate::cut::Fx {
                    dur: answer.length,
                    src: answer.path.clone(),
                    ..old.as_ref().clone()
                },
                (*index).min(cut.fx.len()),
            ),
            // Switched between the corner box and the full frame: the new shape's box, at the old start.
            Some(Taken::Overlay(old, index)) => (
                image_effect(answer, old.t, full)?,
                (*index).min(cut.fx.len()),
            ),
            _ => (image_effect(answer, answer.at, full)?, cut.fx.len()),
        };
        if full && footage_stretches(cut, fx.t, fx.t + fx.dur).is_empty() {
            // Nothing kept there: the frame it would fill is never shown.
            return Err(nothing_under(&answer.path, fx.t));
        }
        cut.fx.insert(index, fx.clone());
        let status = if full {
            crate::cut_still_frame::full_frame_status(&answer.path, fx.t, fx.t + fx.dur)
        } else {
            laid_on_status(&answer.path, fx.t, fx.t + fx.dur, answer.transparent)
        };
        return Ok((Placement::Overlay(Box::new(fx)), status));
    }
    let placed = place(
        cut,
        &answer.path,
        answer.at,
        mode,
        answer.length,
        answer.silent,
    )?;
    let placement = if mode == Mode::Between && file_kind != Kind::Audio {
        Placement::Segs {
            ins: answer.path.clone(),
            from: answer.at,
            to: answer.at,
        }
    } else {
        Placement::Segs {
            ins: answer.path.clone(),
            from: answer.at,
            to: answer.at + answer.length,
        }
    };
    Ok((placement, placed.status))
}

fn image_effect(answer: &Answer, t: f64, full: bool) -> Result<crate::cut::Fx, String> {
    if full {
        return crate::cut_still_frame::full_frame_effect(&answer.path, t, answer.length);
    }
    overlay_effect(
        &answer.path,
        t,
        answer.length,
        answer.aspect,
        answer.frame_aspect,
    )
}

pub fn edit_verb(held: bool) -> &'static str {
    if held {
        "Edit"
    } else {
        "Insert"
    }
}

pub const PREVIEW_FPS: f64 = 8.0;

/// F2.12 S7: `None` is one frame (stills, and SVGs with CSS animation but no `@keyframes`).
pub fn preview_fps(kind: Kind, animated: bool) -> Option<f64> {
    match kind {
        Kind::Video => Some(PREVIEW_FPS),
        Kind::Svg if animated => Some(PREVIEW_FPS),
        _ => None,
    }
}

pub fn frame_times(length: f64, fps: f64) -> Vec<f64> {
    if length <= 0.0 || fps <= 0.0 {
        return Vec::new();
    }
    let count = (length * fps).ceil() as usize;
    (0..count).map(|n| n as f64 / fps).collect()
}

pub fn nearest_rendered(times: &[f64], t: f64) -> Option<f64> {
    // Rank by absolute difference: a signed 0.0 - 0.34 would rank first for being negative.
    times
        .iter()
        .copied()
        .min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs()))
}

pub const TEXTURE_CAP: usize = 48;

pub fn preview_width(width: u32) -> u32 {
    width.min(PREVIEW_WIDTH)
}

pub const PREVIEW_WIDTH: u32 = 960;

/// F2.12 S7: a card's frames, no sound. The scale needs a literal `-2` for the aspect and escaped commas in `if()`.
pub fn ffmpeg_frames_argv(
    ffmpeg: &str,
    path: &str,
    fps: Option<f64>,
    width: u32,
    out: &str,
) -> Vec<String> {
    let cap = preview_width(width);
    let mut args = vec![
        ffmpeg.to_string(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-i".into(),
        path.to_string(),
        "-an".into(),
    ];
    args.push("-vf".into());
    let scale = format!("scale=if(gte(iw\\,{cap})\\,{cap}\\,iw):-2");
    args.push(match fps {
        Some(rate) => format!("fps={rate:.6},{scale}"),
        None => scale,
    });
    if fps.is_none() {
        // A still has no clock: one frame, not a strip of identical ones.
        args.push("-frames:v".into());
        args.push("1".into());
    }
    // Explicit image2/png: ffmpeg needs a recognisable output name to pick a muxer.
    args.push("-f".into());
    args.push("image2".into());
    args.push("-c:v".into());
    args.push("png".into());
    args.push(out.to_string());
    args
}

pub fn ffmpeg_frames(ffmpeg: &str, path: &str, fps: f64, width: u32, out: &str) -> Vec<String> {
    ffmpeg_frames_argv(ffmpeg, path, Some(fps), width, out)
}

pub fn held_status(card: &str) -> String {
    format!(
        "{} \u{2014} the footage is held while it plays",
        base_name(card)
    )
}

#[derive(Debug, Clone, PartialEq)]
pub struct FormPlan {
    pub kind: Kind,
    pub seconds: f64,
    pub mode: Mode,
    pub overlay_shown: bool,
    pub full_shown: bool,
    pub over_shown: bool,
    pub between_shown: bool,
    pub sound_shown: bool,
    pub sound_label: &'static str,
    pub fields: Vec<Field>,
    pub values: Vec<(String, String)>,
}

pub fn form_plan_with(
    path: &str,
    selection: Option<&Selection>,
    file_seconds: Option<f64>,
    file_has_sound: bool,
    footage_under_has_sound: bool,
    transparent: Option<bool>,
) -> FormPlan {
    let file_kind = kind(path);
    let (_, selected) = default_modes(selection);
    let mode = default_mode(file_kind, transparent, selection);
    // A still has no seconds of its own, whatever a prober says of a gif's frames.
    let own = if file_kind == Kind::Still {
        None
    } else {
        file_seconds
    };
    let seconds = selected.unwrap_or_else(|| default_length(own));
    FormPlan {
        kind: file_kind,
        seconds,
        mode,
        overlay_shown: overlay_offered(file_kind),
        full_shown: full_offered(file_kind),
        over_shown: over_offered(file_kind),
        between_shown: between_offered(file_kind),
        sound_shown: sound_open(file_kind, mode, file_has_sound, footage_under_has_sound),
        sound_label: tick_label(mode == Mode::Between),
        fields: Vec::new(),
        values: crate::cut_cards::split_path(path).args,
    }
}

pub fn playhead_advance(held: bool, elapsed: f64, rate: f64) -> f64 {
    if held {
        0.0
    } else {
        elapsed * rate
    }
}

pub fn add_logos(existing: &str, picked: &[std::path::PathBuf], project: &Path) -> String {
    let mut items: Vec<String> = existing
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect();
    for path in picked {
        let written = path
            .strip_prefix(project)
            .map(|inside| inside.display().to_string())
            .unwrap_or_else(|_| path.display().to_string());
        items.push(written);
    }
    items.join(", ")
}
