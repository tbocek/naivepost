//! F6.3 — `spec/09-llm-and-tools.md` §4, liveness and the gate.

use std::collections::{HashMap, HashSet};

pub const STALL_MINUTES: u64 = 5;

pub const WHOLE_MINUTES: u64 = 10;

pub const HEARTBEAT_SECONDS: u64 = 60;

pub const TAIL_BYTES: usize = 90;

pub const TAIL_KEPT_BYTES: usize = 360;

pub fn stall_seconds() -> u64 {
    static BOUND: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *BOUND.get_or_init(|| configured("NAIVEPOST_LLM_STALL_SECONDS").unwrap_or(STALL_MINUTES * 60))
}

/// The heartbeat's period the LIVE watch is measured against, in seconds.
pub fn heartbeat_seconds() -> u64 {
    static MINUTE: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MINUTE
        .get_or_init(|| configured("NAIVEPOST_LLM_HEARTBEAT_SECONDS").unwrap_or(HEARTBEAT_SECONDS))
}

/// Set and parseable wins; anything else means "not configured".
fn configured(key: &str) -> Option<u64> {
    std::env::var(key).ok()?.trim().parse().ok()
}

/// §5's spin button range.
pub const SLOTS_MIN: u32 = 1;

pub const SLOTS_MAX: u32 = 16;

pub fn clamped_slots(slots: u32) -> u32 {
    slots.clamp(SLOTS_MIN, SLOTS_MAX)
}

pub fn duration_spelling(seconds: u64) -> String {
    if seconds < 60 {
        return format!("{seconds}s");
    }
    let (minutes, rest) = (seconds / 60, seconds % 60);
    if rest == 0 {
        return format!("{minutes}m0s");
    }
    format!("{minutes}m{rest}s")
}

pub fn size_spelling(bytes: usize) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let tenths = bytes as u64 * 10 / 1024;
    format!("{}.{:01} kB", tenths / 10, tenths % 10)
}

pub fn go_quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for char in text.chars() {
        match char {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            // The rest, control characters included, passes as is: this quotes for a human reading a log (§4).
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// The heartbeat's tail: whitespace collapsed, then the last [`TAIL_BYTES`] bytes, then `…`.
pub fn tail_of(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<&str>>().join(" ");
    if collapsed.is_empty() {
        return String::new();
    }
    if text.len() <= TAIL_BYTES {
        return collapsed;
    }
    // Forward to a char boundary: slicing at the raw number would panic mid-character.
    let mut start = collapsed.len() - TAIL_BYTES;
    while start < collapsed.len() && !collapsed.is_char_boundary(start) {
        start += 1;
    }
    while start < collapsed.len() && !collapsed.is_char_boundary(start) {
        start += 1;
    }
    format!("\u{2026}{}", &collapsed[start..])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Poll {
    /// Under the heartbeat's minute, or nothing new and nothing wrong.
    Idle,
    Heartbeat(String),
    /// The call is over: the log line, and the reason the caller reports.
    GaveUp {
        log: String,
        blame: String,
    },
}

#[derive(Debug, Clone)]
pub struct Watch {
    pub step: String,
    /// The moment the request went on the wire — *after* the gate gave its slot, never the moment the step asked.
    pub started: u64,
    pub last_byte: Option<u64>,
    /// When a heartbeat was last said, so the first comes a minute in.
    pub last_said: u64,
    pub streamed: bool,
    pub stall_seconds: u64,
    pub thinking_bytes: usize,
    pub reply_bytes: usize,
    /// Kept for the tail only, at most [`TAIL_KEPT_BYTES`]. Reasoning is counted and shown, never returned.
    thinking: String,
    reply: String,
}

impl Watch {
    pub fn streamed(step: &str, now: u64) -> Self {
        Self::new(step, now, true)
    }

    pub fn unstreamed(step: &str, now: u64) -> Self {
        Self::new(step, now, false)
    }

    pub fn with_stall_seconds(mut self, seconds: u64) -> Self {
        self.stall_seconds = seconds;
        self
    }

    fn new(step: &str, now: u64, streamed: bool) -> Self {
        Self {
            step: step.to_string(),
            started: now,
            last_byte: None,
            last_said: now,
            streamed,
            stall_seconds: STALL_MINUTES * 60,
            thinking_bytes: 0,
            reply_bytes: 0,
            thinking: String::new(),
            reply: String::new(),
        }
    }

    pub fn byte_arrived(&mut self, now: u64) {
        // Not `last_said`: steady tokens would otherwise push the minute's line away forever.
        self.last_byte = Some(now);
    }

    pub fn wrote(&mut self, text: &str, is_reasoning: bool) {
        let (counted, kept) = if is_reasoning {
            (&mut self.thinking_bytes, &mut self.thinking)
        } else {
            (&mut self.reply_bytes, &mut self.reply)
        };
        *counted += text.len();
        kept.push_str(text);
        if kept.len() > TAIL_KEPT_BYTES {
            let mut start = kept.len() - TAIL_KEPT_BYTES;
            while start < kept.len() && !kept.is_char_boundary(start) {
                start += 1;
            }
            *kept = kept[start..].to_string();
        }
    }

    pub fn quiet(&self, now: u64) -> u64 {
        now.saturating_sub(self.last_byte.unwrap_or(self.started))
    }

    pub fn ever_arrived(&self) -> bool {
        self.last_byte.is_some()
    }

    /// The guard's look: four times a heartbeat, and it says at most one line a minute.
    pub fn poll(&mut self, now: u64) -> Poll {
        let quiet = self.quiet(now);
        if self.streamed && quiet >= self.stall_seconds {
            return Poll::GaveUp {
                log: format!(
                    ">>> {}: nothing for {} \u{2014} giving up",
                    self.step,
                    duration_spelling(quiet)
                ),
                blame: self.blame(now),
            };
        }
        if !self.streamed && now.saturating_sub(self.started) >= WHOLE_MINUTES * 60 {
            let over = now.saturating_sub(self.started);
            return Poll::GaveUp {
                log: format!(
                    ">>> {}: nothing for {} \u{2014} giving up",
                    self.step,
                    duration_spelling(over)
                ),
                blame: format!("no answer in {}", duration_spelling(over)),
            };
        }
        // Ticks from the last line said, not the last byte, so a slow stream still gets its minute's line (§4).
        if now.saturating_sub(self.last_said) < heartbeat_seconds() {
            return Poll::Idle;
        }
        self.last_said = now;
        Poll::Heartbeat(self.heartbeat(now))
    }

    /// The minute's line, in one of §4's three shapes.
    fn heartbeat(&self, now: u64) -> String {
        let since = duration_spelling(now.saturating_sub(self.started));
        // Nothing yet: an unstreamed call keeps this shape its whole life (§4).
        if self.reply_bytes == 0 && self.thinking_bytes == 0 {
            return format!(">>> {}: nothing yet, {since} in", self.step);
        }
        let head = format!(
            ">>> {}: {} thinking, {} reply, {since} in",
            self.step,
            size_spelling(self.thinking_bytes),
            size_spelling(self.reply_bytes)
        );
        // The answer is quoted once there is one; until then the reasoning is the only thing worth knowing.
        let tail = match tail_of(&self.reply) {
            tail if !tail.is_empty() => tail,
            _ => tail_of(&self.thinking),
        };
        if tail.is_empty() {
            return head;
        }
        format!("{head} \u{2014} {}", go_quote(&tail))
    }

    pub fn blame(&self, now: u64) -> String {
        blame_at(
            now.saturating_sub(self.started),
            self.quiet(now),
            self.ever_arrived(),
            self.stall_seconds,
        )
    }
}

pub fn blame_at(ran_for: u64, quiet: u64, ever_arrived: bool, bound_seconds: u64) -> String {
    let stall = duration_spelling(bound_seconds);
    if !ever_arrived {
        return format!("nothing arrived in {stall}");
    }
    format!(
        "stopped answering after {} -- nothing more for {}",
        duration_spelling(ran_for),
        duration_spelling(quiet)
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Acquisition {
    /// The slot is ours: put the request on the wire and start the [`Watch`] from this moment.
    Taken,
    Waiting {
        log: String,
    },
}

/// One model's slots and who holds them — first come first served.
#[derive(Debug, Clone)]
pub struct Gate {
    model: String,
    slots: u32,
    held: Vec<String>,
    queue: Vec<String>,
    /// Steps already told they are waiting, so the line is said once per queueing spell.
    spoke: HashSet<String>,
    held_count: HashMap<String, usize>,
    admitted: HashSet<String>,
}

impl Gate {
    pub fn new(model: &str, slots: u32) -> Self {
        Self {
            model: model.to_string(),
            slots: clamped_slots(slots),
            held: Vec::new(),
            queue: Vec::new(),
            spoke: HashSet::new(),
            held_count: HashMap::new(),
            admitted: HashSet::new(),
        }
    }

    /// Applies from now on; whoever is on the wire stays there.
    pub fn set_slots(&mut self, slots: u32) {
        self.slots = clamped_slots(slots);
    }

    pub fn acquire(&mut self, step: &str) -> Acquisition {
        // A slot handed over by a release is collected here: the asker already sits in `held`, so the path below
        // would read it as waiting for itself, forever.
        if self.admitted.remove(step) {
            return Acquisition::Taken;
        }
        // A free slot goes only when nobody is ahead: an earlier step keeps its place against later askers.
        if self.queue.is_empty() && self.held.len() < self.slots as usize {
            self.held.push(step.to_string());
            *self.held_count.entry(step.to_string()).or_insert(0) += 1;
            return Acquisition::Taken;
        }
        if !self.queue.iter().any(|waiting| waiting == step) {
            self.queue.push(step.to_string());
        }
        Acquisition::Waiting {
            log: self.waiting_log(step),
        }
    }

    pub fn holders(&self) -> Vec<String> {
        self.held.clone()
    }

    pub fn release(&mut self, step: &str) {
        let at = self.held.iter().position(|holder| holder == step);
        let freed = at.is_some();
        // Its uncollected hand-off is void, or its next ask could spend it as `Taken` once the gate is full again.
        self.admitted.remove(step);
        if let Some(at) = at {
            self.held.remove(at);
            // A step still holding another slot stays on the wire for the hand-off rule below.
            if let Some(n) = self.held_count.get_mut(step) {
                *n -= 1;
                if *n == 0 {
                    self.held_count.remove(step);
                }
            }
        }
        // Only for a holder: clearing a still-queued step's flag would print its waiting line again.
        if freed {
            self.spoke.remove(step);
            // The freed slot goes to whoever asked first, now, not to whoever happens to ask next.
            if !self.queue.is_empty() {
                let next = self.queue.remove(0);
                self.spoke.remove(&next);
                // A head that already holds a slot gets no second one; it learns its turn from `holders()`.
                let already_ours = self.held_count.contains_key(&next);
                if !already_ours && self.held.len() < self.slots as usize {
                    self.held.push(next.clone());
                    *self.held_count.entry(next.clone()).or_insert(0) += 1;
                    // Promised, not yet collected: the next ask from this step takes THAT slot.
                    self.admitted.insert(next);
                } else {
                    self.queue.insert(0, next);
                }
            }
        }
    }

    pub fn cancel_waiting(&mut self, step: &str) -> bool {
        let before = self.queue.len();
        self.queue.retain(|waiting| waiting != step);
        self.spoke.remove(step);
        self.queue.len() < before
    }

    fn waiting_log(&mut self, step: &str) -> String {
        if self.naming_itself(step) {
            return String::new();
        }
        if !self.spoke.insert(step.to_string()) {
            // Said once per queueing spell; every poll would bury the log.
            return String::new();
        }
        // Named without the `#N` that `slot_gate::hold` adds: the number is the queue's, not the person's.
        let named = |holder: &str| holder.split('#').next().unwrap_or(holder).to_string();
        let mut holders: Vec<String> = Vec::new();
        for holder in &self.held {
            let name = named(holder);
            if !holders.contains(&name) {
                holders.push(name);
            }
        }
        format!(
            ">>> {}: waiting for {} -- busy with {}",
            named(step),
            self.model,
            holders.join(", ")
        )
    }

    fn naming_itself(&self, step: &str) -> bool {
        // Compared without the `#N`: "Publish#4" behind "Publish#3" is the same step behind itself.
        let name = |holder: &str| holder.split('#').next().unwrap_or(holder).to_string();
        self.held.iter().any(|holder| name(holder) == name(step))
    }
}

/// How many of one step's requests may be on the wire at once.
pub fn in_flight(independent: bool, slots: u32) -> usize {
    if independent {
        clamped_slots(slots) as usize
    } else {
        1
    }
}

pub fn says_something(read: &[u8]) -> bool {
    let text = String::from_utf8_lossy(read);
    let mut events = 0;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let Some(json) = line.strip_prefix("data:") else {
            return true;
        };
        let Ok(event) = serde_json::from_str::<serde_json::Value>(json.trim()) else {
            return true;
        };
        let delta = &event["choices"][0]["delta"];
        let blank = |key: &str| {
            delta[key]
                .as_str()
                .is_none_or(|said| said.trim().is_empty())
        };
        if !delta.is_object()
            || !blank("content")
            || !blank("reasoning_content")
            || !delta["tool_calls"].is_null()
        {
            return true;
        }
        events += 1;
    }
    events == 0
}
