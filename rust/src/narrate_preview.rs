//! F4.5 Preview the cut with narration (`spec/07-narrate.md` F4.5, S1–S6).

use crate::cut::Seg;
use crate::cut_hear;
use crate::narrate_screen::AUDITION_LEAD_SECONDS;
use crate::narration::Entry;

/// P.eng.narrationMaxExtendSeconds: how long past its end a clip is held while a line still speaks.
pub const MAX_EXTEND_SECONDS: f64 = 4.0;

pub const NOTHING_TO_PREVIEW: &str = "nothing to preview yet \u{2014} cut some clips first";

/// S1: the cued second is on no recording, so the frame would sit black while the transport claimed to play.
pub const NO_RECORDING_AT_START: &str = "no recording covers the start of the cut";

pub fn synthesizing(line: usize) -> String {
    format!("synthesizing line {}", line + 1)
}

pub fn line_ready(line: usize) -> String {
    format!("line {} ready", line + 1)
}

pub fn failed_playing_on(line: usize) -> String {
    format!("line {} failed -- see log; playing on without it", line + 1)
}

pub fn sticky_failed(line: usize) -> String {
    format!(
        "line {} failed to synthesize \u{2014} see log; its \u{25b6} retries",
        line + 1
    )
}

pub const PLAY_ICON: &str = "\u{25b6}";

/// S1: play from the line, else the cut's start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Start {
    Play(f64),
    NoClips,
    Uncovered { at: f64 },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pressed {
    Refused(String),
    Playing { from: f64 },
    Paused,
}

impl Pressed {
    pub fn playing(&self) -> bool {
        matches!(self, Self::Playing { .. })
    }
}

pub fn press_picture(
    playing: bool,
    segs: &[Seg],
    line_start: Option<f64>,
    covered: &[(f64, f64)],
) -> Pressed {
    if playing {
        return Pressed::Paused;
    }
    match start_point(segs, line_start, covered) {
        Start::Play(at) => Pressed::Playing { from: at },
        Start::NoClips => Pressed::Refused(NOTHING_TO_PREVIEW.to_string()),
        Start::Uncovered { .. } => Pressed::Refused(NO_RECORDING_AT_START.to_string()),
    }
}

/// S1: inside a line, at its start; else at the red line when a clip holds it; else the next clip after it.
/// `None` past the last clip, which [`start_point`] reads as the cut's own start.
pub fn cue_from(playhead: f64, segs: &[Seg], entries: &[Entry]) -> Option<f64> {
    if let Some(index) = line_at(playhead, entries) {
        return Some(entries[index].s + entries[index].at);
    }
    let mut clips: Vec<(f64, f64)> = segs
        .iter()
        .filter(|seg| seg.e > seg.s)
        .map(|seg| (seg.s, seg.e))
        .collect();
    clips.sort_by(|a, b| a.0.total_cmp(&b.0));
    if clips.iter().any(|(s, e)| playhead >= *s && playhead < *e) {
        return Some(playhead);
    }
    clips.iter().find(|(s, _)| *s > playhead).map(|(s, _)| *s)
}

pub fn start_point(segs: &[Seg], line: Option<f64>, covered: &[(f64, f64)]) -> Start {
    let Some(first) = segs.first() else {
        return Start::NoClips;
    };
    let at = line.unwrap_or(first.s);
    let shown = covered.iter().any(|(from, to)| at >= *from && at < *to);
    if shown {
        return Start::Play(at);
    }
    Start::Uncovered { at }
}

pub fn line_end(index: usize, entries: &[Entry]) -> f64 {
    let entry = &entries[index];
    entries
        .iter()
        .skip(index + 1)
        .find(|next| same_clip(next, entry) && !next.text.trim().is_empty())
        .map_or(entry.e, |next| next.s + next.at)
}

/// S2: from the line's own start (`s + at`) to wherever its window ends.
pub fn line_at(t: f64, entries: &[Entry]) -> Option<usize> {
    (0..entries.len()).find(|&index| {
        let entry = &entries[index];
        !entry.text.trim().is_empty() && t >= entry.s + entry.at && t < line_end(index, entries)
    })
}

/// Same bounds: the record stores the cut's own seconds, which keeps "the same clip" exact after an edit.
fn same_clip(one: &Entry, other: &Entry) -> bool {
    one.s == other.s && one.e == other.e
}

/// On disk, not yet spoken, or refused by the server and remembered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Take {
    Exists,
    Missing,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tick {
    /// Still inside the same line's seconds, or over a clip with no line.
    Idle,
    Hold,
    Pause,
    SkipTo(f64),
    Speak {
        line: usize,
        offset: f64,
    },
    Synthesize {
        line: usize,
    },
    Mute {
        line: usize,
    },
}

pub fn tick(
    t: f64,
    segs: &[Seg],
    entries: &[Entry],
    takes: &[Take],
    speaking: Option<usize>,
) -> Tick {
    if cut_hear::scene_at(segs, t).is_some() {
        let Some(line) = line_at(t, entries) else {
            return Tick::Idle;
        };
        let entry = &entries[line];
        let offset = t - (entry.s + entry.at);
        return match takes.get(line).copied().unwrap_or(Take::Missing) {
            Take::Exists if speaking == Some(line) => Tick::Idle,
            Take::Exists => Tick::Speak { line, offset },
            Take::Missing => Tick::Synthesize { line },
            Take::Failed => Tick::Mute { line },
        };
    }
    if let Some(line) = speaking.filter(|line| entries.get(*line).is_some()) {
        if t < entries[line].e + MAX_EXTEND_SECONDS {
            return Tick::Hold;
        }
    }
    match segs
        .iter()
        .filter(|seg| seg.s > t)
        .min_by(|left, right| left.s.total_cmp(&right.s))
    {
        Some(next) => Tick::SkipTo(next.s),
        None => Tick::Pause,
    }
}

pub fn advance(t: f64, delta: f64, rate: f64, segs: &[Seg]) -> f64 {
    let Some(scene) = cut_hear::scene_at(segs, t).and_then(|index| segs.get(index)) else {
        return t;
    };
    ((t + delta * rate).max(0.0)).min(scene.e)
}

pub fn resume_after_synthesis(frozen: f64, line_start: f64, ok: bool) -> f64 {
    if ok {
        line_start
    } else {
        frozen
    }
}

/// S2: the takes the server has already refused.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Failed {
    wavs: Vec<String>,
}

impl Failed {
    pub fn add(&mut self, wav: &str) {
        if !self.holds(wav) {
            self.wavs.push(wav.to_string());
        }
    }

    /// A known-bad take: the clip simply runs mute.
    pub fn holds(&self, wav: &str) -> bool {
        self.wavs.iter().any(|known| known == wav)
    }

    /// Clears the failure first, so a second failure is noticed as a second failure.
    pub fn retry(&mut self, wav: &str) -> bool {
        let before = self.wavs.len();
        self.wavs.retain(|known| known != wav);
        self.wavs.len() != before
    }
}

/// S3 (`ducked by the game volume`).
pub fn duck(line_speaking: bool, game_volume: f64) -> f64 {
    if line_speaking {
        game_volume
    } else {
        1.0
    }
}

/// S4: a seek into a gap goes back to the previous clip's end or on to the next start (gaps are not in the video).
pub const SCRUB_EDGE_SECONDS: f64 = 0.05;

/// The second a seek's clock reads, not where the player is cued ([`snap_seek`]): going back, `SCRUB_EDGE_SECONDS`
/// inside the clip nearest behind, so the reading is inside the clip whose frame shows.
pub fn snap_clock(t: f64, segs: &[Seg], forward: bool) -> f64 {
    if forward || cut_hear::scene_at(segs, t).is_some() {
        return snap_seek(t, segs, true);
    }
    segs.iter()
        .filter(|seg| seg.e <= t)
        .max_by(|left, right| left.e.total_cmp(&right.e))
        .map_or(t, |seg| (seg.e - SCRUB_EDGE_SECONDS).max(seg.s))
}

pub fn snap_seek(t: f64, segs: &[Seg], forward: bool) -> f64 {
    if cut_hear::scene_at(segs, t).is_some() {
        return t;
    }
    if forward {
        // Not the first in the list: segments are stored in session order, and "ahead" is about seconds.
        return segs
            .iter()
            .filter(|seg| seg.s > t)
            .min_by(|left, right| left.s.total_cmp(&right.s))
            .map_or(t, |seg| seg.s);
    }
    segs.iter()
        .filter(|seg| seg.e <= t)
        .max_by(|left, right| left.e.total_cmp(&right.e))
        .map_or(t, |seg| seg.e)
}

/// S5: [`AUDITION_LEAD_SECONDS`] ahead of the line, never before its clip starts, nor into another line's seconds.
pub fn lead_in(target: usize, entries: &[Entry]) -> f64 {
    let entry = &entries[target];
    let start = entry.s + entry.at;
    let ahead = start - AUDITION_LEAD_SECONDS;
    let before = ahead.max(entry.s);
    match line_at(before, entries) {
        Some(other) if other != target => start,
        _ => before,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stopped {
    pub picture_paused: bool,
    pub voice_paused: bool,
    pub started: bool,
    pub play_button: &'static str,
}

/// S6: both players stop together, and ▶ is the run's button again rather than a row's pause.
pub fn stop() -> Stopped {
    Stopped {
        picture_paused: true,
        voice_paused: true,
        started: false,
        play_button: PLAY_ICON,
    }
}

pub const HANDED_BACK: &str = "\u{25b6} is the step's again \u{2014} the preview stopped";

/// `None` unless both players really stopped: a hand-built `Stopped` with one running must not announce it.
pub fn hand_play_back(stopped: Stopped) -> Option<&'static str> {
    if stopped.picture_paused && stopped.voice_paused && !stopped.started {
        Some(HANDED_BACK)
    } else {
        None
    }
}
