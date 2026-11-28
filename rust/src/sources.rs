//! The sources list (spec/03-shell.md §4) — one row per file, and what each file is for.

use std::path::Path;

use crate::add_sources::is_video;
use crate::clock;
use crate::prepare::base_name;
use crate::project::{Project, Source};
use crate::run::NARRATOR_SLOTS;

pub const ADD_TIP: &str =
    "Add recordings or footage \u{2014} several at once; each is copied into the \
    project's sources/ folder, so the project holds everything it needs";
pub const LIST_TIP: &str =
    "Add recordings and footage with Add sources\u{2026} \u{2014} every file here is transcribed, \
    and placed on the session clock by the timestamp in its name";
pub const HEARS_TIP: &str =
    "The sound of this group \u{2014} its videos play it in place of their own";
pub const HEARD_TIP: &str = "Videos play this in place of their own sound";
pub const HEARD_ICON: &str = "audio-volume-high-symbolic";
pub const MUTED_ICON: &str = "audio-volume-muted-symbolic";
pub const RENAME_LABEL: &str = "Rename\u{2026}";
pub const MORE_TIP: &str = "Voice, use, split voice";
pub const GROUP_MORE_TIP: &str = "Add files, rename, start time, voice, use, split voice";
pub const KIND_LABEL: &str = "Use as";
pub const KIND_MIXED: &str = "mixed";
pub const SPLIT_ICON: &str = "view-dual-symbolic";
pub const SPLIT_MARK_TIP: &str = "Its voice is split off on \u{25b6}";
pub const ADD_TO_GROUP_LABEL: &str = "Add files\u{2026}";
pub const GROUP_PICK_LABEL: &str = "Group";
pub const GROUP_PICK_TIP: &str = "Group the checked files, or take them out of their group";
pub const UNGROUP_LABEL: &str = "Ungroup";
pub const UNGROUP_TIP: &str = "Take the checked files out of the group they are shown under";
pub const REMOVE_SELECTED_TIP: &str =
    "Remove the checked files from this session \u{2014} the files themselves are left alone";
pub const NEW_GROUP_PLACEHOLDER: &str = "new group";
pub const CREATE_LABEL: &str = "Create";
pub const SEPARATE_LABEL: &str = "Split voice";
pub const VOICE_LABEL: &str = "Voice";
pub const NARRATOR_TIP: &str = "Which voice this is \u{2014} one person, one number.\n\
    1 is the voice the narration is spoken in; 2\u{2013}4 are the others.";
pub const SEPARATE_TIP: &str = "On \u{25b6} the voice becomes a track of its own";
pub const REMOVE_TIP: &str = "Remove from this session \u{2014} the file itself is left alone";
pub const TRACKS_TITLE: &str = "Audio tracks in this file";
pub const WARN_TIP: &str = "No time in the file name, so it starts where the session does.\n\
    Set when its group starts (the group's \u{22ef}), name the file by its start, like\n\
    clip_2026-08-08_19-55-15.mkv, or drag it into place with the right mouse button on the Cut page.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackInfo {
    pub index: u32,
    pub title: String,
    pub channels: u8,
}

impl TrackInfo {
    pub fn label(&self) -> String {
        let shape = if self.channels >= 2 { "stereo" } else { "mono" };
        format!("Track {} \u{2014} {} ({shape})", self.index, self.title)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Name,
    Tracks,
    Warning,
    /// ⋯: the row's own settings, [`more_items`].
    More,
    Remove,
    Narrator,
    /// What a video is used as, [`Kind`].
    Kind,
    Separate,
}

/// What a video is used as, one of three (until 2026-11-28 two checks, "Footage" and "B-roll", whose fourth
/// combination, B-roll with no picture, meant nothing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A recording of the session: picture and sound (`footage`).
    Recording,
    /// A clip from elsewhere: only its frames are taken, and it is placed by hand (`clip`, which is footage too).
    Broll,
    /// A video kept for its sound: no frames, no picture row (`footage` off).
    SoundOnly,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Recording => "Recording",
            Kind::Broll => "B-roll",
            Kind::SoundOnly => "Sound only",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Kind::Recording => "camera-video-symbolic",
            // A picture: in this theme the generic video icon is the camcorder a recording already has.
            Kind::Broll => "image-x-generic-symbolic",
            Kind::SoundOnly => "camera-disabled-symbolic",
        }
    }

    /// What it means, in a line.
    pub fn says(self) -> &'static str {
        match self {
            Kind::Recording => "picture and sound, placed by its time",
            Kind::Broll => "picture only, placed by hand on the Cut page",
            Kind::SoundOnly => "only its sound is used",
        }
    }

    pub fn next(self) -> Kind {
        match self {
            Kind::Recording => Kind::Broll,
            Kind::Broll => Kind::SoundOnly,
            Kind::SoundOnly => Kind::Recording,
        }
    }

    /// The tooltip of the mark on a file's line.
    pub fn tip(self) -> String {
        format!("{}: {}", self.label(), self.says())
    }

    /// The tooltip of the button a click rolls on.
    pub fn button_tip(self) -> String {
        format!("{} \u{2014} click for {}", self.tip(), self.next().label())
    }
}

pub fn kind_of(source: &Source) -> Kind {
    if source.clip {
        Kind::Broll
    } else if source.footage {
        Kind::Recording
    } else {
        Kind::SoundOnly
    }
}

/// `false` for a file that is no video: a sound file is sound, with nothing to choose.
pub fn set_kind(project: &mut Project, index: usize, kind: Kind) -> bool {
    let Some(source) = project.sources.get_mut(index) else {
        return false;
    };
    if !is_video_row(source) {
        return false;
    }
    source.clip = kind == Kind::Broll;
    source.footage = kind != Kind::SoundOnly;
    true
}

/// The next use, as a click on the rolling button gives it.
pub fn cycle_kind(project: &mut Project, index: usize) -> Option<Kind> {
    let next = kind_of(project.sources.get(index)?).next();
    set_kind(project, index, next).then_some(next)
}

pub fn kind_said(name: &str, kind: Kind) -> String {
    format!("{name}: {} \u{2014} {}", kind.label(), kind.says())
}

/// What every video of the group is used as; `None` where they differ, or it holds none.
pub fn group_kind(project: &Project, group: &str) -> Option<Kind> {
    let mut kinds = group_members(project, group)
        .into_iter()
        .map(|index| &project.sources[index])
        .filter(|source| is_video_row(source))
        .map(kind_of);
    let first = kinds.next()?;
    kinds.all(|kind| kind == first).then_some(first)
}

/// One use for every video of the group: the one after the group's (after its first video's where they differ).
/// Answers it with how many videos took it.
pub fn group_cycle_kind(project: &mut Project, group: &str) -> Option<(Kind, usize)> {
    let videos: Vec<usize> = group_members(project, group)
        .into_iter()
        .filter(|&index| is_video_row(&project.sources[index]))
        .collect();
    let next = kind_of(&project.sources[*videos.first()?]).next();
    let set = videos
        .into_iter()
        .filter(|&index| set_kind(project, index, next))
        .count();
    Some((next, set))
}

/// The marks a file's line shows, each only where the file is not what a file is by default (a recording, voice
/// 1, not waiting to be split): what a video is used as, its voice, and a split asked for and not yet made.
pub fn kind_mark(source: &Source) -> Option<Kind> {
    (is_video_row(source) && kind_of(source) != Kind::Recording).then(|| kind_of(source))
}

pub fn voice_mark(source: &Source) -> Option<u32> {
    (source.narrator >= 2).then_some(source.narrator)
}

pub fn split_mark(source: &Source) -> bool {
    source.sepvoice && separable(source)
}

/// The last part of the stored path, whichever of the path rule's three spellings it uses (01 §2).
pub fn row_name(path: &str) -> String {
    base_name(path).to_owned()
}

/// The row's line, left to right; what is set rarely sits in ⋯ ([`more_items`]).
pub fn row_controls(source: &Source, stream_count: usize) -> Vec<Control> {
    let mut controls = vec![Control::Name];
    if stream_count >= 2 {
        controls.push(Control::Tracks);
    }
    // A clip from elsewhere has no time in the session to read off its name, so none is missing.
    if !source.clip && clock::name_stamp(base_name(&source.path)).is_none() {
        controls.push(Control::Warning);
    }
    controls.push(Control::More);
    controls.push(Control::Remove);
    controls
}

/// ⋯'s settings, top to bottom: the voice for every file, what a video is used as, the split greyed on a half.
pub fn more_items(source: &Source) -> Vec<Control> {
    let mut items = vec![Control::Narrator];
    if is_video_row(source) {
        items.push(Control::Kind);
    }
    items.push(Control::Separate);
    items
}

pub const TRACKS_HELP: &str =
    "Each ticked track becomes a lane of its own, mixed like a separate\n\
    recording. Untick one and its audio leaves the session; the last one\n\
    cannot come off, because a row that hears nothing has no transcript to fix.";

pub fn last_track_says(track: u32) -> String {
    format!("track {track} is the only one left -- a row must hear something")
}

/// A half of a split has no voice left to take off, so its scissors are dead rather than gone.
pub fn separable(source: &Source) -> bool {
    const SUFFIXES: [&str; 4] = [".split-voice", ".split-novoice", ".voice", ".novoice"];
    let name = base_name(&source.path);
    // Compare against the stem, so the container's own extension never looks like a split suffix.
    let stem = name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name);
    !SUFFIXES.iter().any(|suffix| stem.ends_with(suffix))
}

pub fn set_sepvoice(project: &mut Project, index: usize, on: bool) -> bool {
    let Some(source) = project.sources.get_mut(index) else {
        return false;
    };
    if !separable(source) {
        return false;
    }
    source.sepvoice = on;
    true
}

/// 04 F1.15: the sound recordings a video hears in place of its own: its group's, or, where its group holds none,
/// those in no group. A clip and a split half hear nothing, and a split voice is no separate recording to lend.
pub fn heard_by(project: &Project, index: usize) -> Vec<usize> {
    let Some(video) = project.sources.get(index) else {
        return Vec::new();
    };
    if !is_video_row(video) || video.clip || !separable(video) {
        return Vec::new();
    }
    let recordings: Vec<usize> = (0..project.sources.len())
        .filter(|&each| {
            let source = &project.sources[each];
            !is_video_row(source) && separable(source)
        })
        .collect();
    let own: Vec<usize> = recordings
        .iter()
        .copied()
        .filter(|&each| {
            project.sources[each]
                .groups
                .iter()
                .any(|group| video.groups.contains(group))
        })
        .collect();
    if !own.is_empty() {
        return own;
    }
    recordings
        .into_iter()
        .filter(|&each| project.sources[each].groups.is_empty())
        .collect()
}

/// The recordings a video plays in place of its own sound, "a + b"; `None` where it plays its own.
pub fn heard_names(project: &Project, heard: &[usize]) -> Option<String> {
    if heard.is_empty() {
        return None;
    }
    let names: Vec<String> = heard
        .iter()
        .map(|&index| row_name(&project.sources[index].path))
        .collect();
    Some(names.join(" + "))
}

/// A file's speaker icon and what it says: muted on a video that plays recordings in place of its own sound,
/// loud on a recording a video plays; `None` on a file whose own sound is all there is to it.
pub fn sound_mark(project: &Project, index: usize) -> Option<(&'static str, String)> {
    if let Some(names) = heard_names(project, &heard_by(project, index)) {
        return Some((
            MUTED_ICON,
            format!("Own sound muted \u{2014} plays {names}"),
        ));
    }
    (0..project.sources.len())
        .any(|video| heard_by(project, video).contains(&index))
        .then(|| (HEARD_ICON, HEARD_TIP.to_string()))
}

/// Whether every video of the group is B-roll, which its header then says in place of each file.
pub fn group_broll(project: &Project, group: &str) -> bool {
    group_all(project, group, |source| {
        is_video_row(source).then_some(source.clip)
    })
}

/// What the group's videos play in place of their own sound, "a + b", beside the header's speaker; `None` where
/// they play their own, and for a group of B-roll or of sound only.
pub fn group_sound(project: &Project, group: &str) -> Option<String> {
    let video = group_members(project, group).into_iter().find(|&index| {
        let source = &project.sources[index];
        is_video_row(source) && !source.clip && separable(source)
    })?;
    heard_names(project, &heard_by(project, video))
}

pub fn cycle_narrator(project: &mut Project, index: usize) -> u32 {
    let held = project
        .sources
        .get(index)
        .map(|source| source.narrator)
        .unwrap_or(0);
    let next = if held >= NARRATOR_SLOTS as u32 {
        1
    } else {
        held + 1
    };
    if let Some(source) = project.sources.get_mut(index) {
        source.narrator = next;
    }
    next
}

pub fn is_narrator_mic(source: &Source) -> bool {
    source.narrator != 0 && !source.footage
}

/// Slot 1 gets an extra sentence: F2.14 reads it as the narration's voice.
pub fn slot_tip(slot: u32) -> String {
    match slot {
        // Nought is nobody (`is_narrator_mic`), not voice 1.
        0 => "no voice yet \u{2014} click for voice 1, the one the narration is spoken in".into(),
        1 => "voice 1: the narration is spoken in this voice \u{2014} click for voice 2".into(),
        slot if slot >= NARRATOR_SLOTS as u32 => {
            format!("voice {slot} \u{2014} click for voice 1")
        }
        slot => format!("voice {slot} \u{2014} click for voice {}", slot + 1),
    }
}

/// §4's ⚠ on a file whose name carries no timestamp: such a file starts where the session does.
pub fn warning(source: &Source) -> Option<&'static str> {
    clock::name_stamp(base_name(&source.path))
        .is_none()
        .then_some(WARN_TIP)
}

/// Its dedicated microphone when it has one, else the first recording with that number.
pub fn narrator_of(project: &Project, slot: u32) -> Option<&str> {
    if slot == 0 {
        return None;
    }
    project
        .sources
        .iter()
        .find(|source| source.narrator == slot && !source.footage)
        .or_else(|| {
            project
                .sources
                .iter()
                .find(|source| source.narrator == slot)
        })
        .map(|source| source.path.as_str())
}

pub fn remove(project: &mut Project, index: usize) -> Option<Source> {
    if index >= project.sources.len() {
        return None;
    }
    let removed = project.sources.remove(index);
    prune_folded(project);
    Some(removed)
}

pub fn removal_status(path: &str, left: usize) -> String {
    format!("removed {} -- {left} source(s) left", base_name(path))
}

/// Two sources Prepare would file under one folder: the same stem ([`crate::audio_task::source_lane`]).
pub fn clash(project: &Project) -> Option<(String, String)> {
    let mut seen: Vec<(String, &str)> = vec![];
    for source in &project.sources {
        let lane = crate::audio_task::source_lane(&source.path);
        if let Some((_, first)) = seen.iter().find(|(earlier, _)| *earlier == lane) {
            return Some(((*first).to_string(), source.path.clone()));
        }
        seen.push((lane, &source.path));
    }
    None
}

pub fn clash_log(a: &str, b: &str) -> String {
    let base = base_name(a)
        .rsplit_once('.')
        .map_or(base_name(a), |(stem, _)| stem);
    format!("!!! {a} and {b} are both inputs/{base} -- rename one")
}

pub fn clash_status(a: &str, b: &str) -> String {
    format!(
        "{} and {} have the same name \u{2014} rename one",
        base_name(a),
        base_name(b)
    )
}

pub fn clean_on_load(project: &mut Project, report: &mut Vec<String>) {
    for source in &mut project.sources {
        if source.narrator > NARRATOR_SLOTS as u32 {
            report.push(format!(
                "{}: voice {} is past the last one -- voice 1",
                base_name(&source.path),
                source.narrator
            ));
            source.narrator = 1;
        } else if source.narrator == 0 {
            source.narrator = 1;
        }
    }
    for source in &mut project.sources {
        if source.footage && !is_video(Path::new(base_name(&source.path))) {
            report.push(format!(
                "{}: an audio file has no frames -- not footage",
                base_name(&source.path)
            ));
            source.footage = false;
        }
    }
}

pub fn tick_track(project: &mut Project, index: usize, track: u32, on: bool) -> bool {
    let Some(source) = project.sources.get_mut(index) else {
        return false;
    };
    // An empty list is the first stream alone (01 §2), so a tick on such a row starts from that.
    let mut ticked = ticked_tracks(source);
    if !on && ticked.len() == 1 && ticked.contains(&track) {
        return false;
    }
    ticked.retain(|held| *held != track);
    if on {
        ticked.push(track);
    }
    // Sorted and deduped, so the lane order follows the file's own stream order.
    ticked.sort_unstable();
    ticked.dedup();
    source.tracks = ticked;
    true
}

/// 0-based stream indices (01 §2's `tracks`); none listed means the first stream alone.
pub fn ticked_tracks(source: &Source) -> Vec<u32> {
    if source.tracks.is_empty() {
        vec![0]
    } else {
        source.tracks.clone()
    }
}

/// Which streams are still read is probe state (§5), so the caller passes it in.
pub fn tracks_dimmed(any_track_out: bool) -> bool {
    any_track_out
}

pub fn tracks_face(source: &Source, stream_count: usize) -> Option<String> {
    if stream_count < 2 {
        return None;
    }
    Some(format!("{}/{}", ticked_tracks(source).len(), stream_count))
}

pub const GROUP_FOLD_TIP: &str = "Show or hide the files of this group";
pub const GROUP_REMOVE_TIP: &str =
    "Remove every file of this group from this session \u{2014} the files themselves are left alone;\n\
     a sound recording that is in another group too only leaves this one";

pub fn group_name(typed: &str) -> String {
    typed.trim().to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Row(usize),
    Group { name: String, members: Vec<usize> },
}

/// Rows in the session's order; a group stands where its first file does, all its files under it, and a file of
/// several groups under each.
pub fn lines(project: &Project) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    for (index, source) in project.sources.iter().enumerate() {
        if source.groups.is_empty() {
            out.push(Line::Row(index));
            continue;
        }
        for group in &source.groups {
            let held = out.iter_mut().find_map(|line| match line {
                Line::Group { name, members } if name == group => Some(members),
                _ => None,
            });
            match held {
                Some(members) => members.push(index),
                None => out.push(Line::Group {
                    name: group.clone(),
                    members: vec![index],
                }),
            }
        }
    }
    out
}

pub fn group_members(project: &Project, group: &str) -> Vec<usize> {
    project
        .sources
        .iter()
        .enumerate()
        .filter(|(_, source)| source.groups.iter().any(|each| each == group))
        .map(|(index, _)| index)
        .collect()
}

/// The files that are this group's alone: a recording shared with another group is nobody's one voice.
fn own_members(project: &Project, group: &str) -> Vec<usize> {
    group_members(project, group)
        .into_iter()
        .filter(|&index| project.sources[index].groups.len() == 1)
        .collect()
}

/// How many files a group holds, dimmed after its name as a file's length is.
pub fn files_face(files: usize) -> String {
    format!("{files} file{}", if files == 1 { "" } else { "s" })
}

pub fn group_all(project: &Project, group: &str, on: impl Fn(&Source) -> Option<bool>) -> bool {
    let held: Vec<bool> = group_members(project, group)
        .into_iter()
        .filter_map(|index| on(&project.sources[index]))
        .collect();
    !held.is_empty() && held.iter().all(|each| *each)
}

pub fn group_any(project: &Project, group: &str, has: impl Fn(&Source) -> bool) -> bool {
    group_members(project, group)
        .into_iter()
        .any(|index| has(&project.sources[index]))
}

pub fn is_video_row(source: &Source) -> bool {
    is_video(Path::new(base_name(&source.path)))
}

pub fn group_voice(project: &Project, group: &str) -> Option<u32> {
    let members = own_members(project, group);
    let first = project.sources.get(*members.first()?)?.narrator.max(1);
    members
        .iter()
        .all(|index| project.sources[*index].narrator.max(1) == first)
        .then_some(first)
}

pub fn group_voice_face(voice: Option<u32>) -> String {
    match voice {
        Some(voice) => voice.to_string(),
        None => "\u{2026}".to_string(),
    }
}

pub fn group_set_sepvoice(project: &mut Project, group: &str, on: bool) -> usize {
    group_members(project, group)
        .into_iter()
        .filter(|index| set_sepvoice(project, *index, on))
        .count()
}

/// One voice for the whole group: the one after the header's (after the first row's when they differ).
pub fn group_cycle_voice(project: &mut Project, group: &str) -> u32 {
    let members = own_members(project, group);
    let Some(first) = members.first().copied() else {
        return 1;
    };
    let next = cycle_narrator(project, first);
    for index in members {
        project.sources[index].narrator = next;
    }
    next
}

/// Every file of the group leaves the session, but one that is in another group too, which only leaves this one.
pub fn group_remove(project: &mut Project, group: &str) -> usize {
    let mut members = group_members(project, group);
    members.reverse();
    let mut gone = 0;
    for index in members {
        let groups = &mut project.sources[index].groups;
        if groups.len() > 1 {
            groups.retain(|each| each != group);
        } else if remove(project, index).is_some() {
            gone += 1;
        }
    }
    prune_folded(project);
    gone
}

pub fn group_removal_status(group: &str, gone: usize, left: usize) -> String {
    format!("removed group {group} ({gone} file(s)) -- {left} source(s) left")
}

pub const ADD_FOLDER_LABEL: &str = "Folder\u{2026}";
pub const ADD_MENU_LABEL: &str = "Add sources\u{2026}";
pub const ADD_MENU_TIP: &str =
    "Add recordings or footage \u{2014} picked as files, or as every file of a folder";
pub const ADD_FOLDER_TIP: &str =
    "Add every recording and video of a folder \u{2014} the files directly in it, not those of folders inside it";

pub fn groups(project: &Project) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for group in project.sources.iter().flat_map(|source| &source.groups) {
        if !out.contains(group) {
            out.push(group.clone());
        }
    }
    out
}

pub fn is_folded(project: &Project, group: &str) -> bool {
    project.folded_groups.iter().any(|each| each == group)
}

pub fn set_folded(project: &mut Project, group: &str, on: bool) {
    project.folded_groups.retain(|each| each != group);
    if on {
        project.folded_groups.push(group.to_string());
    }
}

/// A fold whose group's last file left is forgotten.
pub fn prune_folded(project: &mut Project) {
    let standing = groups(project);
    project.folded_groups.retain(|each| standing.contains(each));
}

pub fn leave_group(project: &mut Project, index: usize, group: &str) -> bool {
    let Some(source) = project.sources.get_mut(index) else {
        return false;
    };
    let held = source.groups.len();
    source.groups.retain(|each| each != group);
    if source.groups.len() == held {
        return false;
    }
    prune_folded(project);
    true
}

/// The selection bar's Group: a camera is in one group, so a video moves; a sound recording joins, staying in its
/// others. `false` when nothing changed.
pub fn put_into_group(project: &mut Project, index: usize, group: &str) -> bool {
    let group = group_name(group);
    let Some(source) = project.sources.get_mut(index) else {
        return false;
    };
    if group.is_empty() || source.groups.contains(&group) {
        return false;
    }
    if is_video_row(source) {
        source.groups = vec![group];
    } else {
        source.groups.push(group);
    }
    prune_folded(project);
    true
}

/// A row's length, dimmed beside its name: `m:ss`, `h:mm:ss` from an hour.
pub fn length_face(seconds: f64) -> String {
    let whole = seconds.max(0.0).round() as u64;
    let (hours, minutes, seconds) = (whole / 3600, whole / 60 % 60, whole % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// The bar's one button: how many files are checked, and that a click unchecks them.
pub fn checked_face(count: usize) -> String {
    format!("\u{2715} {count}")
}

pub fn checked_tip(count: usize) -> String {
    format!("{count} file(s) checked \u{2014} click to uncheck them")
}

/// A double click on a header's name: every file and the fold follow the new name.
pub fn rename_group(project: &mut Project, from: &str, to: &str) -> Result<String, String> {
    let to = group_name(to);
    if to.is_empty() {
        return Err("a group needs a name".to_string());
    }
    if to == from {
        return Ok(format!("group {from} keeps its name"));
    }
    if groups(project).contains(&to) {
        return Err(format!("a group named {to} is already in the list"));
    }
    for groups in project.sources.iter_mut().map(|source| &mut source.groups) {
        for each in groups.iter_mut().filter(|each| *each == from) {
            *each = to.clone();
        }
    }
    for each in project
        .folded_groups
        .iter_mut()
        .filter(|each| *each == from)
    {
        *each = to.clone();
    }
    crate::group_time::rename(project, from, &to);
    Ok(format!("group {from} is now {to}"))
}
