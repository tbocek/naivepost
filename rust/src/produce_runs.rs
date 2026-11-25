//! F5.7 Page runs (`spec/08-produce.md` §F5.7): what each press asks the models for and leaves alone.
//! A picture is the only expensive thing, so a redraw keeps the words and a re-word keeps the picture.

use crate::project::{Container, Produce, TitleBox};

pub const DRAW_AGAIN_LOG: &str =
    "publish: making the thumbnail again — one LLM call for the picture (a frame, or one sd.cpp call), title and description kept";

pub const REDRAW_NO_CUT: &str =
    "no cut yet \u{2014} the thumbnail is drawn from the cut's own frames";

pub const REDRAW_DONE: &str = "thumbnail drawn \u{2014} \u{25b6} renders the video";

pub const REDRAW_TAKEN: &str =
    "thumbnail taken from the video, nothing drawn \u{2014} \u{25b6} renders the video";

pub const REWORD_NO_CUT: &str = crate::cut::NO_CUT_YET;

pub const REWORD_DONE: &str = "title and description rewritten \u{2014} \u{25b6} renders the video";

pub fn taken_log(file: &str) -> String {
    let base = file.rsplit('/').next().unwrap_or(file);
    format!(
        "thumbnail taken from {base} \u{2014} the words are printed on it; \u{21bb} draws over it"
    )
}

/// §F5.7: both runs end through one path; a stop is reported apart from a failure.
pub fn ending(what: &str, done: &str, ok: bool, stopped: bool) -> String {
    if ok {
        return done.to_string();
    }
    if stopped {
        return format!("{what} stopped");
    }
    format!("{what} failed \u{2014} see log")
}

pub fn exported_log(path: &str, bytes: u64) -> String {
    format!(">>> exported {path} ({})", human_size(bytes))
}

pub const SAVE_NO_VIDEO: &str = "nothing to save yet \u{2014} \u{25b6} renders the video first";

/// A whole-video copy is slow enough that silence reads as a hang.
pub fn saving_log(file: &str) -> String {
    format!("saving {file}\u{2026}")
}

pub fn saved_log(file: &str, bytes: u64) -> String {
    format!("saved {file} \u{2014} {}", human_size(bytes))
}

pub(crate) fn human_size(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    let mib = bytes as f64 / MIB;
    if mib >= 10.0 || bytes.is_multiple_of(1024 * 1024) {
        format!("{} MiB", mib as u64)
    } else {
        format!("{mib:.1} MiB")
    }
}

/// S6: the first rung of [`JPEG_QUALITIES`] that fits, else the last attempt (§F5.7 writes it over the cap).
pub fn jpeg_rung(sizes: &[u64]) -> Option<usize> {
    if sizes.is_empty() {
        return None;
    }
    match sizes.iter().position(|bytes| *bytes <= JPEG_MAX_BYTES) {
        Some(rung) => Some(rung),
        None => Some(sizes.len() - 1),
    }
}

pub const REWORD_LOG: &str = "publish: rewriting the title and description — one LLM call";

pub const WIDTH: u32 = 1920;

/// Round down to even: 4:2:0 chroma needs it, and rounding up would exceed `WIDTH`.
pub(crate) fn even(side: u32) -> u32 {
    side - side % 2
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reprint {
    pub box_px: (u32, u32, u32, u32),
    pub size: f64,
    pub lines: Vec<String>,
    pub sd_calls: usize,
}

/// S5: no model call; the box is a fraction of the picture, in pixels here (preview and export share the draw).
pub fn reprint(words: &str, box_: TitleBox) -> Reprint {
    let band = crate::fx_text::Box_ {
        cx: box_.cx,
        cy: box_.cy,
        wf: box_.wf,
        hf: box_.hf,
    };
    let (x, y, wide, high) = band.to_px(f64::from(WIDTH), f64::from(HEIGHT));
    let (size, lines) = crate::fx_text::fit(words, wide, high);
    Reprint {
        box_px: (x as u32, y as u32, wide as u32, high as u32),
        size,
        lines,
        sd_calls: 0,
    }
}

pub const HEIGHT: u32 = 1080;

/// Best first; quality drops because the size is already right. The last attempt is written even if it does not fit.
pub const JPEG_QUALITIES: [u32; 5] = [92, 85, 75, 60, 40];

pub const JPEG_RETRY_LIMIT: usize = 3;

pub const JPEG_MAX_BYTES: u64 = 2 * 1024 * 1024;

/// S6: YouTube refuses above [`JPEG_MAX_BYTES`] silently, so the refusal happens here.
pub fn jpeg_target(bytes: u64) -> Result<(), String> {
    if bytes <= JPEG_MAX_BYTES {
        return Ok(());
    }
    let tried = JPEG_QUALITIES[..JPEG_RETRY_LIMIT]
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join("/");
    let mib = JPEG_MAX_BYTES / (1024 * 1024);
    Err(format!(
        "JPEG exceeds {mib} MiB after {tried} — check the sd.cpp encoder"
    ))
}

pub const EXPORT_NO_PICTURE: &str =
    "nothing to export yet — draw a thumbnail, or use one of the images";

pub fn export_default(project_name: &str) -> String {
    format!("{project_name}-thumbnail.jpg")
}

pub const EXPORT_SUFFIX: &str = ".jpg";

/// §F5.7 "extension forced to `.jpg`"; a name whose only dot is first (`.thumbs`) gets it appended.
pub fn force_suffix(name: &str, suffix: &str) -> String {
    match name.rfind('.') {
        Some(dot) if dot > 0 => format!("{}{suffix}", &name[..dot]),
        _ => format!("{name}{suffix}"),
    }
}

pub fn save_default(project_name: &str, container: Container) -> String {
    format!("{project_name}.{}", container_name(container))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub from: String,
    /// [`crate::produce_stamp`] reads the file ▶ wrote, so a copy elsewhere leaves the video up to date.
    pub copy_is_source: bool,

    pub log: String,
}

/// S7: refused while a render runs (a half-written file would look finished).
pub fn copy_plan(video: &str, _to: &str, running: bool, bytes: u64) -> Result<Copy, String> {
    if running {
        return Err("finish the render first".to_string());
    }
    Ok(Copy {
        from: video.to_string(),
        copy_is_source: false,
        log: format!("copy written — {} MiB copied", mib(bytes)),
    })
}

fn mib(bytes: u64) -> u64 {
    bytes / (1024 * 1024)
}

pub fn transcode_started(file: &str, settings: &Produce) -> String {
    format!(
        "transcode started — {file}, {}/{}, {}",
        container_name(settings.container),
        codec_name(settings.codec),
        resolution_name(settings.resolution)
    )
}

/// Beside the file, extension kept so ffmpeg picks the same container (`final.mp4` -> `final.transcoding.mp4`).
pub fn transcode_scratch(video: &str) -> String {
    let path = std::path::Path::new(video);
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("final");
    let name = match path.extension().and_then(|ext| ext.to_str()) {
        Some(ext) => format!("{stem}.transcoding.{ext}"),
        None => format!("{stem}.transcoding"),
    };
    path.with_file_name(name).display().to_string()
}

pub fn transcode_finished(file: &str) -> String {
    format!("transcode finished — {file}")
}

pub const TRANSCODE_NO_VIDEO: &str =
    "no video to transcode yet \u{2014} \u{25b6} produces one first";

/// S8: refused while a render runs (two encodes halve both); empty `args` means no file to read settings from.
pub fn transcode_plan(video: &str, args: &[String], running: bool) -> Result<(), String> {
    if running {
        return Err("wait for the current render to finish — ⊘ Cancel first".to_string());
    }
    if args.is_empty() {
        return Err(format!("nothing to transcode — {}", video));
    }
    Ok(())
}

/// S8: [`crate::produce_render`]'s codec arguments over `-i <source>`; a file from disk has no transcript to mux.
pub fn transcode_args(source: &str, out: &str, settings: &Produce) -> Vec<String> {
    // `-y`: the file it writes is the one an earlier transcode wrote, and ffmpeg asks before overwriting.
    let mut argv = vec![
        "ffmpeg".into(),
        "-y".into(),
        "-i".into(),
        source.to_string(),
    ];
    // Every track, not ffmpeg's pick of one per kind: each sound and each language's subtitles (WebM carries no srt).
    argv.extend(["-map".into(), "0:v:0".into(), "-map".into(), "0:a?".into()]);
    if settings.container == Container::Webm {
        argv.push("-sn".into());
    } else {
        argv.extend([
            "-map".into(),
            "0:s?".into(),
            "-c:s".into(),
            crate::produce_render::subtitle_codec(settings.container).into(),
        ]);
    }
    argv.extend(crate::produce_render::codec_args(settings));
    argv.extend(crate::produce_render::frame_rate_args(
        crate::produce_render::frame_rate_name(settings.frame_rate),
    ));
    argv.extend([
        "-c:a".into(),
        crate::produce_render::audio_codec(settings.container).to_string(),
        "-b:a".into(),
        format!("{}k", settings.audio_kbps),
        "-ac".into(),
        if settings.mono {
            "1".into()
        } else {
            "2".into()
        },
    ]);
    if settings.container == Container::Mp4 {
        argv.extend(
            crate::produce_render::MP4_STREAM_FLAGS
                .iter()
                .chain(crate::produce_render::MP4_START_FLAGS.iter())
                .map(|flag| flag.to_string()),
        );
    }
    argv.push(out.to_string());
    argv
}

fn container_name(container: Container) -> &'static str {
    match container {
        Container::Mp4 => "mp4",
        Container::Mkv => "mkv",
        Container::Webm => "webm",
    }
}

fn codec_name(codec: crate::project::Codec) -> &'static str {
    match codec {
        crate::project::Codec::H264 => "h264",
        crate::project::Codec::H265 => "h265",
        crate::project::Codec::Vp9 => "vp9",
    }
}

fn resolution_name(resolution: crate::project::Resolution) -> &'static str {
    use crate::project::Resolution;
    match resolution {
        Resolution::P720 => "720p",
        Resolution::P1080 => "1080p",
        Resolution::Original => "original",
    }
}
