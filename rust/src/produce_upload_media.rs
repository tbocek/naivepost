//! F5.6 S3/S6: the pixels behind the image row — an entry resolved to a file, cropped to the video's shape, and
//! the data URL the sd.cpp body carries ("base cropped, references raw").

use std::path::{Path, PathBuf};

use crate::produce_details as details;
use crate::produce_upload_frames as spread;
use crate::project::Publish;

/// `NAIVEPOST_FFMPEG` when set and non-empty, else the settings box, else the name itself.
pub fn ffmpeg_program() -> String {
    let pointed = std::env::var("NAIVEPOST_FFMPEG").unwrap_or_default();
    if !pointed.trim().is_empty() {
        return pointed.trim().to_string();
    }
    let program = crate::settings::from_environment()
        .map(|paths| crate::settings::read(&paths).unwrap_or_default().ffmpeg)
        .unwrap_or_default()
        .trim()
        .to_string();
    if program.trim().is_empty() {
        return crate::produce_exec::FFMPEG.to_string();
    }
    program
}

/// The extension is the only claim available; every frame Prepare writes is a `.jpg`.
fn mime_of(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        _ => "image/jpeg",
    }
}

/// `frame:<seconds>` resolves through `frames`, the rest through [`crate::layout::resolve`]; `None` when not there.
pub fn entry_file(
    tree: &crate::layout::Tree,
    entry: &str,
    frames: &[(f64, PathBuf)],
) -> Option<PathBuf> {
    if let Some(named) = details::frame_line(entry) {
        // `clip n +s` is the moment its seconds add up to, so one rule serves both.
        let at = details::frame_moment(named, &[])?;
        let (_, path) = frames.iter().min_by(|(a, _), (b, _)| {
            (a - at)
                .abs()
                .partial_cmp(&(b - at).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })?;
        return path.is_file().then(|| path.clone());
    }
    let written = entry.trim();
    if written.is_empty() {
        return None;
    }
    let path = crate::layout::resolve(tree.dir(), tree.dir(), written);
    path.is_file().then_some(path)
}

pub fn data_url(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.is_empty() {
        return None;
    }
    Some(format!(
        "data:{};base64,{}",
        mime_of(path),
        crate::checks::base64(&bytes)
    ))
}

/// Scaled to cover `wide`x`high`, then trimmed to it centred on `crop` (a fraction of each axis, §5's `Crop`).
pub fn crop_args(from: &Path, to: &Path, crop: (f64, f64), wide: u32, high: u32) -> Vec<String> {
    vec![
        "-y".into(),
        "-i".into(),
        from.display().to_string(),
        "-vf".into(),
        crop_filter(crop, wide, high),
        "-frames:v".into(),
        "1".into(),
        to.display().to_string(),
    ]
}

/// Scale first: `crop` is a fraction of the source, and cropping to the draw size fails on a narrower frame.
/// One unquoted argument: a quote inside `-vf` reads as a separator, and no shell sits between.
pub fn crop_filter(crop: (f64, f64), wide: u32, high: u32) -> String {
    let cx = crop.0.clamp(0.0, 1.0);
    let cy = crop.1.clamp(0.0, 1.0);
    format!("scale={wide}:{high}:force_original_aspect_ratio=increase,crop={wide}:{high}:(iw-{wide})*{cx:.4}:(ih-{high})*{cy:.4}")
}

pub fn crop_to_shape(
    from: &Path,
    out: &Path,
    crop: (f64, f64),
    wide: u32,
    high: u32,
    mut log: impl FnMut(&str),
) -> Result<(), String> {
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|why| format!("{}: {why}", dir.display()))?;
    }
    let owned = crop_args(from, out, crop, wide, high);
    let args: Vec<&str> = owned.iter().map(String::as_str).collect();
    crate::subprocess::run(&ffmpeg_program(), &args, &mut log).map(|_| ())
}

/// Written to a scratch file beside the pictures so the crop that went out can be inspected.
pub fn cropped_data_url(
    from: &Path,
    scratch: &Path,
    crop: (f64, f64),
    wide: u32,
    high: u32,
    log: impl FnMut(&str),
) -> Option<String> {
    match crop_to_shape(from, scratch, crop, wide, high, log) {
        Ok(()) => data_url(scratch),
        // Said where a person reads; the base goes uncropped, since the wrong shape still shows the server the video.
        Err(why) => {
            crate::ui::window::log_line(&why);
            data_url(from)
        }
    }
}

/// `base` is `None` when nothing in the row exists (§S6: "drawn from the instruction alone").
#[derive(Debug, Default, PartialEq)]
pub struct Sent {
    pub base: Option<String>,
    pub urls: Vec<String>,
    pub base_name: String,
    pub crop_percent: u32,
    pub centre: (f64, f64),
    pub skipped: Vec<String>,
}

pub fn request_images(
    tree: &crate::layout::Tree,
    publish: &Publish,
    frames: &[(f64, PathBuf)],
    wide: u32,
    high: u32,
    mut log: impl FnMut(&str),
) -> Sent {
    let scratch = tree.publish_dir().join("base-cropped.png");
    let crop = (publish.crop.x, publish.crop.y);
    let mut urls: Vec<String> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    let mut base_name = String::new();
    let mut base_url: Option<String> = None;
    let mut base_source: Option<PathBuf> = None;
    for (index, entry) in publish.frames.iter().enumerate() {
        let Some(file) = entry_file(tree, entry, frames) else {
            log(&details::reference_skipped_log(entry));
            skipped.push(entry.clone());
            continue;
        };
        if index == 0 {
            base_name = crate::cut_insert::base_name(&file.display().to_string());
            base_source = Some(file.clone());
            base_url = cropped_data_url(&file, &scratch, crop, wide, high, &mut log);
            if base_url.is_none() {
                skipped.push(entry.clone());
                continue;
            }
            urls.extend(base_url.clone());
            continue;
        }
        match data_url(&file) {
            Some(url) => urls.push(url),
            None => {
                log(&details::reference_skipped_log(entry));
                skipped.push(entry.clone());
            }
        }
    }
    let percent = match &base_source {
        Some(source) => crop_percent_of(source, (wide, high)),
        None => 100,
    };
    Sent {
        base: base_url,
        urls,
        base_name,
        crop_percent: percent,
        centre: crop,
        skipped,
    }
}

fn ratio_of(shape: (u32, u32)) -> (u32, u32) {
    let (wide, high) = (shape.0.max(1), shape.1.max(1));
    let gcd = (1..=wide.min(high))
        .rev()
        .find(|d| wide % d == 0 && high % d == 0)
        .unwrap_or(1);
    (wide / gcd, high / gcd)
}

/// A 4:3 frame cropped to 16:9 keeps three quarters; no probe answers 100 ("nothing was trimmed"), never a guess.
pub fn crop_percent_of(source_file: &Path, shape: (u32, u32)) -> u32 {
    let Some(source) = crate::produce_probe::size_of(source_file) else {
        return 100;
    };
    let source_ratio = f64::from(source.0.max(1)) / f64::from(source.1.max(1));
    let (rw, rh) = ratio_of(shape);
    let want = f64::from(rw) / f64::from(rh);
    let kept = if source_ratio >= want {
        want / source_ratio
    } else {
        1.0
    };
    ((kept * 100.0).round() as u32).clamp(1, 100)
}

/// §F5.6 S3: "the nearest frame, cropped to the video's shape, IS the thumbnail".
pub fn write_own_picture(
    tree: &crate::layout::Tree,
    publish: &Publish,
    frames: &[(f64, PathBuf)],
    wide: u32,
    high: u32,
    log: impl FnMut(&str),
) -> Result<(), String> {
    let entry = publish
        .frames
        .first()
        .cloned()
        .or_else(|| spread::spread_rows(&[]).first().cloned())
        .ok_or("no frame to take as the thumbnail")?;
    let file = entry_file(tree, &entry, frames)
        .ok_or_else(|| format!("{entry} is not a picture this session has"))?;
    crop_to_shape(
        &file,
        &tree.thumbnail_plain_png(),
        (publish.crop.x, publish.crop.y),
        wide,
        high,
        log,
    )?;
    std::fs::copy(tree.thumbnail_plain_png(), tree.thumbnail_png())
        .map(|_| ())
        .map_err(|why| format!("{}: {why}", tree.thumbnail_png().display()))
}

/// mjpeg's 2..31, lower is better: linear in the useful band and clamped (92 asks for 2, 40 for 12).
pub fn q_v_of_quality(quality: u32) -> u32 {
    let rung = 2u32.saturating_add(60u32.saturating_sub(quality.min(100)) / 5);
    rung.clamp(2, 31)
}

pub fn jpeg_args(png: &Path, out: &Path, quality: u32) -> Vec<String> {
    vec![
        "-y".into(),
        "-i".into(),
        png.display().to_string(),
        "-frames:v".into(),
        "1".into(),
        "-q:v".into(),
        q_v_of_quality(quality).to_string(),
        out.display().to_string(),
    ]
}

/// §F5.7: each rung of [`crate::produce_runs::JPEG_QUALITIES`] into `out` until one fits; the file left is that rung.
/// The weights of the rungs encoded, best first; a failed rung contributes the last good weight, never a free win.
pub fn jpeg_ladder(
    png: &Path,
    out: &Path,
    qualities: &[u32],
    mut log: impl FnMut(&str),
) -> Vec<u64> {
    let mut sizes: Vec<u64> = Vec::with_capacity(qualities.len());
    let mut last = 0u64;
    for quality in qualities {
        let args = jpeg_args(png, out, *quality);
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        if crate::subprocess::run(&ffmpeg_program(), &refs, &mut log).is_ok() {
            last = out.metadata().map(|meta| meta.len()).unwrap_or(0);
        }
        sizes.push(last);
        if last <= crate::produce_runs::JPEG_MAX_BYTES {
            break;
        }
    }
    sizes
}

/// The extracted frames the cut shows (05 F2.10): inside a kept scene only its camera's (`Seg::cam`), per the Cut
/// page's rows ([`crate::timeline::rows_for`]); outside every scene, every camera's.
pub fn shown_frames(
    cut: &crate::cut::Cut,
    cameras: &[(String, Vec<(f64, PathBuf)>)],
) -> Vec<(f64, PathBuf)> {
    let spans: Vec<crate::timeline::Recording> = cameras
        .iter()
        .map(|(stem, frames)| crate::timeline::Recording {
            base: stem.clone(),
            start: frames.first().map_or(0.0, |(at, _)| *at),
            end: frames.last().map_or(0.0, |(at, _)| *at),
        })
        .collect();
    let rows = crate::timeline::rows_for(&spans, cut);
    let mut scenes: Vec<(f64, f64, usize)> = cut
        .segs
        .iter()
        .filter(|seg| !seg.is_insert() && seg.e > seg.s)
        .map(|seg| (seg.s, seg.e, seg.cam.max(0) as usize))
        .collect();
    scenes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let shown_row = |at: f64| -> Option<usize> {
        let after = scenes.partition_point(|(s, _, _)| *s <= at);
        let (_, e, row) = *scenes.get(after.checked_sub(1)?)?;
        (at < e && rows.contains(&row)).then_some(row)
    };
    let mut out: Vec<(f64, PathBuf)> = Vec::new();
    for ((_, frames), on) in cameras.iter().zip(&rows) {
        out.extend(
            frames
                .iter()
                .filter(|(at, _)| shown_row(*at).is_none_or(|row| row == *on))
                .cloned(),
        );
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

pub fn frame_files(listed: &[(f64, PathBuf)]) -> Vec<(f64, PathBuf)> {
    let mut out: Vec<(f64, PathBuf)> = Vec::with_capacity(listed.len());
    for (moment, path) in listed {
        if !out.iter().any(|(seen, _)| (seen - moment).abs() < 0.001) {
            out.push((*moment, path.clone()));
        }
    }
    out
}

/// `(session seconds, path)`, oldest first, by Prepare's naming; `zero` is [`crate::frames_run::session_zero`].
pub fn listed_frames(dir: &Path, zero: f64) -> Vec<(f64, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<(f64, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let stem = path.file_stem()?.to_str()?;
            crate::clock::frame_session_seconds(stem, zero).map(|seconds| (seconds, path))
        })
        .collect();
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    out
}
