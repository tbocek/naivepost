//! §F5.2 S5's size question: what shape an encoded clip actually came out at, asked of ffprobe.
//! No ffprobe gives `None`, and the render says nothing about sizes.

use std::path::Path;

/// `-select_streams v:0` (audio has no size), `csv=p=0` (one line of two numbers).
pub fn args_for(file: &Path) -> Vec<String> {
    vec![
        "-v".into(),
        "error".into(),
        "-select_streams".into(),
        "v:0".into(),
        "-show_entries".into(),
        "stream=width,height".into(),
        "-of".into(),
        "csv=p=0".into(),
        file.display().to_string(),
    ]
}

pub fn parse_sizes(text: &str) -> Option<(i32, i32)> {
    let line = text.trim().lines().next()?;
    let (width, height) = line.trim().split_once(',')?;
    let (w, h) = (
        width.trim().parse::<i32>().ok()?,
        height.trim().parse::<i32>().ok()?,
    );
    // A zero edge is not a frame: a stub or truncated file would blame every other clip for mismatching it.
    (w > 0 && h > 0).then_some((w, h))
}

/// `NAIVEPOST_FFPROBE` when set and non-empty, else ffprobe beside the configured ffmpeg (§1), read per call.
fn ffprobe_program() -> String {
    let pointed = std::env::var("NAIVEPOST_FFPROBE").unwrap_or_default();
    if !pointed.trim().is_empty() {
        return pointed.trim().to_string();
    }
    let configured = crate::settings::from_environment()
        .map(|paths| crate::settings::read(&paths).unwrap_or_default().ffmpeg)
        .unwrap_or_default();
    crate::services::ffprobe_for(&configured, "ffprobe")
}

/// Any failure is `None`, unlogged: §S5's check runs over every clip and says at most one sentence.
pub fn size_of(file: &Path) -> Option<(i32, i32)> {
    let args = args_for(file);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let reply = crate::subprocess::run(&ffprobe_program(), &refs, |_| ()).ok()?;
    parse_sizes(&reply)
}

pub fn seconds_of(file: &Path) -> Option<f64> {
    let args = [
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "csv=p=0",
    ];
    let name = file.display().to_string();
    let refs: Vec<&str> = args.iter().copied().chain([name.as_str()]).collect();
    let reply = crate::subprocess::run(&ffprobe_program(), &refs, |_| ()).ok()?;
    reply.trim().parse::<f64>().ok().filter(|s| *s > 0.0)
}

/// One ffprobe cannot answer for counts as having one: a clip that then fails says why.
pub fn has_sound(file: &Path) -> bool {
    std::process::Command::new(ffprobe_program())
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=index",
            "-of",
            "csv=p=0",
        ])
        .arg(file)
        .output()
        .map_or(true, |out| !out.status.success() || !out.stdout.is_empty())
}

pub fn frame_rate_of(file: &Path) -> Option<f64> {
    let name = file.display().to_string();
    let args = [
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_entries",
        "stream=r_frame_rate",
        "-of",
        "csv=p=0",
        name.as_str(),
    ];
    let reply = crate::subprocess::run(&ffprobe_program(), &args, |_| ()).ok()?;
    parse_rate(reply.trim())
}

/// "60/1" → 60, "30000/1001" → 29.97…, "25" → 25; nothing for 0 or a malformed answer.
pub fn parse_rate(text: &str) -> Option<f64> {
    let rate = match text.split_once('/') {
        Some((n, d)) => {
            n.trim().parse::<f64>().ok()? / d.trim().parse::<f64>().ok().filter(|d| *d > 0.0)?
        }
        None => text.parse::<f64>().ok()?,
    };
    (rate > 0.0 && rate.is_finite()).then_some(rate)
}
