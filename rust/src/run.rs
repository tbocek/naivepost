//! What pressing ▶ means (spec/03-shell.md F0.2), decided here rather than in a click handler.

use crate::project::Project;
use crate::shell::Page;

/// S1: the stage in hand finishes first; stopping a subprocess mid-way leaves a half-written file.
pub const PAUSING: &str = "pausing after the current stage\u{2026}";
pub const RESUMED: &str = "resumed";

pub const PLAY_TOOLTIP: &str = "Run this step \u{2014} or resume what is paused";
pub const PAUSE_TOOLTIP: &str = "Pause";

/// A play with a cog: it runs the step and plays no video (the transport ▶ wears the plain one).
pub const PLAY_ICON: &str = crate::icons::RUN_ICON;
pub const PAUSE_ICON: &str = "media-playback-pause-symbolic";

pub const PLAYBACK_STOPPED: &str = "playback stopped";
/// F0.3 S3: the stop only lands between subprocesses (S4), so the run is still going while this shows.
pub const STOPPING: &str = "stopping\u{2026}";
/// F0.3 S3: what is running lets go at its next check, not at once.
pub const STOP_LOGGED: &str = ">>> stopping -- what is running now lets go at its next check";
pub const STOP_ICON: &str = "media-playback-stop-symbolic";
pub const STOP_TOOLTIP: &str =
    "Stop the run or the playback \u{2014} \u{23f8} is what parks one to carry on later";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Transport {
    pub playing: bool,
    pub started: bool,
}

impl Transport {
    pub fn cued(self) -> bool {
        self.started && !self.playing
    }
}

/// Prepare and Produce never have one, so they ignore a playing preview and run their step.
pub fn transport_for(page: Page, transport: Transport) -> Option<Transport> {
    match page {
        Page::Cut | Page::Narrate => Some(transport),
        Page::Prepare | Page::Produce => None,
    }
}

/// S4: Cut's step suggests a cut; adding a selection is ＋ Add.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Prepare,
    Suggest,
    Narrate,
    Produce,
}

impl Step {
    pub fn label(self) -> &'static str {
        match self {
            Self::Prepare => "Prepare",
            Self::Suggest => "Cut",
            Self::Narrate => "Narrate",
            Self::Produce => "Produce",
        }
    }
}

pub fn step(page: Page) -> Step {
    match page {
        Page::Prepare => Step::Prepare,
        Page::Cut => Step::Suggest,
        Page::Narrate => Step::Narrate,
        Page::Produce => Step::Produce,
    }
}

pub const NARRATOR_SLOTS: usize = 4;

pub fn is_slot(slot: u32) -> bool {
    (1..=NARRATOR_SLOTS as u32).contains(&slot)
}

/// `None` for a value that is not a slot, so no caller indexes `narrators` with a wild number.
pub fn slot_index(slot: u32) -> Option<usize> {
    if is_slot(slot) {
        Some(slot as usize - 1)
    } else {
        None
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub footage: Vec<String>,
    pub voice: Vec<String>,
    /// Slot 1..=[`NARRATOR_SLOTS`] as index 0..; `None` for a slot nobody holds.
    pub narrators: Vec<Option<String>>,
}

/// S3: from the project's source list, with the page's two questions: footage, and a narrator slot.
pub fn snapshot_sources(project: &Project) -> Snapshot {
    let mut snap = Snapshot {
        narrators: vec![None; NARRATOR_SLOTS],
        ..Default::default()
    };
    for source in &project.sources {
        if source.footage {
            snap.footage.push(source.path.clone());
        } else {
            snap.voice.push(source.path.clone());
        }
        let slot = source.narrator;
        // Voices are shared: the slot names the FIRST row in that voice, as §4 names voice 1's recording.
        if let Some(index) = slot_index(slot) {
            if snap.narrators[index].is_none() {
                snap.narrators[index] = Some(source.path.clone());
            }
        }
    }
    snap
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Subprocesses {
    pids: Vec<u32>,
}

impl Subprocesses {
    pub fn register(&mut self, pid: u32) {
        self.pids.push(pid);
    }

    pub fn kill_all(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.pids)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stopped {
    /// S1 with no run behind it: only the page's preview was going.
    TransportOnly,
    /// S2: neither a preview nor a run, so the press is ignored.
    NothingToDo,
    /// S3: the run was brought down, and these are the children handed off to be killed.
    RunStopped { killed: Vec<u32> },
}

impl Stopped {
    /// Empty means "say nothing": S2 must not blank a status line that already carries something.
    pub fn status(&self) -> &'static str {
        match self {
            Self::TransportOnly => PLAYBACK_STOPPED,
            Self::NothingToDo => "",
            Self::RunStopped { .. } => STOPPING,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub step: Step,
    pub paused: bool,
    /// F0.5 S1: a run that says nothing where you can see it did not run.
    pub log_expanded: bool,
    pub sources: Snapshot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pressed {
    /// S1: a run was under way, so ▶ was the pause button.
    ToggledPause { paused: bool },
    /// S2: the page's preview owns the button while it is going or started.
    ToggledTransport { resume: bool },
    /// S3 + S4: nothing was busy, so this page's step starts.
    Started { step: Step, sources: Snapshot },
}

#[derive(Debug, Default)]
pub struct RunBar {
    pub running: Option<Run>,
    pub status: String,
    /// F0.3 S3: read between subprocesses; the stopped flow clears it once unwound, so a later run cannot inherit it.
    pub stop_flag: bool,
    pub cancelled: bool,
    pub run_epoch: u64,
}

impl RunBar {
    pub fn press_stop(
        &mut self,
        page: Page,
        transport: Transport,
        procs: &mut Subprocesses,
    ) -> Stopped {
        let stopped_playback =
            transport_for(page, transport).is_some_and(|t| t.playing || t.cued());
        if stopped_playback {
            self.status = PLAYBACK_STOPPED.to_string();
        }

        let Some(run) = self.running.as_mut() else {
            return if stopped_playback {
                Stopped::TransportOnly
            } else {
                Stopped::NothingToDo
            };
        };

        run.paused = false;
        self.stop_flag = true;
        self.cancelled = true;
        // Legs in flight on other threads hear the same press through the shared switch (§S3, §02-services#1).
        crate::cancel_leg::cancel_now();
        let killed = procs.kill_all();
        self.status = STOPPING.to_string();

        Stopped::RunStopped { killed }
    }

    pub fn press(&mut self, page: Page, transport: Transport, project: &Project) -> Pressed {
        // S1: ▶ is the pause button; pausing is not a new run and takes no fresh snapshot.
        if let Some(run) = self.running.as_mut() {
            run.paused = !run.paused;
            self.status = if run.paused { PAUSING } else { RESUMED }.to_string();
            return Pressed::ToggledPause { paused: run.paused };
        }

        if let Some(t) = transport_for(page, transport) {
            if t.playing || t.cued() {
                return Pressed::ToggledTransport { resume: t.cued() };
            }
        }

        // S3 then S4: the status line goes quiet; the run is about to overwrite it with its progress (§2).
        let sources = snapshot_sources(project);
        let step = step(page);
        self.running = Some(Run {
            step,
            paused: false,
            log_expanded: true,
            sources: sources.clone(),
        });
        self.status = String::new();
        Pressed::Started { step, sources }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Controls {
    pub icon: &'static str,
    pub tooltip: &'static str,
    pub stop_sensitive: bool,
}

pub fn controls(running: &Option<Run>, transport: Option<Transport>) -> Controls {
    let busy = running.as_ref().is_some_and(|run| !run.paused)
        || transport.is_some_and(|transport| transport.playing);
    let stop_sensitive =
        running.is_some() || busy || transport.is_some_and(|transport| transport.cued());
    Controls {
        icon: if busy { PAUSE_ICON } else { PLAY_ICON },
        tooltip: if busy { PAUSE_TOOLTIP } else { PLAY_TOOLTIP },
        stop_sensitive,
    }
}
