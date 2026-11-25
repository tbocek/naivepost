use std::path::{Path, PathBuf};

use crate::cut::{Cut, Seg};
use crate::cut_insert::{self, Kind};
use crate::subprocess;
use crate::ui::cut_page_state::{CutPage, PAGE as CUT_PAGE};

/// Resolved off `PATH` like every other tool the app runs.
pub const FFMPEG: &str = "ffmpeg";

/// §I `insFilmMax`: the frame folder one card gets.
pub fn frame_dir(root: &Path, card_path: &str) -> PathBuf {
    // The WHOLE path including its `?holes`: `tier.svg?S=Dust II` and `…Dust III` are two boards, one file name.
    let stamp: String = card_path
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    root.join("cache").join("preview-cards").join(stamp)
}

/// An empty Settings box means this plain name off PATH (§5's ffmpeg row).
pub const FFPROBE: &str = "ffprobe";

pub fn probe_seconds(ffprobe: &str, path: &str) -> Option<f64> {
    let out = subprocess::run(
        ffprobe,
        &[
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
            path,
        ],
        &mut |_line: &str| {},
    )
    .ok()?;
    out.trim().parse::<f64>().ok().filter(|s| *s > 0.0)
}

/// A still has no clock, so no rate (`cut_insert::ffmpeg_frames_argv` with `fps: None`).
pub fn ffmpeg_one_frame(ffmpeg: &str, path: &str, out: &str) -> Vec<String> {
    cut_insert::ffmpeg_frames_argv(ffmpeg, path, None, PREVIEW_WIDTH, out)
}

/// Oldest first: ffmpeg's sequence numbers sort in time order, so a re-open costs no ffmpeg run.
pub fn rendered_frames(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("frame") && n.ends_with(".img"))
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// Padded to nine digits so a lexical sort is a time sort; `-f image2 -c:v png` means no extension is needed.
pub const FRAME_PATTERN: &str = "frame%09d.img";

/// §I `insPreviewW`.
pub const PREVIEW_WIDTH: u32 = cut_insert::PREVIEW_WIDTH;

pub fn frame_second(path: &Path, fps: f64) -> Option<f64> {
    let digits: String = path
        .file_name()?
        .to_str()?
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    let index: usize = digits.parse::<usize>().ok()?.checked_sub(1)?;
    (fps > 0.0).then(|| index as f64 / fps)
}

pub fn render_card(
    ffmpeg: &str,
    card_path: &str,
    kind: Kind,
    animated: bool,
    length: f64,
    dir: &Path,
    log: &mut dyn FnMut(&str),
) -> Result<Vec<PathBuf>, String> {
    let existing = rendered_frames(dir);
    if !existing.is_empty() {
        return Ok(existing);
    }
    if std::fs::create_dir_all(dir).is_err() {
        return Err(format!("cannot make the preview folder {}", dir.display()));
    }
    let pattern = dir.join(FRAME_PATTERN);
    match cut_insert::preview_fps(kind, animated) {
        Some(fps) => {
            let wanted = cut_insert::frame_times(length, fps)
                .into_iter()
                .take(cut_insert::TEXTURE_CAP)
                .count();
            let args = cut_insert::ffmpeg_frames(
                ffmpeg,
                card_path,
                fps,
                PREVIEW_WIDTH,
                &pattern.to_string_lossy(),
            );
            let args: Vec<&str> = args.iter().map(String::as_str).skip(1).collect();
            subprocess::run(ffmpeg, &args, log).map_err(|err| fold_hint(card_path, err))?;
            keep_first(&rendered_frames(dir), wanted, card_path)
        }
        None => {
            // A still: one frame at 0 s.
            let args = ffmpeg_one_frame(ffmpeg, card_path, &pattern.to_string_lossy());
            let args: Vec<&str> = args.iter().map(String::as_str).skip(1).collect();
            subprocess::run(ffmpeg, &args, log).map_err(|err| fold_hint(card_path, err))?;
            keep_first(&rendered_frames(dir), 1, card_path)
        }
    }
}

/// Keep only what ffmpeg really wrote; none at all is the refusal.
fn keep_first(on_disk: &[PathBuf], wanted: usize, card_path: &str) -> Result<Vec<PathBuf>, String> {
    let frames: Vec<PathBuf> = on_disk.iter().take(wanted).cloned().collect();
    if frames.is_empty() {
        return Err(format!(
            "{FFMPEG} wrote no preview frame for {card_path} \u{2014} the panel shows nothing from it"
        ));
    }
    Ok(frames)
}

/// "Failure is specific and local": the refusal names WHICH card.
fn fold_hint(card_path: &str, err: String) -> String {
    format!("{}: {err}", cut_insert::base_name(card_path))
}

/// A SPLICED card (`s == e`) is asked for as `s .. s + dur`; an overwriting one owns its span.
pub fn card_under(cut_: &Cut, t: f64) -> Option<&Seg> {
    cut_.segs.iter().find(|seg| {
        !seg.ins.is_empty()
            && if seg.is_insert() {
                t >= seg.s && t < seg.s + seg.dur
            } else {
                t >= seg.s && t < seg.e
            }
    })
}

pub fn set_card_snapshot_dir(dir: &std::path::Path) {
    CUT_PAGE.with(
        |CutPage {
             snapshot_cards_dir: slot,
             ..
         }| *slot.borrow_mut() = Some(dir.to_path_buf()),
    );
}

/// The project's preview folder beside the session; with no folder open, beside the temp root.
pub fn frame_dir_for(card_path: &str) -> PathBuf {
    let root = crate::ui::line_root().or_else(|| {
        CUT_PAGE.with(
            |CutPage {
                 snapshot_cards_dir: slot,
                 ..
             }| slot.borrow().clone(),
        )
    });
    match root {
        Some(root) => frame_dir(&root, card_path),
        None => std::env::temp_dir().join("naivepost-preview"),
    }
}

/// `None` when the line is on footage, so the caller shows the session's own frame.
pub fn show_card_frame(cut_: &Cut, t: f64) -> Option<CardFrame> {
    // A spliced card costs no session time, so the picture stands while the wall clock runs: `held`.
    let card = card_under(cut_, t)?;
    let dir = frame_dir_for(&card.ins);
    let kind = cut_insert::kind(&card.ins);
    let animated = svg_is_animated(Path::new(card.ins.split(['?']).next().unwrap_or_default()));
    let length = card.dur.max(card.e - card.s);
    // On a worker (§03-shell §1): a line move never waits on ffmpeg; until frames land the panel keeps what is up.
    let ins = card.ins.clone();
    let render_dir = dir.clone();
    let rendered = match crate::ui::cut_picture_cache::card_frames(&dir, move || {
        render_card(
            FFMPEG,
            &ins,
            kind,
            animated,
            length,
            &render_dir,
            &mut |_| {},
        )
    }) {
        crate::ui::cut_picture_cache::Card::Ready(paths) => paths,
        crate::ui::cut_picture_cache::Card::Coming => {
            return Some(CardFrame {
                path: PathBuf::new(),
                held: card.is_insert(),
            })
        }
        crate::ui::cut_picture_cache::Card::Failed => return None,
    };
    let rate = cut_insert::preview_fps(kind, animated).unwrap_or(1.0);
    let inside = if card.is_insert() {
        (t - card.s).clamp(0.0, card.dur)
    } else {
        t - card.s
    };
    // The nearest of the ladder really on disk — never a frame ffmpeg did not write.
    let seconds: Vec<f64> = rendered
        .iter()
        .filter_map(|path| frame_second(path, rate))
        .collect();
    let want = cut_insert::nearest_rendered(&seconds, inside)?;
    let path = rendered
        .iter()
        .find(|path| frame_second(path, rate) == Some(want))
        .cloned()?;
    Some(CardFrame {
        path,
        held: card.is_insert(),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct CardFrame {
    pub path: PathBuf,
    pub held: bool,
}

/// F2.12 S7: with the line on a card, its nearest frame and the held-footage sentence; `None` on footage.
pub fn card_frame(cut_: &Cut, t: f64) -> Option<(PathBuf, Option<String>)> {
    let shown = show_card_frame(cut_, t)?;
    let card = card_under(cut_, t)?;
    Some((
        shown.path,
        shown.held.then(|| cut_insert::held_status(&card.ins)),
    ))
}

/// The card's hearing answer for this second; `ui::window::apply_mix` asks it, so sound and frame share a rule.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardHearing {
    pub own_sound: bool,
    pub footage_held: bool,
}

pub fn card_hearing(cut_: &Cut, t: f64) -> Option<CardHearing> {
    let card = card_under(cut_, t)?;
    Some(CardHearing {
        own_sound: card_sound(card),
        footage_held: footage_held_while_card(card),
    })
}

/// Whether an SVG animates: a `@keyframes` block or an `<animate>` tag. A still card renders one frame.
pub fn svg_is_animated(file: &Path) -> bool {
    std::fs::read_to_string(file)
        .map(|doc| doc.contains("@keyframes") || doc.contains("<animate"))
        .unwrap_or(false)
}

/// F2.12 S7 (`card sound is its own pipeline`).
pub fn card_sound(seg: &Seg) -> bool {
    !seg.mute && matches!(cut_insert::kind(&seg.ins), Kind::Video | Kind::Audio)
}

/// Muted while a spliced card holds the tape; left alone under an overwriting one.
pub fn footage_held_while_card(seg: &Seg) -> bool {
    seg.is_insert()
}

pub fn card_hold_advance(seg: Option<&Seg>, elapsed: f64, rate: f64) -> f64 {
    cut_insert::playhead_advance(seg.is_some_and(|s| s.is_insert()), elapsed, rate)
}

/// The card's whole S7 answer for one second, with the tick's advance.
#[derive(Debug, Clone, PartialEq)]
pub struct CardTick {
    pub frame: PathBuf,
    /// The card's name and the fact the footage is held (spliced only).
    pub status: Option<String>,
    /// Zero while a spliced card plays.
    pub advance: f64,
    pub own_sound: bool,
}

pub fn card_tick(cut_: &Cut, t: f64, elapsed: f64, rate: f64) -> Option<CardTick> {
    let card = card_under(cut_, t)?;
    let hearing = card_hearing(cut_, t)?;
    Some(CardTick {
        status: footage_held_while_card(card).then(|| cut_insert::held_status(&card.ins)),
        advance: card_hold_advance(Some(card), elapsed, rate),
        own_sound: hearing.own_sound,
        // The tick asks only the arithmetic; an empty path means "the panel already has it".
        frame: PathBuf::new(),
    })
}
