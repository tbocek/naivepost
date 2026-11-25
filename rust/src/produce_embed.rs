//! F5.5 The `<video>` tag: `<track>` parses WebVTT alone, so the page points at the `.vtt` files beside the video.
//! Written after both halves of ▶; the tracks come off the disk, and a failed tag never fails the render.

use std::fs;
use std::path::{Path, PathBuf};

use crate::layout::Tree;
use crate::project::{Codec, Container};
use crate::roles::Language;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub code: String,
    pub name: String,
    pub file: String,
}

/// F5.5's bare tag: `src`, `srclang` and `default` per track and nothing else; a browser labels from `srclang`.
pub fn tag(video: &str, poster: Option<&str>, tracks: &[Track]) -> String {
    let mut out = String::from("<video ");
    if let Some(poster) = poster {
        out.push_str(&format!("poster=\"{}\" ", escape(poster)));
    }
    out.push_str(&format!(
        "controls src=\"{}\" preload=\"none\">\n",
        escape(video)
    ));
    for (index, track) in tracks.iter().enumerate() {
        // Only the first is `default`: two defaults draw two sets of captions over each other in some players.
        let default = if index == 0 { " default" } else { "" };
        out.push_str(&format!(
            "  <track src=\"{}\" srclang=\"{}\"{default}>\n",
            escape(&track.file),
            escape(&track.code)
        ));
    }
    out.push_str("</video>\n");
    out
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
    out
}

/// This video's `.vtt` files among `names`: its own language first (and `default`), translations by name.
pub fn tracks(names: &[String], own_language: &str, known: &[Language]) -> Vec<Track> {
    // §A fixes the name: `final.vtt` is the own language, `final.<code>.vtt` a translation, nothing else counts.
    let stem = crate::produce_render::final_srt_name()
        .strip_suffix(".srt")
        .unwrap_or_default()
        .to_string();
    let mut own: Option<Track> = None;
    let mut translations: Vec<Track> = Vec::new();
    for name in names {
        // Stripping the prefix alone would read `final.vtt` as a language called "vtt".
        let code = match name.strip_prefix(&format!("{stem}.")).and_then(|rest| {
            if rest == "vtt" {
                Some("")
            } else {
                rest.strip_suffix(".vtt")
            }
        }) {
            Some("") => {
                own = Some(Track {
                    file: name.clone(),
                    name: known
                        .iter()
                        .find(|language| language.code == own_language)
                        .map_or_else(
                            || own_language.to_string(),
                            |language| language.name.clone(),
                        ),
                    code: own_language.to_string(),
                });
                continue;
            }
            Some(code) if !code.is_empty() => code.to_string(),
            _ => continue,
        };
        translations.push(Track {
            name: known
                .iter()
                .find(|language| language.code == code)
                // §2's fill-in rule: an unknown code stands in as its own label.
                .map_or_else(|| code.clone(), |language| language.name.clone()),
            file: name.clone(),
            code,
        });
    }
    // Translations by name, as a player's menu shows them, not by code.
    translations.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.code.cmp(&b.code)));
    let mut found = Vec::with_capacity(translations.len() + 1);
    if let Some(own) = own {
        found.push(own);
    }
    found.extend(translations);
    found
}

/// The `.vtt` base names beside the video, sorted; an unreadable folder reads as empty.
pub fn list_vtt(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            (name.ends_with(".vtt") && entry.path().is_file()).then_some(name)
        })
        .collect();
    names.sort();
    names
}

/// `-q:v` runs 2..31, lower is better; 2 is the nearest step to §F5.5's "JPEG 90".
pub const POSTER_QSCALE: &str = "2";

pub fn poster_command(thumbnail: &Path, poster: &Path) -> Vec<String> {
    vec![
        "ffmpeg".into(),
        "-y".into(),
        "-i".into(),
        thumbnail.display().to_string(),
        "-q:v".into(),
        POSTER_QSCALE.into(),
        poster.display().to_string(),
    ]
}

pub fn no_poster_reason() -> &'static str {
    "no thumbnail has been drawn yet"
}

/// F5.2's render verdict is the run's verdict; the tag's failure never changes it.
pub fn render_verdict(render_failed: bool, _tag_failed: bool) -> bool {
    render_failed
}

/// F5.5's first note: a container or codec no browser plays; mp4 + h264 and webm + vp9 say nothing.
pub fn web_unplayable(container: Container, codec: Codec) -> Option<&'static str> {
    match container {
        Container::Mkv => Some("no browser plays Matroska \u{2014} render to mp4 or webm for a page"),
        _ if codec == Codec::H265 => Some(
            "Firefox plays no h265 at all, and the others only where the machine decodes it in hardware \
             \u{2014} h264 is the one that plays everywhere",
        ),
        _ => None,
    }
}

/// F5.5's second note: a browser refuses `<track>` on a `file://` page, which otherwise looks fine.
pub fn needs_http_log() -> &'static str {
    "    (subtitles need it served over http \u{2014} opened as a file:// page the browser refuses every <track>)"
}

pub fn note_http(subtitles: &[Track]) -> Option<&'static str> {
    (!subtitles.is_empty()).then(needs_http_log)
}

pub fn wrote_tag_log(path: &str) -> String {
    format!(">>> the <video> tag for it: {path}")
}

/// A missing poster is not a failed page: the quiet indent, not `!!!`.
pub fn no_poster_log(reason: &str) -> String {
    format!("    produce: no poster for the <video> tag ({reason})")
}

pub fn unwritable_log(path: &str) -> String {
    format!("    produce: could not write {path}")
}

pub fn paths(tree: &Tree, container: Container) -> (PathBuf, PathBuf, PathBuf) {
    let stem = match container {
        Container::Mp4 => "mp4",
        Container::Mkv => "mkv",
        Container::Webm => "webm",
    };
    (tree.final_video(stem), tree.final_jpg(), tree.final_html())
}

pub fn write_tag(tree: &Tree, body: &str) -> Result<(), String> {
    let path = tree.final_html();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|why| format!("{}: {why}", dir.display()))?;
    }
    fs::write(&path, body).map_err(|why| format!("{}: {why}", path.display()))
}
