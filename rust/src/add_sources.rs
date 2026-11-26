//! Adding sources from Prepare (spec/03-shell.md F0.12).

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::layout::{self, Tree};
use crate::project::{Project, Source};
use crate::source_probe::Tool;

/// The programs a repair runs (F0.12 S2b).
pub struct Repair<'a> {
    pub ffprobe: &'a str,
    pub ffmpeg: &'a str,
    pub run: &'a Tool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Copied {
    /// Not a source, already inside the project, or already in `sources/`.
    Skipped,
    Copied,
    /// The header held no length and the copy was written again; `seconds` is the length it now gives.
    Repaired {
        seconds: f64,
    },
    /// No length, and writing it again gave none: copied byte for byte, with why.
    Unrepaired(String),
}

impl Copied {
    pub fn said(&self, name: &str) -> Option<String> {
        match self {
            Copied::Repaired { seconds } => Some(format!(
                ">>> {name}: the recording was never closed (no length in its header) -- the copy in sources/ is written again around the same {}, {} long",
                if is_video(Path::new(name)) {
                    "pictures and sound"
                } else {
                    "sound"
                },
                crate::tools::mm_ss(*seconds)
            )),
            Copied::Unrepaired(why) => Some(format!(
                "!!! {name}: no length in its header and the repair gave none ({why}) -- copied as it is; the steps that need its length will say so"
            )),
            Copied::Skipped | Copied::Copied => None,
        }
    }
}

pub const RUN_REFUSAL: &str = "a run is already active \u{2014} stop it first (\u{23f9})";
pub const NO_SOURCES_DIR: &str = "could not make the project's sources folder \u{2014} see log";
pub const CHOOSER_TITLE: &str = "Add sources";
pub const FOLDER_CHOOSER_TITLE: &str = "Add the files of a folder";
pub const FILTER_NAME: &str = "Audio and video";

pub const MEDIA_EXT: [&str; 14] = [
    ".flac", ".wav", ".mp3", ".m4a", ".aac", ".ogg", ".opus", ".wma", ".mp4", ".mkv", ".mov",
    ".webm", ".avi", ".ts",
];

/// A new row of these defaults to footage.
pub const VIDEO_EXT: [&str; 6] = [".mp4", ".mkv", ".mov", ".webm", ".avi", ".ts"];

pub fn press(running: bool) -> Result<(), &'static str> {
    if running {
        return Err(RUN_REFUSAL);
    }
    Ok(())
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|ext| format!(".{}", ext.to_string_lossy().to_lowercase()))
        .unwrap_or_default()
}

pub fn is_media(path: &Path) -> bool {
    MEDIA_EXT.contains(&extension(path).as_str())
}

pub fn is_video(path: &Path) -> bool {
    VIDEO_EXT.contains(&extension(path).as_str())
}

#[derive(Debug, PartialEq, Eq)]
pub struct Added {
    /// `asked` minus the duplicates and the non-media.
    pub added: usize,
    pub asked: usize,
    pub paths: Vec<String>,
    pub status: String,
}

/// [`add_rows`], new rows tagged with the box's group at the press (§4; empty = none); a row already in keeps its own.
pub fn add_rows_grouped(
    project: &mut Project,
    root: &Path,
    dir: &Path,
    files: &[PathBuf],
    copy: bool,
    group: &str,
) -> Added {
    let sources = dir.join("sources");

    let mut paths = Vec::new();
    let mut already = 0usize;
    for file in files {
        if !is_media(file) {
            already += 1;
            continue;
        }
        let stored = if copy && !inside(file, dir) {
            copy_target(file, &sources)
        } else {
            file.clone()
        };
        let written = layout::write_path(root, dir, &stored);
        if project.sources.iter().any(|row| row.path == written) {
            already += 1;
            continue;
        }
        project.sources.push(Source {
            path: written.clone(),
            footage: is_video(file),
            narrator: 1,
            group: group.to_string(),
            ..Default::default()
        });
        paths.push(written);
    }

    hear_the_separate_recording(project, &paths);

    let added = paths.len();
    let asked = files.len();
    let status = status(added, already);

    Added {
        added,
        asked,
        paths,
        status,
    }
}

/// 04 F1.15 S1: once the list holds a sound recording, added videos start on "auto"; the list's first recording also
/// moves the videos already in, whose 🔈 was no choice until then.
fn hear_the_separate_recording(project: &mut Project, added: &[String]) {
    let is_sound = |path: &str| !is_video(Path::new(path));
    let sounds_added = added.iter().filter(|path| is_sound(path)).count();
    let sounds = project
        .sources
        .iter()
        .filter(|row| is_sound(&row.path))
        .count();
    if sounds == 0 {
        return;
    }
    let first_sound = sounds == sounds_added;
    for row in &mut project.sources {
        if !is_sound(&row.path) && (first_sound || added.contains(&row.path)) {
            row.sound_off = true;
        }
    }
}

pub fn status(added: usize, already: usize) -> String {
    let asked = added + already;
    match (added, already) {
        (0, _) => "already in the session \u{2014} nothing added".to_string(),
        (_, 0) => format!("added {added} source(s)"),
        _ => format!("added {added} of {asked} \u{2014} the rest were already in"),
    }
}

fn inside(file: &Path, dir: &Path) -> bool {
    file.strip_prefix(dir).is_ok()
}

/// S2: one file at a time, so the bar can report bytes as they land; with `repair`, a missing length is mended (S2b).
pub fn copy_one(file: &Path, dir: &Path, repair: Option<&Repair>) -> Result<Copied, String> {
    let tree = Tree::new(dir).ok();
    let sources = dir.join("sources");
    copy_in(file, &tree, dir, &sources, repair)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Header {
    Seconds(f64),
    /// The header holds no length (`N/A`): a recorder killed mid-write.
    NoLength,
    Unreadable,
}

pub fn header(repair: &Repair, path: &Path) -> Header {
    let shown = path.display().to_string();
    let args = [
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "default=nw=1:nk=1",
        shown.as_str(),
    ];
    match (repair.run)(repair.ffprobe, &args) {
        Err(_) => Header::Unreadable,
        Ok(answer) => match answer.trim().parse::<f64>() {
            Ok(seconds) if seconds > 0.0 => Header::Seconds(seconds),
            _ => Header::NoLength,
        },
    }
}

/// S2b: every stream copied into a closed container; FLAC's samples are packed again, as a copy keeps its old header.
pub fn repair_args(from: &Path, to: &Path) -> Vec<String> {
    let mut args: Vec<String> = ["-v", "error", "-y", "-i"].map(String::from).to_vec();
    args.push(from.display().to_string());
    args.extend(["-map", "0"].map(String::from));
    if extension(from) == ".flac" {
        args.extend(["-c:a", "flac"].map(String::from));
    } else {
        args.extend(["-c", "copy"].map(String::from));
    }
    args.push(to.display().to_string());
    args
}

/// `.part` then rename, so an interrupted copy never looks like a finished file.
fn copy_in(
    file: &Path,
    tree: &Option<Tree>,
    dir: &Path,
    sources: &Path,
    repair: Option<&Repair>,
) -> Result<Copied, String> {
    if !is_media(file) || inside(file, dir) {
        return Ok(Copied::Skipped);
    }
    let name = file
        .file_name()
        .ok_or_else(|| format!("{} has no name to copy it under", file.display()))?;
    let to = copy_target(file, sources);
    if fs::metadata(&to).is_ok_and(|had| had.len() == size(file)) {
        record_origin(sources, &to, file);
        return Ok(Copied::Skipped);
    }
    let part = match tree {
        Some(tree) => tree.copy_part(&name.to_string_lossy()),
        None => part_beside(&to),
    };

    // S2b: only a readable file with no length is mended; one ffprobe cannot open is copied as it is.
    let mut unrepaired = None;
    if let Some(repair) = repair.filter(|repair| header(repair, file) == Header::NoLength) {
        // A mended copy differs in size, so it is recognised by having the length its recording lacks.
        if to.exists() && !newer(file, &to) && matches!(header(repair, &to), Header::Seconds(_)) {
            return Ok(Copied::Skipped);
        }
        // ffmpeg picks the container by the name's ending, so the mended file keeps the recording's.
        let mended = mended_beside(&part, file);
        let asked = repair_args(file, &mended);
        let flags: Vec<&str> = asked.iter().map(String::as_str).collect();
        let ran = (repair.run)(repair.ffmpeg, &flags);
        match (ran, header(repair, &mended)) {
            (Ok(_), Header::Seconds(seconds)) => {
                fs::rename(&mended, &to).map_err(|err| format!("{}: {err}", to.display()))?;
                record_origin(sources, &to, file);
                return Ok(Copied::Repaired { seconds });
            }
            (ran, _) => {
                let _ = fs::remove_file(&mended);
                unrepaired = Some(match ran {
                    Err(err) => err.lines().last().unwrap_or("ffmpeg failed").to_string(),
                    Ok(_) => "the file written again has no length either".to_string(),
                });
            }
        }
    }

    let mut in_ =
        BufReader::new(File::open(file).map_err(|err| format!("{}: {err}", file.display()))?);
    let mut out = File::create(&part).map_err(|err| format!("{}: {err}", part.display()))?;
    // Own scope: `io::copy` must let go of `out` before the flush and the rename.
    let copied = {
        let mut buffered = BufWriter::new(&mut out);
        io::copy(&mut in_, &mut buffered).and_then(|written| buffered.flush().map(|()| written))
    };
    if let Err(err) = copied {
        drop(out);
        let _ = fs::remove_file(&part);
        return Err(format!("{}: {err}", file.display()));
    }
    drop(out);
    fs::rename(&part, &to).map_err(|err| format!("{}: {err}", to.display()))?;
    record_origin(sources, &to, file);
    Ok(match unrepaired {
        Some(why) => Copied::Unrepaired(why),
        None => Copied::Copied,
    })
}

/// Beside `sources/`: where each copy came from, `name\toriginal path` one line a copy.
pub const ORIGINS_FILE: &str = ".sources-origins.tsv";

fn origins_path(sources: &Path) -> PathBuf {
    sources.with_file_name(ORIGINS_FILE)
}

fn origin_of(file: &Path) -> String {
    fs::canonicalize(file)
        .unwrap_or_else(|_| file.to_path_buf())
        .display()
        .to_string()
}

fn read_origins(sources: &Path) -> Vec<(String, String)> {
    fs::read_to_string(origins_path(sources))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (name, origin) = line.split_once('\t')?;
            Some((name.to_string(), origin.to_string()))
        })
        .collect()
}

fn record_origin(sources: &Path, to: &Path, file: &Path) {
    let Some(name) = to
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
    else {
        return;
    };
    let origin = origin_of(file);
    let mut held = read_origins(sources);
    if held
        .iter()
        .any(|(had, from)| *had == name && *from == origin)
    {
        return;
    }
    held.retain(|(had, _)| *had != name);
    held.push((name, origin));
    let text: String = held
        .iter()
        .map(|(name, from)| format!("{name}\t{from}\n"))
        .collect();
    let at = origins_path(sources);
    let part = at.with_file_name(format!("{ORIGINS_FILE}.part"));
    if fs::write(&part, text).is_ok() {
        let _ = fs::rename(&part, &at);
    }
}

/// Where `file` goes in `sources/`: its existing copy (by origin), else its own name if free, else the first free
/// `stem-N.ext`. A copy from before origins were kept is the same file when its size matches.
pub fn copy_target(file: &Path, sources: &Path) -> PathBuf {
    let name = file.file_name().unwrap_or_default();
    let origins = read_origins(sources);
    let origin = origin_of(file);
    if let Some((had, _)) = origins.iter().find(|(_, from)| *from == origin) {
        return sources.join(had);
    }
    let stem = Path::new(name)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let ending = Path::new(name)
        .extension()
        .map(|ext| format!(".{}", ext.to_string_lossy()))
        .unwrap_or_default();
    for k in 1.. {
        let candidate = if k == 1 {
            name.to_string_lossy().to_string()
        } else {
            format!("{stem}-{k}{ending}")
        };
        let at = sources.join(&candidate);
        let recorded = origins.iter().any(|(had, _)| *had == candidate);
        if !at.exists() && !recorded {
            return at;
        }
        if at.exists() && !recorded && fs::metadata(&at).is_ok_and(|had| had.len() == size(file)) {
            return at;
        }
    }
    unreachable!("a free name is always found")
}

pub fn renamed_line(file: &Path, to: &Path) -> Option<String> {
    let (asked, given) = (file.file_name()?, to.file_name()?);
    (asked != given).then(|| {
        format!(
            ">>> {} is copied as {} -- sources/ already holds a different {}",
            asked.to_string_lossy(),
            given.to_string_lossy(),
            asked.to_string_lossy()
        )
    })
}

/// Whether the recording was written after its copy.
fn newer(file: &Path, copy: &Path) -> bool {
    let stamp = |path: &Path| fs::metadata(path).and_then(|meta| meta.modified()).ok();
    match (stamp(file), stamp(copy)) {
        (Some(file), Some(copy)) => file > copy,
        _ => true,
    }
}

/// `<part>.<the recording's ending>`: in flight like the `.part`, and named so ffmpeg knows the container.
fn mended_beside(part: &Path, file: &Path) -> PathBuf {
    let mut mended = part.as_os_str().to_os_string();
    mended.push(extension(file));
    PathBuf::from(mended)
}

fn part_beside(to: &Path) -> PathBuf {
    let mut part = to.as_os_str().to_os_string();
    part.push(".part");
    PathBuf::from(part)
}

fn size(path: &Path) -> u64 {
    fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
}

/// "Add folder…": the media files directly in `folder`, by name; subfolders are not read.
pub fn media_in(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_file() && is_media(path))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

pub fn empty_folder_status(folder: &Path) -> String {
    format!("no audio or video in {}", folder.display())
}
