//! The sources list (spec/03-shell.md §4) — one row per file, and what each file is for.

use std::path::Path;

use crate::add_sources::is_video;
use crate::clock;
use crate::prepare::base_name;
use crate::project::{Project, Source};
use crate::run::NARRATOR_SLOTS;

pub const ROW_KEY: &str = "\n\nThe symbols on every row, in order:\n\
    🎥 footage — frames come out of it, and the cut is made of it\n\
    🔈 sound — a video's own sound is used; off, it hears the separate recording\n\
    🎤 narrator — which of the voices this is; 1 speaks the narration\n\
    ✂ split the voice off — ▶ separates it into the voice and the rest\n\
    🗑 remove — off this list; the file itself is left alone";

/// §4's strings, in the words the spec gives them.
pub const ADD_TIP: &str =
    "Add recordings or footage \u{2014} several at once; each is copied into the \
    project's sources/ folder, so the project holds everything it needs";
pub const LIST_TIP: &str =
    "Every file here is transcribed, and placed on the session clock by the \
    timestamp in its name";
pub const FOOTAGE_TIP: &str = "Footage \u{2014} frames come out of this file and it can be cut.\n\
    Off: it is only listened to, which is what a video kept for its audio wants.";
pub const SOUND_TIP: &str = "Sound \u{2014} this video's own sound is used.\n\
    Off: its own sound is not used; the video hears the separate recording\n\
    that ran at the same time (\u{25b6} lines the two up by their sound).";
pub const SOUND_FROM_TIP: &str = "Which sound this video hears while its own is off.\n\
    Nothing ticked: the sound recording that ran at the same time.\n\
    One ticked: that recording. Several: their mix (\u{25b6} lines them up by their sound).";
pub const NARRATOR_TIP: &str = "Which voice this is. 0 clicks in: nobody yet.\n\
    1 is the voice the narration is spoken in; 2\u{2013}4 are the rest of the group.";
pub const SEPARATE_TIP: &str =
    "Split the voice off \u{2014} on \u{25b6} this recording is separated into the\n\
    voice and everything else. This row keeps everything else; the voice\n\
    is added as a track of its own, so it can be cut and mixed apart.";
pub const REMOVE_TIP: &str = "Remove from this session \u{2014} the file itself is left alone";
pub const TRACKS_TITLE: &str = "Audio tracks in this file";
pub const WARN_TIP: &str = "No timestamp in the file name \u{2014} this file starts where the\n\
    session does, which is only right if it was rolling from the start.\n\
    Rename it with when the recording STARTED, like\n\
    clip_2026-08-08_19-55-15.mkv \u{2014} most recorders already do \u{2014} or drag it\n\
    into place with the right mouse button on the Cut page.";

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

/// One control on a row, in the order §4 lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Footage,
    /// §4 (new): whether a video's own sound is used (04 F1.15).
    Sound,
    /// §4 (new, 2026-11-22): a clip from elsewhere, not a recording of the session (`Source::clip`).
    Clip,
    Narrator,
    Name,
    Tracks,
    Warning,
    Separate,
    Remove,
}

/// The row's name as §4 shows it: the file's own name, the last part of the stored path whichever
/// of the one path rule's three spellings it uses (01 §2).
pub fn row_name(path: &str) -> String {
    base_name(path).to_owned()
}

/// The row's controls as §4 lists them, with the two probe-dependent ones resolved: `stream_count` is
/// how many audio streams the file turned out to have and `any_track_out` whether any ticked one is
/// still being read (F1.x owns probing). A track button on a row whose tracks are all out would open a
/// menu over audio that is not there yet, so it is dropped rather than dimmed to a dead click.
pub fn controls(source: &Source, stream_count: usize, any_track_out: bool) -> Vec<Control> {
    let mut controls = row_controls(source, stream_count);
    if controls.contains(&Control::Tracks) && tracks_dimmed(any_track_out) {
        controls.retain(|control| *control != Control::Tracks);
    }
    controls
}

/// The controls this row shows, in order.
pub fn row_controls(source: &Source, stream_count: usize) -> Vec<Control> {
    let mut controls = vec![];
    if is_video(Path::new(base_name(&source.path))) {
        controls.push(Control::Footage);
        controls.push(Control::Sound);
        controls.push(Control::Clip);
    }
    controls.push(Control::Narrator);
    controls.push(Control::Name);
    if stream_count >= 2 {
        controls.push(Control::Tracks);
    }
    // A clip from elsewhere has no time in the session to read off its name, so none is missing.
    if !source.clip && clock::name_stamp(base_name(&source.path)).is_none() {
        controls.push(Control::Warning);
    }
    // Greyed on a split product (see `separable`), never dropped: a row without it would pull the
    // trash to a different x than its neighbours.
    controls.push(Control::Separate);
    controls.push(Control::Remove);
    controls
}

/// §4's three-line explanation over the track checks: what a tick means, said once instead of on
/// every check.
pub const TRACKS_HELP: &str =
    "Each ticked track becomes a lane of its own, mixed like a separate\n\
    recording. Untick one and its audio leaves the session; the last one\n\
    cannot come off, because a row that hears nothing has no transcript to fix.";

pub fn last_track_says(track: u32) -> String {
    format!("track {track} is the only one left -- a row must hear something")
}

/// Whether this row's voice can still be split off: a half of a split has no voice left to take off
/// a voice, so its scissors are dead rather than gone.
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

pub fn toggle_footage(project: &mut Project, index: usize, on: bool) -> bool {
    let Some(source) = project.sources.get_mut(index) else {
        return false;
    };
    if !is_video(Path::new(base_name(&source.path))) {
        return false;
    }
    source.footage = on;
    true
}

/// §4's sound button: `on` = the video's own sound is used. Only a video has the button: a sound
/// recording with its sound off would be a row that is nothing.
/// §4's 🎞: what a clip from elsewhere is, said where the switch is.
pub const CLIP_TIP: &str =
    "Clip from elsewhere \u{2014} not a recording of this session (a demo filmed apart,\n\
    a video from the web). \u{25b6} Prepare takes only its frames. On the Cut page it has a row\n\
    of its own, starting at 0:00: drag its name to where it belongs, then select on its row\n\
    and press \u{ff0b} Add to show it there.";

/// §4's 🎞 on a video row: a clip from elsewhere, or a recording of the session again. A clip is footage (its
/// frames are taken), so marking one marks it footage too. `false` for a row that is not a video.
pub fn set_clip(project: &mut Project, index: usize, on: bool) -> bool {
    let Some(source) = project.sources.get_mut(index) else {
        return false;
    };
    if !is_video(Path::new(base_name(&source.path))) {
        return false;
    }
    source.clip = on;
    if on {
        source.footage = true;
    }
    true
}

/// 🎞 on the header: every video of the group a clip from elsewhere, or none.
pub fn group_set_clip(project: &mut Project, group: &str, on: bool) -> usize {
    group_members(project, group)
        .into_iter()
        .filter(|index| set_clip(project, *index, on))
        .count()
}

pub fn set_own_sound(project: &mut Project, index: usize, on: bool) -> bool {
    let Some(source) = project.sources.get_mut(index) else {
        return false;
    };
    if !is_video(Path::new(base_name(&source.path))) {
        return false;
    }
    source.sound_off = !on;
    true
}

/// §4's sound chooser lists these: the session's sound recordings (every row that is not a video), by row name.
pub fn sound_recordings(project: &Project) -> Vec<String> {
    project
        .sources
        .iter()
        .filter(|source| !is_video(Path::new(base_name(&source.path))))
        .map(|source| crate::audio_task::source_lane(&source.path))
        .collect()
}

/// §4's sound chooser, one tick: link the video at `index` to the recording `name`, or take the link away.
/// Only a video is linked, and only to a sound recording of the list.
pub fn set_sound_link(project: &mut Project, index: usize, name: &str, on: bool) -> bool {
    if !sound_recordings(project).iter().any(|each| each == name) {
        return false;
    }
    let Some(source) = project.sources.get_mut(index) else {
        return false;
    };
    if !is_video(Path::new(base_name(&source.path))) {
        return false;
    }
    source.sound_from.retain(|each| each != name);
    if on {
        source.sound_from.push(name.to_string());
    }
    true
}

/// The chooser's face: what the video hears while its own sound is off.
pub fn sound_from_face(linked: &[String]) -> String {
    match linked {
        [] => "auto".to_string(),
        [one] => one.clone(),
        many => format!("{} recordings", many.len()),
    }
}

/// The status line after a tick in the chooser.
pub fn sound_from_status(name: &str, linked: &[String]) -> String {
    match linked {
        [] => format!("{name}: it hears the sound recording that ran at the same time"),
        [one] => format!("{name}: it hears {one}"),
        many => format!("{name}: it hears the mix of {}", many.join(" and ")),
    }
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

/// The tooltip §4 puts on the narrator button: what the row is now, and that a click moves it on.
/// Slot 1 gets the extra sentence because it is the one that matters (F2.14 reads it as the
/// narration's voice).
pub fn slot_tip(slot: u32) -> String {
    match slot {
        // Nought is nobody (`is_narrator_mic`): not voice 1, which a click makes it (first rewrite: said voice 1).
        0 => "no voice yet \u{2014} click for voice 1, the one the narration is spoken in".into(),
        1 => "voice 1: the narration is spoken in this voice \u{2014} click for voice 2".into(),
        slot if slot >= NARRATOR_SLOTS as u32 => {
            format!("voice {slot} \u{2014} click for voice 1")
        }
        slot => format!("voice {slot} \u{2014} click for voice {}", slot + 1),
    }
}

/// The row's warning badge, or nothing when there is nothing to warn about: §4 puts ⚠ on a file
/// whose name carries no timestamp, because such a file starts where the session does.
pub fn warning(source: &Source) -> Option<&'static str> {
    clock::name_stamp(base_name(&source.path))
        .is_none()
        .then_some(WARN_TIP)
}

/// The recording a voice is taken from: its dedicated microphone when it has one, else the first
/// recording with that number (§5's lane naming, Narrate's voice and Produce's readouts all want
/// one file).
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
    // A video linked to the row that left hears what is still there (§4's chooser).
    let gone = crate::audio_task::source_lane(&removed.path);
    for source in &mut project.sources {
        source.sound_from.retain(|each| each != &gone);
    }
    prune_folded(project);
    Some(removed)
}

/// The status line after a row was removed: which file left the list, and how many are left in it.
pub fn removal_status(path: &str, left: usize) -> String {
    format!("removed {} -- {left} source(s) left", base_name(path))
}

/// Two sources Prepare would file under one folder: the name without its extension, as every stage names it
/// ([`crate::audio_task::source_lane`]). First rewrite: whole names were compared, so `talk.mkv` beside `talk.wav`
/// passed and both wrote into `inputs/talk`.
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

/// The status line for a clash, in the words §4 gives it.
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

/// The audio streams a row hears, as 0-based stream indices (01 §2's `tracks`): what it lists, or
/// the first stream alone when it lists none, which is how a project written before the menu
/// existed reads.
pub fn ticked_tracks(source: &Source) -> Vec<u32> {
    if source.tracks.is_empty() {
        vec![0]
    } else {
        source.tracks.clone()
    }
}

/// Whether the row's track button is dimmed: §4 dims it "while any track is out", and which streams
/// are still being read is probe state (§5), so the caller passes it in rather than this module
/// guessing at it.
pub fn tracks_dimmed(any_track_out: bool) -> bool {
    any_track_out
}

pub fn tracks_face(source: &Source, stream_count: usize) -> Option<String> {
    if stream_count < 2 {
        return None;
    }
    Some(format!("{}/{}", ticked_tracks(source).len(), stream_count))
}

// ---- §4's groups -------------------------------------------------------------------------------------

/// The group box beside "Add source files…".
pub const GROUP_PLACEHOLDER: &str = "group (optional)";
pub const GROUP_TIP: &str =
    "A name for the files added next \u{2014} one take, one camera, one day.\n\
     Files of one group sit under one header in the list, and the header's\n\
     buttons set every file of the group at once. Empty: no group.";
pub const GROUP_FOLD_TIP: &str = "Show or hide the files of this group";
pub const GROUP_REMOVE_TIP: &str =
    "Remove every file of this group from this session \u{2014} the files themselves are left alone";

/// What the box holds, as a group name: the ends trimmed, nothing else changed.
pub fn group_name(typed: &str) -> String {
    typed.trim().to_string()
}

/// One line of §4's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// A row with no group, drawn as it always was.
    Row(usize),
    /// A group's header, then its rows (indices into `sources`), in the list's order.
    Group { name: String, members: Vec<usize> },
}

/// The list as it is drawn: rows in the session's order, a group standing where its first file does with
/// all its files under it.
pub fn lines(project: &Project) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    for (index, source) in project.sources.iter().enumerate() {
        if source.group.is_empty() {
            out.push(Line::Row(index));
            continue;
        }
        let held = out.iter_mut().find_map(|line| match line {
            Line::Group { name, members } if *name == source.group => Some(members),
            _ => None,
        });
        match held {
            Some(members) => members.push(index),
            None => out.push(Line::Group {
                name: source.group.clone(),
                members: vec![index],
            }),
        }
    }
    out
}

/// The rows of one group.
pub fn group_members(project: &Project, group: &str) -> Vec<usize> {
    project
        .sources
        .iter()
        .enumerate()
        .filter(|(_, source)| !group.is_empty() && source.group == group)
        .map(|(index, _)| index)
        .collect()
}

/// The header's name: the group and how many files it holds.
pub fn group_face(group: &str, files: usize) -> String {
    format!(
        "{group} \u{2014} {files} file{}",
        if files == 1 { "" } else { "s" }
    )
}

/// A header toggle is pressed in when every row that has the control has it on.
pub fn group_all(project: &Project, group: &str, on: impl Fn(&Source) -> Option<bool>) -> bool {
    let held: Vec<bool> = group_members(project, group)
        .into_iter()
        .filter_map(|index| on(&project.sources[index]))
        .collect();
    !held.is_empty() && held.iter().all(|each| *each)
}

/// Whether any row of the group has the control at all (a group of sound recordings has no 🎥).
pub fn group_any(project: &Project, group: &str, has: impl Fn(&Source) -> bool) -> bool {
    group_members(project, group)
        .into_iter()
        .any(|index| has(&project.sources[index]))
}

pub fn is_video_row(source: &Source) -> bool {
    is_video(Path::new(base_name(&source.path)))
}

/// The header's voice: the number every row carries, or none when they differ.
pub fn group_voice(project: &Project, group: &str) -> Option<u32> {
    let members = group_members(project, group);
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

/// 🎥 on the header: every video of the group. Answers how many rows it set.
pub fn group_set_footage(project: &mut Project, group: &str, on: bool) -> usize {
    group_members(project, group)
        .into_iter()
        .filter(|index| toggle_footage(project, *index, on))
        .count()
}

/// 🔈 on the header: every video of the group.
pub fn group_set_own_sound(project: &mut Project, group: &str, on: bool) -> usize {
    group_members(project, group)
        .into_iter()
        .filter(|index| set_own_sound(project, *index, on))
        .count()
}

/// 🗣 on the header: every row of the group that can be split.
pub fn group_set_sepvoice(project: &mut Project, group: &str, on: bool) -> usize {
    group_members(project, group)
        .into_iter()
        .filter(|index| set_sepvoice(project, *index, on))
        .count()
}

/// 🎤 on the header: one voice for the whole group, the one after the header's (after the first row's
/// when the rows differ).
pub fn group_cycle_voice(project: &mut Project, group: &str) -> u32 {
    let members = group_members(project, group);
    let Some(first) = members.first().copied() else {
        return 1;
    };
    let next = cycle_narrator(project, first);
    for index in members {
        project.sources[index].narrator = next;
    }
    next
}

/// 🗑 on the header: every row of the group leaves the list. Answers how many left.
pub fn group_remove(project: &mut Project, group: &str) -> usize {
    let mut members = group_members(project, group);
    members.reverse();
    let gone = members
        .into_iter()
        .filter(|index| remove(project, *index).is_some())
        .count();
    prune_folded(project);
    gone
}

pub fn group_removal_status(group: &str, gone: usize, left: usize) -> String {
    format!("removed group {group} ({gone} file(s)) -- {left} source(s) left")
}

pub const UNGROUP_TIP: &str = "Take this file out of its group";
pub const TO_GROUP_TIP: &str = "Put this file into a group";
pub const ADD_FOLDER_LABEL: &str = "Folder\u{2026}";
pub const ADD_MENU_LABEL: &str = "Add sources\u{2026}";
pub const ADD_MENU_TIP: &str =
    "Add recordings or footage \u{2014} picked as files, or as every file of a folder";
pub const ADD_FOLDER_TIP: &str =
    "Add every recording and video of a folder \u{2014} the files directly in it, not those of folders inside it";

/// The groups of the list, in the order they stand.
pub fn groups(project: &Project) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for source in &project.sources {
        if !source.group.is_empty() && !out.contains(&source.group) {
            out.push(source.group.clone());
        }
    }
    out
}

pub fn is_folded(project: &Project, group: &str) -> bool {
    project.folded_groups.iter().any(|each| each == group)
}

/// The fold arrow: kept in the project, so the list opens as it was left.
pub fn set_folded(project: &mut Project, group: &str, on: bool) {
    project.folded_groups.retain(|each| each != group);
    if on {
        project.folded_groups.push(group.to_string());
    }
}

/// A fold is a group's: one whose last file left is forgotten.
pub fn prune_folded(project: &mut Project) {
    let standing = groups(project);
    project.folded_groups.retain(|each| standing.contains(each));
}

/// − on a row: the file leaves its group and is drawn flat again. Answers the group it left.
pub fn leave_group(project: &mut Project, index: usize) -> Option<String> {
    let source = project.sources.get_mut(index)?;
    if source.group.is_empty() {
        return None;
    }
    let left = std::mem::take(&mut source.group);
    prune_folded(project);
    Some(left)
}

/// The dropdown on a flat row: the file joins a group that stands in the list.
pub fn join_group(project: &mut Project, index: usize, group: &str) -> bool {
    if group.is_empty() || !groups(project).iter().any(|each| each == group) {
        return false;
    }
    match project.sources.get_mut(index) {
        Some(source) => {
            source.group = group.to_string();
            true
        }
        None => false,
    }
}
