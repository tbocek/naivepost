//! The cut on disk: `cut/cut.json` (spec/01-project-and-files.md §3). Pure data and file format, no UI.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::layout;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cut {
    // Always written: an empty cut writes `"segs": []` (§3).
    pub segs: Vec<Seg>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub aspect: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fx: Vec<Fx>,
    // BTreeMap so a save is byte-stable for the autosave's byte compare (§2).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub shift: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub rows: BTreeMap<String, i32>,
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub nrows: i32,
    /// 05 F2.10 S5: where each clip from elsewhere starts on the session clock, by base name; set by dragging its grip.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub placed: BTreeMap<String, f64>,
    /// View only — ignored by the render (05 F2.11).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub folds: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seg {
    pub s: f64,
    pub e: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ins: String,
    /// How long a spliced insert runs; an overwriting one carries none.
    #[serde(skip_serializing_if = "is_zero_f64", default)]
    pub dur: f64,
    #[serde(skip_serializing_if = "is_zero_f64", default)]
    pub rate: f64,
    #[serde(skip_serializing_if = "is_zero_f64", default)]
    pub ss: f64,
    #[serde(skip_serializing_if = "is_false")]
    pub mute: bool,
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub cam: i32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub lane: String,
    /// Starts at a Split border, so it is never merged automatically.
    #[serde(skip_serializing_if = "is_false")]
    pub split: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fx {
    pub kind: String,
    pub t: f64,
    #[serde(skip_serializing_if = "is_zero_f64", default)]
    pub dur: f64,
    /// Seconds faded in at the start; 0 either side is a hard cut.
    #[serde(skip_serializing_if = "is_zero_f64", default)]
    pub trans: f64,
    #[serde(skip_serializing_if = "is_zero_f64", default)]
    pub tout: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ease: String,
    /// zoom: hold the region until the next zoom (true) rather than pull back.
    #[serde(skip_serializing_if = "is_false")]
    pub stay: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cx: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cy: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hf: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wf: Option<f64>,
    /// speed: 1 is its own clock, 0 is a stop.
    #[serde(skip_serializing_if = "is_zero_f64", default)]
    pub rate: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub snd: String,
    #[serde(skip_serializing_if = "is_zero_f64", default)]
    pub gain: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// svg: the drawing's file, apart from `text` so a caption is never read as a path.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub src: String,
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub cam: i32,
    #[serde(skip_serializing_if = "is_false", default)]
    pub mute: bool,
    /// audio shift: seconds the camera's sound moves against its picture, + later (06-effects.md F3.13).
    #[serde(skip_serializing_if = "is_zero_f64", default)]
    pub delay: f64,
    /// audio shift: what it covers from `t`: `"on"` to the video's end, `"scene"` the scene at `t`, `"rest"` its end.
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub reach: String,
    /// audio shift: what moves, `""` the camera's picture (its sound stays on the session clock) or `"sound"`.
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub moves: String,
    /// svg: the box is painted black behind the image, as for the full-frame still Insert places (05-cut.md F2.12 S5).
    #[serde(skip_serializing_if = "is_false", default)]
    pub fill: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectKind {
    Zoom,
    Speed,
    Text,
    Svg,
    Volume,
    Label,
    AudioShift,
}

impl EffectKind {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "zoom" => Some(Self::Zoom),
            // A stop is a speed of rate 0 (§1's "speed/stop"), not a seventh kind.
            "speed" | "stop" => Some(Self::Speed),
            "text" => Some(Self::Text),
            "svg" => Some(Self::Svg),
            "volume" => Some(Self::Volume),
            "label" => Some(Self::Label),
            "audioshift" => Some(Self::AudioShift),
            _ => None,
        }
    }
}

/// A caption's default box (06-effects.md §F3.7): 0.8 by 0.16 of the frame, centred on x, low on y.
const LOWER_THIRD: (f64, f64) = (0.5, 0.78);

fn is_false(v: &bool) -> bool {
    !*v
}

pub(crate) fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}

pub(crate) fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

impl Cut {
    pub fn row_count(&self, recording_rows: usize) -> usize {
        recording_rows.max(self.nrows.max(0) as usize)
    }

    /// Legacy `fx` spellings resolved on load, never written back (`view` → zoom, per-effect `mute` → `snd`).
    pub fn migrate_fx(&mut self) {
        for fx in &mut self.fx {
            fx.migrate();
        }
    }
}

impl Seg {
    pub fn is_insert(&self) -> bool {
        self.s == self.e && self.dur > 0.0
    }

    pub fn is_overwrite_insert(&self) -> bool {
        !self.ins.is_empty() && self.s != self.e
    }

    pub fn copy_seconds(&self) -> Option<f64> {
        self.ins
            .strip_prefix("copy:")?
            .split('?')
            .next()?
            .parse()
            .ok()
    }

    /// The asset `ins` names, by §1's path rule; `None` for a `copy:` stretch and for footage.
    pub fn insert_asset(&self, root: &Path, project: &Path) -> Option<PathBuf> {
        if self.ins.is_empty() || self.ins.starts_with("copy:") {
            return None;
        }
        let path = self.ins.split('?').next().unwrap_or_default();
        Some(layout::resolve(root, project, path))
    }
}

impl Fx {
    pub fn effect_kind(&self) -> Option<EffectKind> {
        EffectKind::parse(&self.kind)
    }

    pub fn spans(&self) -> (f64, f64) {
        (self.t, self.t + self.dur)
    }

    pub fn centre(&self) -> (f64, f64) {
        let default = match self.effect_kind() {
            Some(EffectKind::Text) => LOWER_THIRD,
            _ => (0.5, 0.5),
        };
        (self.cx.unwrap_or(default.0), self.cy.unwrap_or(default.1))
    }

    pub fn migrate(&mut self) {
        if self.kind == "view" {
            self.kind = "zoom".to_string();
        }
        crate::fx_audio_shift::migrate(self);
        if self.mute {
            self.mute = false;
            if self.snd.is_empty() {
                self.snd = "mute".to_string();
            }
        }
    }
}

pub const NO_CUT_YET: &str = "no cut yet — build one on the Cut step first";

pub fn load(tree: &layout::Tree) -> Result<Cut, String> {
    load_noted(tree).map(|(cut, _)| cut)
}

/// [`load`], with the line to log when reading changed the cut's shape: a still laid over the footage is read as
/// the full-frame ▨ Image effect ([`crate::cut_still_frame::stills_to_frames`]).
pub fn load_noted(tree: &layout::Tree) -> Result<(Cut, Option<String>), String> {
    let file = tree.cut_json();
    let text = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok((Cut::default(), None))
        }
        Err(err) => return Err(format!("{}: {err}", file.display())),
    };
    serde_json::from_str::<Cut>(&text)
        .map_err(|err| format!("{}: {err}", file.display()))
        .map(|mut cut| {
            cut.migrate_fx();
            // An image's file is named as its chooser gives it; a scene's by the one path rule (`project:…`).
            let root = std::env::current_dir().unwrap_or_default();
            let path_of = |seg: &Seg| {
                seg.insert_asset(&root, tree.dir())
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or_else(|| seg.ins.clone())
            };
            let converted = crate::cut_still_frame::stills_to_frames(&mut cut, &path_of);
            let note = crate::cut_still_frame::converted_note(&converted);
            (cut, note)
        })
}

/// The one writer of `cut.json` (§3).
pub fn save(cut: &Cut, tree: &layout::Tree) -> Result<(), String> {
    let text = serde_json::to_string_pretty(cut).map_err(|err| err.to_string())?;
    let file = tree.cut_json();
    let rel = file
        .strip_prefix(tree.dir())
        .unwrap_or(Path::new("cut/cut.json"));
    tree.write_file(rel, text.as_bytes())?;
    Ok(())
}

/// §7: the model's footage plus every insert of the cut it replaces (a re-suggest never drops one), in time order.
pub fn keep_inserts(suggested: &[Seg], current: &[Seg]) -> Vec<Seg> {
    let inserts: Vec<&Seg> = current.iter().filter(|seg| !seg.ins.is_empty()).collect();
    let mut kept: Vec<Seg> = suggested.to_vec();
    for over in inserts.iter().filter(|seg| seg.is_overwrite_insert()) {
        kept = kept
            .into_iter()
            .flat_map(|seg| outside(seg, over.s, over.e))
            .collect();
    }
    kept.extend(inserts.into_iter().cloned());
    spliced(kept)
}

fn outside(seg: Seg, from: f64, to: f64) -> Vec<Seg> {
    if !seg.ins.is_empty() || seg.e <= from || seg.s >= to {
        return vec![seg];
    }
    let mut parts = Vec::new();
    if seg.s < from {
        parts.push(Seg {
            e: from,
            ..seg.clone()
        });
    }
    if seg.e > to {
        parts.push(Seg { s: to, ..seg });
    }
    parts
}

/// The list in play order, footage cut open where a spliced card lands inside it, since the render walks the list.
pub fn spliced(segs: Vec<Seg>) -> Vec<Seg> {
    let cards: Vec<f64> = segs
        .iter()
        .filter(|seg| seg.is_insert())
        .map(|seg| seg.s)
        .collect();
    let mut out: Vec<Seg> = Vec::with_capacity(segs.len() + cards.len());
    for seg in segs {
        let mut rest = seg;
        for at in &cards {
            if rest.ins.is_empty() && rest.s < *at && *at < rest.e {
                out.push(Seg {
                    e: *at,
                    ..rest.clone()
                });
                rest.s = *at;
            }
        }
        out.push(rest);
    }
    // `total_cmp` so a fold's negative zero and a plain 0.0 cannot order two ways in one save.
    out.sort_by(|a, b| a.s.total_cmp(&b.s).then(a.e.total_cmp(&b.e)));
    out
}

pub const UNDO_DEPTH: usize = 50;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub segs: Vec<Seg>,
    pub fx: Vec<Fx>,
    pub aspect: String,
    pub shift: BTreeMap<String, f64>,
    pub rows: BTreeMap<String, i32>,
    pub nrows: i32,
    pub placed: BTreeMap<String, f64>,
}

impl Snapshot {
    pub fn of(cut: &Cut) -> Snapshot {
        Snapshot {
            segs: cut.segs.clone(),
            fx: cut.fx.clone(),
            aspect: cut.aspect.clone(),
            shift: cut.shift.clone(),
            rows: cut.rows.clone(),
            nrows: cut.nrows,
            placed: cut.placed.clone(),
        }
    }

    pub fn restore(&self, cut: &mut Cut) {
        cut.segs = self.segs.clone();
        cut.fx = self.fx.clone();
        cut.aspect = self.aspect.clone();
        cut.shift = self.shift.clone();
        cut.rows = self.rows.clone();
        cut.nrows = self.nrows;
        cut.placed = self.placed.clone();
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct History {
    snapshots: Vec<Snapshot>,
    /// Each step's number, from one process-wide counter, so no two steps of any history share one.
    marks: Vec<u64>,
    at: usize,
    base: Snapshot,
}

static NEXT_MARK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn new_mark() -> u64 {
    NEXT_MARK.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl History {
    /// The loaded cut is both the first state and the base (§2: "the last suggestion or what the page opened with").
    pub fn open(cut: &Cut) -> History {
        let now = Snapshot::of(cut);
        History {
            snapshots: vec![now.clone()],
            marks: vec![new_mark()],
            at: 0,
            base: now,
        }
    }

    pub fn note_change(&mut self, cut: &Cut) -> bool {
        let now = Snapshot::of(cut);
        if self.snapshots.get(self.at) == Some(&now) {
            return false;
        }
        self.push_snapshot(now);
        true
    }

    /// Replace the present step without a new one: a drag's later moves land here, so it costs one Undo (§7).
    pub fn amend(&mut self, cut: &Cut) {
        let now = Snapshot::of(cut);
        match self.snapshots.get_mut(self.at) {
            Some(present) => *present = now,
            None => self.push_snapshot(now),
        }
    }

    pub fn push(&mut self, cut: &Cut) {
        self.push_snapshot(Snapshot::of(cut));
    }

    fn push_snapshot(&mut self, now: Snapshot) {
        self.snapshots.truncate(self.at + 1);
        self.marks.truncate(self.at + 1);
        self.snapshots.push(now);
        self.marks.push(new_mark());
        if self.snapshots.len() > UNDO_DEPTH + 1 {
            self.snapshots.remove(0);
            self.marks.remove(0);
        }
        self.at = self.snapshots.len() - 1;
    }

    pub fn undo(&mut self) -> Option<Snapshot> {
        if self.at == 0 {
            return None;
        }
        self.at -= 1;
        Some(self.snapshots[self.at].clone())
    }

    pub fn redo(&mut self) -> Option<Snapshot> {
        if self.at + 1 >= self.snapshots.len() {
            return None;
        }
        self.at += 1;
        Some(self.snapshots[self.at].clone())
    }

    pub fn can_undo(&self) -> bool {
        self.at > 0
    }

    pub fn can_redo(&self) -> bool {
        self.at + 1 < self.snapshots.len()
    }

    pub fn suggested(&mut self, cut: &Cut) {
        self.base = Snapshot::of(cut);
    }

    pub fn revert(&mut self) -> Snapshot {
        self.push_snapshot(self.base.clone());
        self.base.clone()
    }

    pub fn base_is_the_screen(&self, cut: &Cut) -> bool {
        self.base == Snapshot::of(cut)
    }

    pub fn depth(&self) -> usize {
        self.snapshots.len()
    }

    /// The number of the step on screen; a drag's later moves keep it, every new step gets a fresh one.
    pub fn mark(&self) -> u64 {
        self.marks[self.at]
    }

    /// 05 F2.14: whether step `mark` still stands (on screen, or under the edits on screen); past [`UNDO_DEPTH`] not.
    pub fn stands_on(&self, mark: u64) -> bool {
        self.marks[..=self.at].contains(&mark)
    }
}

/// F2.13 S1: the line ↶ and ↷ both print when they moved; `left` is the segments of the state arrived at.
pub fn undone(left: usize) -> String {
    format!("undone \u{2014} {} segment(s) left", left)
}

pub const NOTHING_TO_UNDO: &str =
    "nothing to undo \u{2014} you are at the state this page opened with";

pub const NOTHING_TO_REVERT: &str = "nothing to revert \u{2014} the cut is as it was";

pub fn reverted(base_segs: usize, hand_made: usize) -> String {
    if base_segs == 0 {
        format!(
            "reverted \u{2014} {} hand-made segment(s) gone, the cut is empty",
            hand_made
        )
    } else {
        format!(
            "reverted to the {} segment(s) of the last suggestion (\u{21b6} Undo brings your edits back)",
            base_segs
        )
    }
}

pub const NOTHING_TO_CLEAR: &str = "nothing to clear \u{2014} the timeline holds no cut yet";

pub fn cleared_message(scenes: usize, effects: usize) -> String {
    format!("cleared {} scene(s) and {} effect(s)", scenes, effects)
}

pub fn cleared(cut: &Cut) -> Cut {
    Cut {
        segs: Vec::new(),
        fx: Vec::new(),
        ..cut.clone()
    }
}
