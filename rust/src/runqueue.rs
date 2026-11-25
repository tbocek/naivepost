//! F0.5: a run's bookkeeping (spec/03-shell.md F0.5). The bar shows the sum of each track's absolute contribution,
//! never the queue's length; the words are two or three per job, the counting goes in the tooltip.

use std::time::Duration;

use crate::exchanges::RunLog;
use crate::run::{Run, RunBar, Snapshot, Step};
use crate::services::Kind;

/// S3: how often a paused run re-asks whether it may go on; §10 gives it no `P.` id.
pub const CHECKPOINT_POLL: Duration = Duration::from_millis(200);

/// The idle pulse while a model thinks, until something countable arrives (§10 "progress pulse 150 ms").
pub const PROGRESS_PULSE: Duration = Duration::from_millis(150);

/// Each track owns half and reports its absolute contribution; a raw fraction would make the bar bounce.
pub const TRACK_STT: usize = 0;
pub const TRACK_FRAMES: usize = 1;
pub const TRACK_DESCRIBE: usize = TRACK_STT;
pub const TRACK_FIX: usize = TRACK_FRAMES;

pub const TRACK_JOIN: &str = "  \u{00B7}  ";
pub const STANDING_TIP: &str =
    "The run: the job, which of the run's jobs it is, and the task it is on";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Track {
    pub job: String,
    pub phase: usize,
    pub of: usize,
    pub queued: usize,
    pub taken: usize,
    pub what: String,
    pub kind: String,
    pub done_job: bool,
    pub ever_filled: bool,
}

impl Track {
    /// `describe 1/2 · chunk 4/12`; a piece with nothing to say is dropped, so one bare task is `thumbnail: drawing`.
    pub fn line(&self) -> String {
        if self.done_job {
            return if self.job.is_empty() {
                String::new()
            } else {
                format!("{} done", self.job)
            };
        }
        let mut head = self.job.clone();
        if self.of > 1 {
            head.push_str(&format!(" {}/{}", self.phase, self.of));
        }
        let mut what = if self.what.is_empty() {
            self.kind.clone()
        } else {
            self.what.clone()
        };
        if self.ever_filled && self.taken > 0 && what.is_empty() {
            what = format!("{}/{}", self.taken, self.taken.max(self.queued));
        }
        compact(&match (head.is_empty(), what.is_empty()) {
            (true, _) => what,
            (_, true) => head,
            _ => format!("{head}{PART_JOIN}{what}"),
        })
    }

    pub fn tip(&self) -> String {
        if self.job.is_empty() || !self.ever_filled {
            return String::new();
        }
        let total = self.queued.max(self.taken);
        let left = total.saturating_sub(self.taken);
        if self.done_job {
            format!("{}: {} task(s), all done", self.job, self.taken)
        } else if left == 0 {
            format!("{}: task {} of {total}, none waiting", self.job, self.taken)
        } else {
            format!(
                "{}: task {} of {}, {} waiting",
                self.job, self.taken, self.queued, left
            )
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Queue {
    tracks: [Track; 2],
    parts: [f64; 2],
    base: f64,
    share: f64,
}

impl Queue {
    pub fn new() -> Self {
        Self::default()
    }

    /// S1 (`qReset`): the tracks are summed, so leftovers would add to the next run.
    pub fn reset(&mut self) {
        self.tracks = Default::default();
        self.parts = [0.0; 2];
        self.base = 0.0;
        self.share = 0.0;
    }

    pub fn phase(&mut self, base: f64, share: f64) {
        self.base = base;
        self.share = share;
        self.tracks = Default::default();
        self.parts = [base / 2.0; 2];
    }

    fn scaled(&self, fraction: f64) -> f64 {
        if self.share == 0.0 {
            fraction
        } else {
            self.base / 2.0 + fraction * self.share
        }
    }

    /// S2 (`qJob`): "describe 1/2"; `of = 0` for one job or concurrent named jobs.
    pub fn job(&mut self, track: usize, name: &str, phase: usize, of: usize) {
        self.tracks[track] = Track {
            job: name.to_string(),
            phase,
            of,
            ..Default::default()
        };
    }

    /// S2 (`qPush`): called again as work is found; `n <= 0` is a no-op.
    pub fn push(&mut self, track: usize, n: usize, kind: &str) {
        if n == 0 {
            return;
        }
        let t = &mut self.tracks[track];
        t.queued += n;
        t.ever_filled = true;
        if !kind.is_empty() {
            t.kind = kind.to_string();
        }
    }

    /// S2 (`qTake`): once per task whatever becomes of it; resumed work already on disk is a task too.
    pub fn take(&mut self, track: usize) {
        let t = &mut self.tracks[track];
        t.taken += 1;
        t.what = String::new();
    }

    pub fn prog(&mut self, track: usize, fraction: f64, text: &str) {
        self.parts[track] = self.scaled(fraction);
        self.tracks[track].what = text.to_string();
    }

    /// S2 (`qDone`): the track keeps its share of the bar and says only its name.
    pub fn done(&mut self, track: usize, share: f64) {
        self.parts[track] = self.scaled(share);
        self.tracks[track].done_job = true;
    }

    pub fn fraction(&self) -> f64 {
        (self.parts[0] + self.parts[1]).clamp(0.0, 1.0)
    }

    pub fn text_and_tip(&self) -> (String, String) {
        let mut lines: Vec<String> = Vec::new();
        let mut tips: Vec<String> = Vec::new();
        for track in &self.tracks {
            let line = track.line();
            if !line.is_empty() {
                lines.push(line);
            }
            let tip = track.tip();
            if !tip.is_empty() {
                tips.push(tip);
            }
        }
        (lines.join(TRACK_JOIN), tips.join("; "))
    }

    pub fn text(&self) -> String {
        self.text_and_tip().0
    }

    pub fn track(&self, track: usize) -> &Track {
        &self.tracks[track]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checkpoint {
    Ran,
    Waited,
    Stopped,
}

/// S3: stop wins over pause; pause polls so the GUI thread can see ⏹.
pub fn checkpoint(paused: bool, stop_flag: bool) -> Checkpoint {
    if stop_flag {
        Checkpoint::Stopped
    } else if paused {
        Checkpoint::Waited
    } else {
        Checkpoint::Ran
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Started {
    pub epoch: u64,
    pub closed_log_page: bool,
}

/// S1 (`startRun`): every ▶ and ↻ goes through here. Flags clear before the queue reset, else its repaint shows a
/// stopped run as paused; the cancel context is a generation, so an old `cancelled` cannot abort this run.
pub fn start_run(
    bar: &mut RunBar,
    queue: &mut Queue,
    log: &mut RunLog,
    step: Step,
    sources: Snapshot,
) -> Started {
    let epoch = bump_cancel_context(bar);
    bar.running = Some(Run {
        step,
        paused: false,
        log_expanded: true,
        sources,
    });
    queue.reset();
    // The one call every run makes at its start, so the next LLM call opens a new exchange page (§7).
    crate::exchange_leg::note_run_started();
    crate::request_run::note_run_begins();
    let closed_log_page = log.reset().is_some();
    Started {
        epoch,
        closed_log_page,
    }
}

pub fn bump_cancel_context(bar: &mut RunBar) -> u64 {
    bar.run_epoch += 1;
    bar.stop_flag = false;
    if let Some(run) = bar.running.as_mut() {
        run.paused = false;
    }
    bar.cancelled = false;
    // The same generation, so a leg that captured this epoch is cancellable by the next ⏹ only.
    crate::cancel_leg::reset_to(cancel_epoch(bar));
    bar.run_epoch
}

/// Handed to [`crate::cancel_leg::cancel_check`] at request start, so a stop cancels this run's legs only (F0.5 S1).
pub fn cancel_epoch(bar: &RunBar) -> u64 {
    bar.run_epoch
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndRun {
    pub audio_unload: Kind,
}

/// S4 (`endRun`): the audio unload is recorded, not performed here.
pub fn end_run(bar: &mut RunBar) -> EndRun {
    bar.running = None;
    bar.status.clear();
    // F0.3 S4: the stop is spent; clearing the switch keeps a stale ⏹ from cancelling the next run.
    crate::cancel_leg::clear();
    crate::exchange_leg::note_run_ended();
    EndRun {
        audio_unload: Kind::UnloadAll,
    }
}

pub const PART_JOIN: &str = " \u{b7} ";

/// One spelling for every status: a count is "3/12", parts are joined by " · ".
pub fn compact(status: &str) -> String {
    let count = regex::Regex::new(r"(\d[\d:.]*) of (\d[\d:.]*)").expect("a fixed pattern");
    let counted = count.replace_all(status, "$1/$2");
    let after_count = regex::Regex::new(r"(\d/\d[\d:.]*), ").expect("a fixed pattern");
    after_count
        .replace_all(&counted, format!("$1{PART_JOIN}").as_str())
        .replace(" -- ", PART_JOIN)
        .replace(": ", PART_JOIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f0_5_s1_start_run_clears_flags_and_opens_the_log() {
        let mut bar = RunBar::default();
        let mut queue = Queue::new();
        let mut log = RunLog::new();
        queue.push(TRACK_STT, 3, "stale");
        let started = start_run(
            &mut bar,
            &mut queue,
            &mut log,
            Step::Prepare,
            Snapshot::default(),
        );
        assert_eq!(started.epoch, 1);
        assert!(bar.running.is_some(), "startRun flips running on");
        assert!(
            !bar.stop_flag && !bar.cancelled,
            "F0.5 S1 clears both stop and cancel"
        );
        assert!(
            bar.running.as_ref().unwrap().log_expanded,
            "startRun expands the log (F0.5 S1)"
        );
        assert_eq!(queue.fraction(), 0.0, "queue reset to zero");
    }

    #[test]
    fn f0_5_s2_track_line_formats() {
        let mut q = Queue::new();
        q.job(TRACK_STT, "describe", 1, 2);
        q.push(TRACK_STT, 12, "chunk");
        for _ in 0..4 {
            q.take(TRACK_STT);
        }
        q.prog(TRACK_STT, 4.0 / 12.0, "chunk 4/12");
        let (text, tip) = q.text_and_tip();
        // Spell out the position only when the head has no words of its own; `prog`'s text already counts.
        assert_eq!(text, "describe 1/2 \u{b7} chunk 4/12");
        assert_eq!(tip, "describe: task 4 of 12, 8 waiting");
        assert!((q.fraction() - 4.0 / 12.0).abs() < 1e-9);
    }

    #[test]
    fn f0_5_s3_checkpoint_stop_wins_over_pause() {
        assert_eq!(checkpoint(false, false), Checkpoint::Ran);
        assert_eq!(checkpoint(true, false), Checkpoint::Waited);
        assert_eq!(checkpoint(true, true), Checkpoint::Stopped);
    }

    #[test]
    fn f0_5_s4_end_run_unloads_audio_best_effort() {
        let mut bar = RunBar::default();
        let end = end_run(&mut bar);
        assert_eq!(end.audio_unload, Kind::UnloadAll);
        assert!(bar.running.is_none());
        assert_eq!(
            crate::services::timeout_for(Kind::UnloadAll),
            Some(std::time::Duration::from_secs(20))
        );
    }
}
