//! The shell's tab switching (spec/03-shell.md F0.1).

use std::fs;
use std::path::Path;
use std::time::Duration;

use crate::cut::{self, Seg};
use crate::layout::Tree;
use crate::narration::{self, Entry};
use crate::prepare;
use crate::project::Project;
use crate::publish;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Prepare,
    Cut,
    Narrate,
    Produce,
}

impl Page {
    pub fn label(self) -> &'static str {
        match self {
            Self::Prepare => "Prepare",
            Self::Cut => "Cut",
            Self::Narrate => "Narrate",
            Self::Produce => "Produce",
        }
    }

    pub fn all() -> [Page; 4] {
        [Self::Prepare, Self::Cut, Self::Narrate, Self::Produce]
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Prepare => "view-list-symbolic",
            Self::Cut => "edit-cut-symbolic",
            Self::Narrate => "audio-input-microphone-symbolic",
            Self::Produce => "applications-multimedia-symbolic",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Self::Prepare => {
                "The sources, their transcripts, their frames, and what the models make of them"
            }
            Self::Cut => "Choose the clips the video is made of",
            Self::Narrate => "The narration, and the voice it is spoken in",
            Self::Produce => "Write the upload text, draw the thumbnail and render the video",
        }
    }

    /// Where a run starts, and where a page whose prerequisites vanished goes (§1).
    pub const START: Page = Page::Prepare;
}

pub const WINDOW_TITLE: &str = "Naivepost";

/// §1's window minimum: it opens at that size and cannot be made smaller.
pub const WINDOW_MIN_W: i32 = 1240;

pub const WINDOW_MIN_H: i32 = 900;

pub const PAGE_BAND_PX: i32 = 560;

pub const CUT_LOCK: &str =
    "Add footage on the Prepare step first \u{2014} the cut is laid out from the recordings";

pub const NOTHING_TO_CUT: &str = "nothing to cut \u{2014} no source on Inputs is marked as footage";

/// Why a page cannot be entered, `None` meaning it can (S2's question).
pub fn lock(page: Page, project: &Project) -> Option<&'static str> {
    match page {
        Page::Prepare => None,
        Page::Cut if project.sources.iter().any(|source| source.footage) => None,
        Page::Cut => Some(CUT_LOCK),
        Page::Narrate | Page::Produce => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Click,
    /// Prerequisites vanished while open: switch silently to Prepare (§1).
    Vanished,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Refresh {
    None,
    CutRebuild { stale: bool },
    NarrateRefit { moved: usize, orphan: usize },
    ProducePanels,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Bounced {
        reason: &'static str,
    },
    Shown {
        page: Page,
        flushed: bool,
        refresh: Refresh,
    },
}

pub const NARRATION_AUTOSAVE: Duration = Duration::from_millis(400);

/// A narration write typing owes; the caller owns the timer, this says when it may fire.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Pending {
    due: Option<Duration>,
}

impl Pending {
    /// Typing: one write follows a pause rather than one per letter.
    pub fn touched(&mut self, now: Duration) {
        self.due = Some(now + NARRATION_AUTOSAVE);
    }

    pub fn due_at(&self) -> Option<Duration> {
        self.due
    }

    pub fn writable(&self, now: Duration) -> bool {
        self.due.is_some_and(|due| now >= due)
    }

    /// S3 asks this, not whether the beat elapsed: leaving the tab writes what is half-typed.
    pub fn owe(&self) -> bool {
        self.due.is_some()
    }

    pub fn flush(&mut self) -> bool {
        let owed = self.owe();
        self.due = None;
        owed
    }
}

pub type PrepareFile = (String, u64);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrepareStamp {
    pub sources: Vec<PrepareFile>,
}

/// Sorted by name so an unchanged project gives the same stamp and a save stays byte-stable (§2).
pub fn prepare_stamp(tree: &Tree, project: &Project) -> PrepareStamp {
    let mut sources = Vec::new();
    for source in project.sources.iter().filter(|source| source.footage) {
        for file in [
            tree.transcript_txt(&source.path),
            tree.words_json(&source.path),
            tree.frames_marker(&source.path),
        ] {
            let name = file
                .strip_prefix(tree.dir())
                .unwrap_or(&file)
                .to_string_lossy()
                .replace('\\', "/");
            sources.push((name, stamp_of(&file)));
        }
    }
    sources.sort();
    PrepareStamp { sources }
}

/// Size and mtime in one number; a missing file is zero, unlike an empty one.
fn stamp_of(path: &Path) -> u64 {
    let Ok(meta) = fs::metadata(path) else {
        return 0;
    };
    let seconds = meta
        .modified()
        .ok()
        .and_then(|when| when.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |span| span.as_secs());
    (meta.len() << 32) ^ seconds
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CutBuild {
    pub stamp: Option<PrepareStamp>,
}

impl CutBuild {
    pub fn needs_rebuild(&self, now: &PrepareStamp) -> bool {
        self.stamp.as_ref() != Some(now)
    }

    pub fn record(&mut self, now: PrepareStamp) {
        self.stamp = Some(now);
    }
}

/// The publish panel on arrival: the file's existence is what "the text is written" means (08-produce §5).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PublishPanel {
    pub text_written: bool,
    pub base: Option<String>,
    pub references: usize,
}

impl PublishPanel {
    /// S5's refresh; a file that does not parse says so rather than keeping what was on screen.
    pub fn refresh(tree: &Tree) -> Result<Self, String> {
        if !publish::is_written(tree) {
            return Ok(Self::default());
        }
        let record = publish::load(tree)?;
        Ok(Self {
            text_written: true,
            base: publish::base(&record).map(str::to_string),
            references: publish::references(&record).len(),
        })
    }
}

/// S4 + S5's window state; `status` is the status line, which the UI never composes itself.
#[derive(Debug, Clone)]
pub struct Shell {
    pub page: Page,
    pub status: String,
    /// Kept apart from `page` only because a bounce must not move it either (S4).
    pub help_page: Page,
    pub narration_pending: Pending,
    pub cut_build: CutBuild,
}

impl Default for Shell {
    fn default() -> Self {
        Self {
            page: Page::START,
            status: String::new(),
            help_page: Page::START,
            narration_pending: Pending::default(),
            cut_build: CutBuild::default(),
        }
    }
}

impl Shell {
    pub fn switch(
        &mut self,
        to: Page,
        why: Move,
        project: &Project,
        tree: Option<&Tree>,
        segs: &[Seg],
        entries: &mut [Entry],
    ) -> Outcome {
        // S2: only a click bounces (§1); a run or a vanished prerequisite moves silently.
        let reason = lock(to, project);
        if why == Move::Click {
            if let Some(reason) = reason {
                self.status = reason.to_string();
                return Outcome::Bounced { reason };
            }
        }
        let to = match why {
            Move::Vanished if reason.is_some() => Page::START,
            _ => to,
        };
        let silently = why == Move::Vanished && reason.is_some();

        let flushed = self.narration_pending.flush();
        if silently {
            self.status = String::new();
        }

        self.page = to;
        self.help_page = to;

        let refresh = self.refresh(to, project, tree, segs, entries);
        Outcome::Shown {
            page: to,
            flushed,
            refresh,
        }
    }

    fn refresh(
        &mut self,
        to: Page,
        project: &Project,
        tree: Option<&Tree>,
        segs: &[Seg],
        entries: &mut [Entry],
    ) -> Refresh {
        match to {
            Page::Prepare => Refresh::None,
            Page::Cut => {
                let Some(tree) = tree else {
                    return Refresh::CutRebuild { stale: false };
                };
                let now = prepare_stamp(tree, project);
                let stale = self.cut_build.needs_rebuild(&now);
                if stale {
                    self.cut_build.record(now);
                }
                Refresh::CutRebuild { stale }
            }
            Page::Narrate => {
                let (moved, orphan) = refit(segs, entries);
                if moved > 0 || orphan > 0 {
                    self.status = refit_sentence(moved, orphan);
                }
                Refresh::NarrateRefit { moved, orphan }
            }
            Page::Produce => {
                // A broken publish.json is worth a status line, but must not stop the page opening.
                if let Some(tree) = tree {
                    if let Err(reason) = PublishPanel::refresh(tree) {
                        self.status = reason;
                    }
                }
                Refresh::ProducePanels
            }
        }
    }
}

impl Shell {
    pub fn inputs(
        &self,
        tree: Option<&Tree>,
        project: &Project,
        cut: &cut::Cut,
        narration: &narration::Narration,
    ) -> String {
        match self.page {
            Page::Prepare => match tree {
                Some(tree) => prepare::inputs_readout(&prepare::count(tree, project)),
                None => prepare::NO_INPUTS.to_string(),
            },
            // No footage: say so, since "0 clip(s)" would read as a cut trimmed to nothing.
            Page::Cut if project.sources.iter().any(|source| source.footage) => {
                format!("{} clip(s)", cut.segs.len())
            }
            Page::Cut => NOTHING_TO_CUT.to_string(),
            Page::Narrate => {
                let tally = crate::ui::narrate_inputs_tally::from_session(
                    tree,
                    &cut.segs,
                    &narration.entries,
                );
                crate::narrate_screen::inputs_readout(
                    cut.segs.len(),
                    crate::cut_screen::cut_seconds(cut),
                    tally.unwritten,
                    tally.off_cut,
                    tally.has_timeline,
                    tally.has_cut,
                )
            }
            // 08-produce §1's row, counted by the page's own function so the bar and the page agree.
            Page::Produce => {
                let counts = match tree {
                    Some(tree) => crate::ui::produce_page::session_counts(tree),
                    None => crate::ui::produce_page::SessionCounts {
                        owed: 0,
                        narrated: false,
                        publish_written: project.publish.is_some(),
                    },
                };
                crate::produce_screen::inputs_line(
                    cut.segs.len(),
                    crate::cut_screen::cut_seconds(cut),
                    !counts.narrated,
                    counts.owed,
                    counts.publish_written,
                )
            }
        }
    }

    pub fn inputs_tip(&self, tree: Option<&Tree>, project: &Project) -> Option<String> {
        match self.page {
            Page::Prepare => Some(match tree {
                Some(tree) => prepare::inputs_tip(tree, project),
                None => prepare::NO_INPUTS_TIP.to_string(),
            }),
            Page::Narrate => {
                let state = crate::ui::narrate_page::read_state();
                let tip = crate::ui::narrate_inputs::tooltip(tree, &state);
                (!tip.is_empty()).then_some(tip)
            }
            Page::Produce => {
                let state = crate::ui::produce_page::read_state();
                let written = tree.map_or(state.publish_written, crate::publish::is_written);
                Some(crate::produce_screen::inputs_tooltip(
                    &state.cut_line,
                    (!state.first_spoken.is_empty()).then_some(state.first_spoken.as_str()),
                    &state.mixed_recordings,
                    (!state.voice.is_empty()).then_some(state.voice.as_str()),
                    written,
                ))
            }
            _ => None,
        }
    }

    pub fn output_dir(&self, tree: &Tree) -> std::path::PathBuf {
        match self.page {
            Page::Prepare => tree.dir().join("prepare"),
            Page::Cut => tree.dir().join("cut"),
            Page::Narrate => tree.dir().join("narrate"),
            Page::Produce => tree.dir().join("produce"),
        }
    }

    pub fn outputs(&self, tree: Option<&Tree>) -> String {
        let Some(tree) = tree else {
            return String::new();
        };
        // Prepare's one row is §1's label then §6's "N files, size", with the age on hover.
        if self.page == Page::Prepare {
            let (text, _) = self.prepare_readout(tree);
            // Zero keeps §1's bare "nothing yet": "Prepare: nothing yet" would read as nothing made on purpose (§6).
            return if text == prepare::NO_OUTPUTS {
                text
            } else {
                format!("{} {}", prepare::OUTPUTS_LABEL, text)
            };
        }
        if self.page == Page::Narrate {
            return crate::narrate_screen::outputs_readout().to_string();
        }
        if self.page == Page::Produce {
            let (files, bytes) = files_and_bytes(&self.output_dir(tree));
            return crate::produce_screen::outputs_summary(files, bytes);
        }
        format!("{} file(s)", count_files(&self.output_dir(tree)))
    }

    fn prepare_readout(&self, tree: &Tree) -> (String, String) {
        let (bytes, newest) = prepare::outputs_size(tree);
        prepare::outputs_readout(prepare::outputs_count(tree), bytes, newest)
    }

    pub fn outputs_tip(&self, tree: Option<&Tree>) -> Option<String> {
        if self.page != Page::Prepare {
            return None;
        }
        let tree = tree?;
        let (_, tip) = self.prepare_readout(tree);
        (!tip.is_empty()).then_some(tip)
    }

    pub fn info_tip(&self) -> String {
        info_tip(self.help_page)
    }
}

pub fn info_tip(page: Page) -> String {
    format!("{} — {}", page.label(), page.tip())
}

fn files_and_bytes(dir: &Path) -> (usize, u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 0);
    };
    entries.flatten().fold((0, 0), |(files, bytes), entry| {
        let path = entry.path();
        if path.is_dir() {
            let (more, size) = files_and_bytes(&path);
            (files + more, bytes + size)
        } else {
            (files + 1, bytes + entry.metadata().map_or(0, |m| m.len()))
        }
    })
}

fn count_files(dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries.flatten().fold(0, |count, entry| {
        let path = entry.path();
        if path.is_dir() {
            count + count_files(&path)
        } else {
            count + 1
        }
    })
}

/// S5's refit: the lines follow the cut as it is now, without asking the model. Returns `(moved, orphan)`.
pub fn refit(segs: &[Seg], entries: &mut [Entry]) -> (usize, usize) {
    let (mut moved, mut orphan) = (0, 0);
    for entry in entries {
        let Some(index) = clip_for(segs, entry) else {
            orphan += 1;
            continue;
        };
        let seg = &segs[index];
        // Close enough is the same clip: a re-save at the frame interval moves bounds by hundredths.
        if (seg.s - entry.s).abs() <= CLIP_TOLERANCE && (seg.e - entry.e).abs() <= CLIP_TOLERANCE {
            continue;
        }
        let at = entry.s + entry.at - seg.s;
        entry.s = seg.s;
        entry.e = seg.e;
        // Within the clip: a line past its end would be scheduled where nothing plays.
        entry.at = at.clamp(0.0, (entry.e - entry.s - 1.0).max(0.0));
        moved += 1;
    }
    (moved, orphan)
}

const CLIP_TOLERANCE: f64 = 0.05;

fn clip_for(segs: &[Seg], entry: &Entry) -> Option<usize> {
    if entry.e <= entry.s {
        return segs
            .iter()
            .position(|seg| seg.e <= seg.s && (seg.s - entry.s).abs() <= CLIP_TOLERANCE);
    }
    let spoken = entry.s + entry.at;
    if let Some(index) = segs
        .iter()
        .position(|seg| seg.e > seg.s && seg.s <= spoken && spoken < seg.e)
    {
        return Some(index);
    }
    let mut best: Option<(usize, f64)> = None;
    for (index, seg) in segs.iter().enumerate() {
        let overlap = entry.e.min(seg.e) - entry.s.max(seg.s);
        if overlap > best.map_or(0.0, |(_, most)| most) {
            best = Some((index, overlap));
        }
    }
    best.map(|(index, _)| index)
}

pub fn refit_sentence(moved: usize, orphan: usize) -> String {
    if orphan > 0 {
        return format!(
            "the cut moved \u{2014} {moved} line(s) followed their clips, {orphan} sit on video the cut no longer has"
        );
    }
    format!("the cut moved \u{2014} {moved} line(s) followed their clips")
}
