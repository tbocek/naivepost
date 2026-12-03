//! Describe — spec/02-services.md §3.2, one chunk of frames at a time.

use crate::describe::flatten_line as flatten;
use serde_json::json;

/// `describe_frames` and its arguments, as the model reads them (§3.2).
pub const DESCRIBE_FRAMES_SAYS: &str =
    "Write what happens at each frame, and the running state after them.";
pub const EVENTS_SAY: &str = "One entry for every frame, in the order the frames came.";
pub const FRAME_SAYS: &str = "The frame's number as printed: FRAME 1 of 4 is 1.";
pub const EVENT_TEXT_SAYS: &str =
    "What happens at that frame and how hectic or calm it is, or the one word \"same\".";
pub const STATE_SAYS: &str = "The running state after these frames, at most 50 words.";

pub const RECENT_EVENTS: usize = 3;

pub const CTX_SEGS: usize = 2;

/// …and how far back or forward each side looks for them. P.machine.describeCtxWindowSeconds
pub const CTX_WINDOW_SECONDS: f64 = 10.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Batch {
    /// Oldest first; the model numbers them 1..=n.
    frames: Vec<f64>,
    interval: f64,
    events: Vec<Event>,
    state: Option<String>,
    has_history: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// 1..=n as stamped: the number the model sent, not an index.
    pub frame: usize,
    pub text: String,
    pub calm: bool,
}

impl Batch {
    pub fn new(start: f64, interval: f64, count: usize) -> Batch {
        Batch {
            frames: (0..count).map(|i| start + i as f64 * interval).collect(),
            interval,
            events: Vec::new(),
            state: None,
            has_history: false,
        }
    }

    pub fn with_history(mut self) -> Self {
        self.has_history = true;
        self
    }

    pub fn record_event(&mut self, frame: usize, text: &str, calm: bool) -> String {
        // A frame named by its stamped second is that frame: out of 1..=n, it cannot be mistaken for one.
        let frame = if frame > self.frames.len() {
            self.frames
                .iter()
                .position(|at| at.round() as usize == frame)
                .map_or(frame, |index| index + 1)
        } else {
            frame
        };
        if frame == 0 || frame > self.frames.len() {
            return crate::tools::error(&format!(
                "frame {frame} is not in this batch -- it runs 1..={}",
                self.frames.len()
            ));
        }
        let at = self.frames[frame - 1];
        let replaced = self
            .events
            .iter()
            .position(|event| event.frame == frame)
            .inspect(|_| {
                // Replacing is documented, so say it: a plain ok gives no hint the first words were dropped.
            });
        let text = flatten(text);
        let event = Event {
            frame,
            text: text.clone(),
            calm,
        };
        match replaced {
            Some(at_index) => self.events[at_index] = event,
            None => self.events.push(event),
        }
        crate::tools::ok(&json!({
            "frame": frame,
            "at": at,
            "replaced": replaced.is_some(),
            "text": text,
            "calm": calm,
        }))
    }

    pub fn set_state(&mut self, text: &str) -> String {
        let text = flatten(text);
        if text.trim().is_empty() {
            self.state = None;
            return crate::tools::ok(&json!({"state": null, "cleared": true}));
        }
        self.state = Some(text.clone());
        crate::tools::ok(&json!({"state": text}))
    }

    pub fn state(&self) -> Option<&str> {
        self.state.as_deref()
    }

    pub fn events(&self) -> &[Event] {
        &self.events
    }

    pub fn events_sorted(&self) -> Vec<&Event> {
        let mut out: Vec<&Event> = self.events.iter().collect();
        out.sort_by_key(|event| event.frame);
        out
    }

    pub fn speech_around<'a>(
        &self,
        from: f64,
        to: f64,
        lines: impl IntoIterator<Item = &'a Spoken>,
    ) -> Vec<&'a Spoken> {
        let (from, to) = if from <= to { (from, to) } else { (to, from) };
        lines
            .into_iter()
            .filter(|line| line.start < to && line.end > from)
            .collect()
    }

    pub fn finish(&self) -> Vec<Missing> {
        let answered: Vec<usize> = self.events.iter().map(|event| event.frame).collect();
        let mut missing: Vec<Missing> = self
            .frames
            .iter()
            .enumerate()
            .filter(|(index, _)| !answered.contains(&(index + 1)))
            .map(|(index, at)| Missing {
                frame: index + 1,
                at: *at,
                reason: if index == 0 && !self.has_history {
                    MissingReason::FirstFrameWithNoHistory
                } else {
                    MissingReason::NoEvent
                },
            })
            .collect();
        // A first frame answered "same" with no history points at nothing either (§3.2).
        if let Some(first) = self.frames.first() {
            let said_same = self
                .events
                .iter()
                .any(|event| event.frame == 1 && is_same(&event.text));
            if said_same && !self.has_history {
                missing.push(Missing {
                    frame: 1,
                    at: *first,
                    reason: MissingReason::FirstFrameWithNoHistory,
                });
            }
        }
        missing.sort_by_key(|missing| missing.frame);
        missing.dedup_by_key(|missing| missing.frame);
        missing
    }

    pub const SAME_WITHOUT_HISTORY: &'static str = "Calm; same view.";
}

pub const SPEECH_HEADINGS: [&str; 3] = [
    "--- context before (do not describe) ---",
    "--- spoken during these frames ---",
    "--- context after (do not describe) ---",
];

pub const NO_SPEECH: &str = "(none)";

pub const NO_SPEECH_DURING: &str = "(no speech during these frames)";

pub fn speech_block(before: &[String], during: &[String], after: &[String]) -> String {
    let section = |heading: &str, lines: &[String], empty: &str| {
        let mut out = format!("{heading}\n");
        if lines.is_empty() {
            out.push_str(empty);
            out.push('\n');
        } else {
            for line in lines {
                out.push_str(line);
                out.push('\n');
            }
        }
        out
    };
    let mut out = section(SPEECH_HEADINGS[0], before, NO_SPEECH);
    out.push_str(&section(SPEECH_HEADINGS[1], during, NO_SPEECH_DURING));
    out.push_str(&section(SPEECH_HEADINGS[2], after, NO_SPEECH));
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spoken {
    pub source: String,
    pub start: f64,
    pub end: f64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Missing {
    pub frame: usize,
    pub at: f64,
    pub reason: MissingReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingReason {
    NoEvent,
    /// The batch's first frame, left "same" with no history to be the same as.
    FirstFrameWithNoHistory,
}

pub fn is_same(text: &str) -> bool {
    let t = text.trim().to_lowercase();
    let t = t.trim_matches(|c| c == '.' || c == '"' || c == '\'');
    t == "same" || t == "same view" || t.ends_with("; same") || t.ends_with("; same view")
}
