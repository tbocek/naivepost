//! Asking a file how many audio streams it really holds (§03-shell.md §4's track menu).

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
        "stream=index:stream_tags=title,channels".to_string(),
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

pub fn audio_streams(ffprobe: &str, path: &Path, run: &Tool) -> Result<Vec<TrackInfo>, String> {
    let asked = args(path);
    let flags: Vec<&str> = asked.iter().map(String::as_str).collect();
    let answer = run(ffprobe, &flags).map_err(|err| format!("{}: {err}", path.display()))?;
    streams_of(&answer, path)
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
