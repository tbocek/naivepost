//! 03 §4 "Starts at": a group gives the files in it whose names carry no time a place on the session clock (01 §8).
//! Its videos follow one another from the group's start; every reader of the clock asks here, never a file's name.

use std::collections::BTreeMap;

use crate::clock;
use crate::prepare::base_name;
use crate::project::{Project, Source};
use crate::sources::is_video_row;

pub const LABEL: &str = "Starts at";
pub const TIP: &str =
    "When the group's first file without a time in its name started \u{2014} the others follow it";
pub const NAMED_TIP: &str = "Every file of this group has a time in its name";
pub const UNSET: &str = "session start";
pub const NOT_A_TIME: &str = "not a time -- write it like 2026-11-27 14:59:17";
/// The recordings move at once; what ▶ Prepare made on the old places follows on the next ▶.
pub const PREPARE_AGAIN: &str = "-- \u{25b6} Prepare puts its pictures and words there";

/// "2026-11-27 14:59:17", which [`clock::name_stamp`] reads back to the same second.
pub fn face(instant: f64) -> String {
    clock::stamp_face(instant)
}

/// The time a file's own name gives it; a clip from elsewhere has none in the session (a phone's `VID_2026…` would
/// move zero).
fn named(source: &Source) -> Option<f64> {
    if source.clip {
        return None;
    }
    clock::name_stamp(base_name(&source.path))
}

fn stem(source: &Source) -> &str {
    let name = base_name(&source.path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// The rest of the recording a split voice was taken off, which is where that voice starts.
fn rest_of(project: &Project, voice: &Source) -> Option<usize> {
    let stem = stem(voice);
    let rest = [(".split-voice", ".split-novoice"), (".voice", ".novoice")]
        .iter()
        .find_map(|(voice, rest)| Some(format!("{}{rest}", stem.strip_suffix(voice)?)))?;
    project
        .sources
        .iter()
        .position(|other| self::stem(other) == rest)
}

/// What a group places: its videos with no time in their names, in the list's order, and its sound recordings with
/// none. A file counts for the first group it is in.
#[derive(Default)]
struct Chain {
    videos: Vec<usize>,
    sounds: Vec<usize>,
}

fn chains(project: &Project) -> BTreeMap<&str, Chain> {
    let mut out: BTreeMap<&str, Chain> = BTreeMap::new();
    for (index, source) in project.sources.iter().enumerate() {
        let Some(group) = source.groups.first() else {
            continue;
        };
        if source.clip || named(source).is_some() {
            continue;
        }
        let chain = out.entry(group.as_str()).or_default();
        if is_video_row(source) {
            chain.videos.push(index);
        } else if rest_of(project, source).is_none() {
            chain.sounds.push(index);
        }
    }
    out
}

/// The time the person gave the group, when it reads as one.
fn set_start(project: &Project, group: &str) -> Option<f64> {
    clock::name_stamp(project.group_starts.get(group)?)
}

/// The earliest time a file of the group names.
pub fn deduced(project: &Project, group: &str) -> Option<f64> {
    project
        .sources
        .iter()
        .filter(|source| source.groups.iter().any(|each| each == group))
        .filter_map(named)
        .min_by(f64::total_cmp)
}

/// When the group starts: as the person set it, else as its files' names say; `None` = where the session does.
pub fn start(project: &Project, group: &str) -> Option<f64> {
    set_start(project, group).or_else(|| deduced(project, group))
}

/// Whether the group holds a file its time places, one with no time in its name.
pub fn places(project: &Project, group: &str) -> bool {
    chains(project).contains_key(group)
}

/// Whether a file with no time in its name has one from its group, so nothing is left to warn about.
pub fn timed_by_group(project: &Project, index: usize) -> bool {
    project
        .sources
        .get(index)
        .and_then(|source| source.groups.first())
        .is_some_and(|group| start(project, group).is_some())
}

/// What the header's box took: a time, or nothing to go back to what the names say.
pub fn set(project: &mut Project, group: &str, typed: &str) -> Result<String, String> {
    let typed = typed.trim();
    if typed.is_empty() {
        project.group_starts.remove(group);
        return Ok(match deduced(project, group) {
            Some(at) => format!(
                "group {group} starts at {}, as its files are named",
                face(at)
            ),
            None => format!("group {group} starts where the session does"),
        });
    }
    let at = clock::name_stamp(typed).ok_or_else(|| NOT_A_TIME.to_string())?;
    // The box opens on what the names say; taken as it stands, that stays the names' to say.
    if deduced(project, group) == Some(at) {
        project.group_starts.remove(group);
    } else {
        project.group_starts.insert(group.to_string(), face(at));
    }
    Ok(format!(
        "group {group} starts at {} {PREPARE_AGAIN}",
        face(at)
    ))
}

/// A renamed group keeps its time.
pub fn rename(project: &mut Project, from: &str, to: &str) {
    if let Some(held) = project.group_starts.remove(from) {
        project.group_starts.insert(to.to_string(), held);
    }
}

/// Gives each video with no time in its name a place in its group's line: whole seconds after the group's start,
/// each after the one before it in the list's order (and after that one's own recording, where every take has one). A place once given is kept, so a file whose length changes
/// later (▶ lining it up by its sound writes it again) moves nothing behind it; a file new to the group goes after
/// the one before it, and a file that left frees its place. `seconds` answers a file's length: `None` while it is
/// not known yet, which leaves everything as it is; `Some(None)` for a file with no length. Answers whether
/// anything changed.
pub fn place(project: &mut Project, seconds: impl Fn(usize) -> Option<Option<f64>>) -> bool {
    let mut after: BTreeMap<String, u32> = BTreeMap::new();
    for chain in chains(project).values() {
        // A recording for every take stands with its take, and may run longer than the picture does.
        let paired = chain.sounds.len() == chain.videos.len();
        let mut before: Option<(usize, u32)> = None;
        for (place, &index) in chain.videos.iter().enumerate() {
            let path = &project.sources[index].path;
            let at = match (project.group_after.get(path), before) {
                (Some(held), _) => *held,
                (None, None) => 0,
                (None, Some((last, last_at))) => {
                    let Some(length) = seconds(last) else {
                        return false;
                    };
                    let mut length = length.unwrap_or(0.0);
                    if paired {
                        let Some(sound) = seconds(chain.sounds[place - 1]) else {
                            return false;
                        };
                        length = length.max(sound.unwrap_or(0.0));
                    }
                    // Whole seconds, as a name's time is, and past the last one's end by up to one: a file's sound
                    // can run a few hundredths longer than the length its header gives, and two takes that touch
                    // would be measured against each other as if they ran at the same time (04 F1.14).
                    last_at + length.max(0.0).floor() as u32 + 1
                }
            };
            after.insert(path.clone(), at);
            before = Some((index, at));
        }
    }
    let standing = crate::sources::groups(project);
    let starts = project.group_starts.len();
    project
        .group_starts
        .retain(|group, _| standing.contains(group));
    let changed = after != project.group_after || starts != project.group_starts.len();
    project.group_after = after;
    changed
}

/// How long after its group's start each file a group places begins, by its place in the list.
fn afters(project: &Project) -> BTreeMap<usize, u32> {
    let held = |index: usize| -> u32 {
        project
            .group_after
            .get(&project.sources[index].path)
            .copied()
            .unwrap_or(0)
    };
    let mut out = BTreeMap::new();
    for chain in chains(project).values() {
        for &video in &chain.videos {
            out.insert(video, held(video));
        }
        // A recording for every take starts with its take; otherwise they start with the group, and ▶ lines them
        // up by their sound.
        let paired = chain.sounds.len() == chain.videos.len();
        for (place, &sound) in chain.sounds.iter().enumerate() {
            out.insert(sound, if paired { held(chain.videos[place]) } else { 0 });
        }
    }
    // The voice split off a recording starts where the rest of it does.
    for (index, source) in project.sources.iter().enumerate() {
        if source.clip || named(source).is_some() || source.groups.is_empty() {
            continue;
        }
        if let Some(rest) = rest_of(project, source) {
            out.insert(index, out.get(&rest).copied().unwrap_or(0));
        }
    }
    out
}

/// The name the session clock reads for each source, in the list's order: the file's own; for a file with no time
/// in its name that a group places, the time that puts it at; nothing for a clip, which has no time in the session.
pub fn clock_names(project: &Project) -> Vec<String> {
    let afters = afters(project);
    let placed: Vec<Option<(Option<f64>, u32)>> = (0..project.sources.len())
        .map(|index| {
            let after = *afters.get(&index)?;
            let group = project.sources[index].groups.first()?;
            Some((start(project, group), after))
        })
        .collect();
    // Where the session starts, which is where a group with no time of its own does.
    let zero = project
        .sources
        .iter()
        .filter_map(named)
        .chain(placed.iter().flatten().filter_map(|(start, _)| *start))
        .fold(f64::INFINITY, f64::min);
    let zero = if zero.is_finite() { zero } else { 0.0 };
    project
        .sources
        .iter()
        .zip(placed)
        .map(|(source, placed)| match placed {
            _ if source.clip => String::new(),
            Some((start, after)) => face(start.unwrap_or(zero) + f64::from(after)),
            None => base_name(&source.path).to_string(),
        })
        .collect()
}

/// The session clock over every source of the project (01 §8).
pub fn clock(project: &Project) -> clock::Clock {
    let names = clock_names(project);
    clock::clock(&names.iter().map(String::as_str).collect::<Vec<_>>())
}

/// Every source's first second on the session clock, in the list's order.
pub fn placement(project: &Project) -> Vec<f64> {
    let clock = clock(project);
    (0..project.sources.len())
        .map(|index| clock.offset(index))
        .collect()
}

/// For a reader that holds the talk's stored paths and its folder, not the project: each path's first second on
/// the session clock, off the project in the folder; off the names alone where that does not list every path.
pub fn placement_of(tree: &crate::layout::Tree, paths: &[String]) -> Vec<f64> {
    let listed = crate::project::load(tree.dir()).ok().and_then(|project| {
        let starts = placement(&project);
        paths
            .iter()
            .map(|path| {
                let index = project
                    .sources
                    .iter()
                    .position(|source| source.path == *path)?;
                starts.get(index).copied()
            })
            .collect::<Option<Vec<f64>>>()
    });
    listed.unwrap_or_else(|| {
        let names: Vec<&str> = paths.iter().map(|path| base_name(path)).collect();
        crate::fix_transcripts::placement(&names)
    })
}
