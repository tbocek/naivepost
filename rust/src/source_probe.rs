//! Asking a file how many audio streams it really holds (§03-shell.md §4's track menu), and how long it runs.

use std::path::Path;

use crate::sources::TrackInfo;
use crate::subprocess;

/// `-v error` keeps ffprobe's chatter out of the parse; `-select_streams a` counts audio only.
fn args(path: &Path) -> Vec<String> {
    vec![
        "-v".to_string(),
        "error".to_string(),
        "-select_streams".to_string(),
        "a".to_string(),
        "-show_entries".to_string(),
        "stream=index:stream_tags=title,channels:format=duration".to_string(),
        "-of".to_string(),
        "json".to_string(),
        path.display().to_string(),
    ]
}

pub type Tool = dyn Fn(&str, &[&str]) -> Result<String, String>;

/// Through [`subprocess::run`], so the command reaches the log like every other tool call.
pub fn run_ffprobe(ffprobe: &str, args: &[&str]) -> Result<String, String> {
    subprocess::run(ffprobe, args, |_| {})
}

/// What a row draws from one ffprobe: its audio tracks (none when unreadable) and its length.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Probed {
    pub tracks: Vec<TrackInfo>,
    pub seconds: Option<f64>,
}

pub fn probe(ffprobe: &str, path: &Path, run: &Tool) -> Probed {
    let asked = args(path);
    let flags: Vec<&str> = asked.iter().map(String::as_str).collect();
    let Ok(answer) = run(ffprobe, &flags) else {
        return Probed::default();
    };
    Probed {
        tracks: streams_of(&answer, path).unwrap_or_default(),
        seconds: seconds_of(&answer),
    }
}

/// The container's length; a recorder killed mid-write leaves none (`N/A`, or no field).
pub fn seconds_of(answer: &str) -> Option<f64> {
    let value: serde_json::Value = serde_json::from_str(answer).ok()?;
    value
        .get("format")?
        .get("duration")?
        .as_str()?
        .parse::<f64>()
        .ok()
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
}

pub fn streams_of(answer: &str, path: &Path) -> Result<Vec<TrackInfo>, String> {
    let value: serde_json::Value = serde_json::from_str(answer)
        .map_err(|err| format!("{}: ffprobe answered no JSON ({err})", path.display()))?;
    let streams = value
        .get("streams")
        .and_then(|streams| streams.as_array())
        .ok_or_else(|| format!("{}: ffprobe named no streams", path.display()))?;
    let mut tracks = Vec::with_capacity(streams.len());
    for stream in streams {
        // ffprobe's own index, made 1-based for the popover; a stream without one is not a track.
        let Some(index) = stream.get("index").and_then(|index| index.as_i64()) else {
            return Err(format!(
                "{}: ffprobe reported a stream with no index",
                path.display()
            ));
        };
        let tags = stream.get("tags");
        let title = tags
            .and_then(|tags| tags.get("title"))
            .and_then(|title| title.as_str())
            .filter(|title| !title.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("stream {}", index + 1));
        let channels = stream
            .get("channels")
            .and_then(|channels| channels.as_i64())
            .unwrap_or(1)
            .max(1) as u8;
        tracks.push(TrackInfo {
            index: (index + 1) as u32,
            title,
            channels,
        });
    }
    if tracks.is_empty() {
        return Err(format!("{}: ffprobe found no audio stream", path.display()));
    }
    Ok(tracks)
}
