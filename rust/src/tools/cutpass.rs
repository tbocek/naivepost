//! §3.6 the cut pass's own tools: they mirror `cut.json` but touch no file or server. A segment is addressed
//! by its session `start`, never a list position, which would change under the model's feet.

use serde_json::json;

/// P.policy.maxSpeedRate: eight is for a minute of loading screen, too fast for watchable cuts.
pub const MAX_RATE: f64 = 4.0;

/// P.eng.minClipSeconds: a rate landing a stretch under this on screen is lowered.
pub const MIN_CLIP_SECONDS: f64 = 0.5;

/// P.policy.minSceneSeconds: shorter is accepted and reported; `finish_cut` refuses it (§3.6).
pub const MIN_SCENE_SECONDS: f64 = 1.0;

pub const SNAP_TOLERANCE_SECONDS: f64 = 5.0;

/// P.policy.shortTargetSeconds: up to this a target is a format and the window narrows; above, a wish.
pub const SHORT_TARGET_SECONDS: f64 = 60.0;

/// `P.policy.targetLengthSeconds`'s default: zero is not a very short video.
pub const NO_TARGET: f64 = 0.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub start: f64,
    pub end: f64,
    pub speed: f64,
    pub why: String,
}

impl Segment {
    fn length(&self) -> f64 {
        self.end - self.start
    }

    fn on_screen(&self) -> f64 {
        self.length() / self.speed.max(f64::EPSILON)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub footage: f64,
    pub window: (f64, f64),
    pub segments: usize,
    pub min_segments: usize,
    pub max_segments: usize,
    pub marks_pending: f64,
    pub dead_air_pending: f64,
    pub short_scenes: Vec<(f64, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    footage_end: f64,
    target: f64,
    snap_tolerance: f64,
    segments: Vec<Segment>,
    gaps: Vec<(f64, f64)>,
    snap_points: Vec<f64>,
    marks: Vec<(f64, f64)>,
    silences: Vec<(f64, f64)>,
    context: String,
}

impl Plan {
    pub fn new(footage_end: f64, target: f64) -> Plan {
        Plan {
            footage_end,
            target,
            snap_tolerance: SNAP_TOLERANCE_SECONDS,
            segments: Vec::new(),
            gaps: Vec::new(),
            snap_points: Vec::new(),
            marks: Vec::new(),
            silences: Vec::new(),
            context: String::new(),
        }
    }

    pub fn add_segment(&mut self, start: f64, end: f64, why: &str) -> String {
        if end < start {
            return crate::tools::error(&format!(
                "your segment ends at {} and starts at {}, so it has no length",
                crate::tools::mm_ss(end),
                crate::tools::mm_ss(start)
            ));
        }
        if start < 0.0 || end > self.footage_end {
            // Quote the model's own number that is outside, not the other one, which was never wrong.
            let outside = if start < 0.0 { start } else { end };
            return crate::tools::error(&format!(
                "{} is past the end of the footage, which runs to {} -- keep your segment inside \
                 0 to {}",
                crate::tools::mm_ss(outside),
                crate::tools::mm_ss(self.footage_end),
                crate::tools::mm_ss(self.footage_end)
            ));
        }
        if let Some(gap) = self
            .gaps
            .iter()
            .find(|(from, to)| placed_in_gap(*from, *to, start, end))
        {
            return crate::tools::error(&format!(
                "{} to {} has no footage under it -- there is a gap from {} to {}",
                crate::tools::mm_ss(start),
                crate::tools::mm_ss(end),
                crate::tools::mm_ss(gap.0),
                crate::tools::mm_ss(gap.1)
            ));
        }
        let placed = self.snap((start, end));
        // After the snap, so a moved edge cannot smuggle an overlap; touching is not overlapping.
        if let Some(other) = self
            .segments
            .iter()
            .find(|other| crate::timeline::spans_overlap(placed, (other.start, other.end)))
        {
            return crate::tools::error(&format!(
                "{} to {} overlaps the segment already added at {} to {}",
                crate::tools::mm_ss(placed.0),
                crate::tools::mm_ss(placed.1),
                crate::tools::mm_ss(other.start),
                crate::tools::mm_ss(other.end)
            ));
        }
        let mark = self.mark_seconds(placed.0, placed.1);
        let survives = placed.1 - placed.0 >= MIN_SCENE_SECONDS;
        self.segments.push(Segment {
            start: placed.0,
            end: placed.1,
            speed: 1.0,
            why: why.to_string(),
        });
        self.segments.sort_by(|a, b| {
            a.start
                .partial_cmp(&b.start)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let status = self.status();
        crate::tools::ok(&json!({
            "span": [placed.0, placed.1],
            "moved": [placed.0 - start, placed.1 - end],
            "seconds": placed.1 - placed.0,
            "mark_seconds": mark,
            "survives_min_scene": survives,
            "footage": status.footage,
            "window": [status.window.0, status.window.1],
        }))
    }

    /// Named by where it starts, since a list position would move between calls.
    pub fn remove_segment(&mut self, start: f64) -> String {
        let Some(at) = self.segments.iter().position(|segment| {
            (segment.start - start).abs() <= self.snap_tolerance.max(f64::EPSILON)
        }) else {
            return crate::tools::error(&format!(
                "there is no segment starting at {} -- the cut holds {} segment(s), at {}",
                crate::tools::mm_ss(start),
                self.segments.len(),
                self.starts()
            ));
        };
        let gone = self.segments.remove(at);
        crate::tools::ok(&json!({
            "start": gone.start,
            "end": gone.end,
            "seconds": gone.length(),
            "segments_left": self.segments.len(),
        }))
    }

    pub fn set_speed(&mut self, start: f64, rate: f64) -> String {
        let Some(at) = self.segments.iter().position(|segment| {
            (segment.start - start).abs() <= self.snap_tolerance.max(f64::EPSILON)
        }) else {
            return crate::tools::error(&format!(
                "there is no segment starting at {} -- the cut holds {} segment(s), at {}",
                crate::tools::mm_ss(start),
                self.segments.len(),
                self.starts()
            ));
        };
        let seconds = self.segments[at].length();
        let applied = apply_rate(rate, seconds);
        self.segments[at].speed = applied;
        crate::tools::ok(&json!({
            "start": self.segments[at].start,
            "asked": rate,
            "applied": applied,
            "seconds": seconds,
            "on_screen": seconds / applied.max(f64::EPSILON),
            // §3: a change the model did not ask for MUST be said, never silently dropped.
            "reason": rate_reason(rate, applied, seconds),
        }))
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// What is still to come out is the walk-back's own arithmetic: marks first, then dead air in what is left.
    pub fn status(&self) -> Status {
        let spans: Vec<(f64, f64)> = self.segments.iter().map(|s| (s.start, s.end)).collect();
        let length = |spans: &[(f64, f64)]| spans.iter().map(|(from, to)| to - from).sum::<f64>();
        let (unmarked, _) = crate::suggest::remove_marks(&spans, &self.marks);
        let (_, dead_air_pending) = crate::suggest::remove_dead_air(
            &unmarked,
            &self.silences,
            crate::suggest::DEAD_AIR_MAX_SECONDS,
            crate::suggest::DEAD_AIR_KEEP_SECONDS,
        );
        Status {
            footage: self.footage(),
            window: footage_window(self.target),
            segments: self.segments.len(),
            min_segments: min_segments(self.target),
            max_segments: max_segments(self.target),
            marks_pending: length(&spans) - length(&unmarked),
            dead_air_pending,
            short_scenes: self
                .segments
                .iter()
                .filter(|segment| segment.on_screen() < MIN_SCENE_SECONDS)
                .map(|segment| (segment.start, segment.on_screen()))
                .collect(),
        }
    }

    pub fn status_json(&self) -> String {
        let status = self.status();
        crate::tools::ok(&json!({
            "footage": status.footage,
            "window": [status.window.0, status.window.1],
            "segments": status.segments,
            "min_segments": status.min_segments,
            "max_segments": status.max_segments,
            "marks_pending": status.marks_pending,
            "dead_air_pending": status.dead_air_pending,
        }))
    }

    pub fn finish_cut(&self) -> String {
        let status = self.status();
        let problems = cut_problems(&status);
        if !problems.is_empty() {
            return crate::tools::error(&problems.join(". "));
        }
        crate::tools::ok(&json!({
            "footage": status.footage,
            "window": [status.window.0, status.window.1],
            "segments": status.segments,
        }))
    }

    fn footage(&self) -> f64 {
        self.segments.iter().map(Segment::on_screen).sum()
    }

    fn starts(&self) -> String {
        if self.segments.is_empty() {
            return "nothing yet".to_string();
        }
        self.segments
            .iter()
            .map(|segment| crate::tools::mm_ss(segment.start))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn mark_seconds(&self, start: f64, end: f64) -> f64 {
        self.marks
            .iter()
            .map(|(from, to)| (*to).min(end) - (*from).max(start))
            .filter(|seconds| *seconds > 0.0)
            .sum()
    }

    fn snap(&self, placed: (f64, f64)) -> (f64, f64) {
        if self.snap_points.is_empty() {
            return placed;
        }
        let near = |edge: f64| -> f64 {
            *self
                .snap_points
                .iter()
                .filter(|point| (**point - edge).abs() <= self.snap_tolerance)
                .min_by(|a, b| {
                    (**a - edge)
                        .abs()
                        .partial_cmp(&(**b - edge).abs())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(&edge)
        };
        let start = near(placed.0);
        let end = near(placed.1);
        if end <= start {
            return placed;
        }
        (start, end)
    }

    pub fn footage_end(&self) -> f64 {
        self.footage_end
    }

    pub fn target(&self) -> f64 {
        self.target
    }

    pub fn with_context(mut self, context: &str) -> Self {
        self.context = context.to_string();
        self
    }

    pub fn context(&self) -> &str {
        &self.context
    }

    pub fn with_snap_points(mut self, points: Vec<f64>) -> Self {
        self.snap_points = points;
        self
    }

    pub fn filmed_pieces(&self, start: f64, end: f64) -> Vec<(f64, f64)> {
        let mut pieces = vec![(start, end)];
        for &(gap_start, gap_end) in &self.gaps {
            pieces = pieces
                .into_iter()
                .flat_map(|(s, e)| {
                    if gap_end <= s || gap_start >= e {
                        return vec![(s, e)];
                    }
                    [(s, gap_start.min(e)), (gap_end.max(s), e)]
                        .into_iter()
                        .filter(|(a, b)| b > a)
                        .collect()
                })
                .collect();
        }
        pieces
    }

    pub fn with_gaps(mut self, gaps: Vec<(f64, f64)>, marks: Vec<(f64, f64)>) -> Self {
        self.gaps = gaps;
        self.marks = marks;
        self
    }

    pub fn with_silences(mut self, silences: Vec<(f64, f64)>) -> Self {
        self.silences = silences;
        self
    }
}

fn placed_in_gap(from: f64, to: f64, start: f64, end: f64) -> bool {
    (start > from && start < to) || (end > from && end < to) || (start <= from && end >= to)
}

/// At most [`MAX_RATE`], lowered where the stretch would be under [`MIN_CLIP_SECONDS`] on screen.
pub fn apply_rate(rate: f64, seconds: f64) -> f64 {
    if rate <= 1.0 {
        return rate.max(0.0);
    }
    let clamped = rate.min(MAX_RATE);
    if seconds / clamped < MIN_CLIP_SECONDS {
        return (seconds / MIN_CLIP_SECONDS).max(1.0);
    }
    clamped
}

/// `None` when the rate can be sent as is; over the ceiling always earns a sentence (§3).
fn why_rate(rate: f64, seconds: f64) -> Option<String> {
    if rate > MAX_RATE {
        return Some(format!(
            "the fastest this cut plays footage is {MAX_RATE}, which leaves {:.2} s on screen",
            seconds / MAX_RATE
        ));
    }
    if rate > 1.0 && seconds / rate < MIN_CLIP_SECONDS {
        return Some(format!(
            "{rate} would leave {:.2} s on screen, under the shortest clip the render makes \
             ({MIN_CLIP_SECONDS} s)",
            seconds / rate
        ));
    }
    None
}

fn rate_reason(rate: f64, applied: f64, seconds: f64) -> Option<String> {
    if (applied - rate).abs() < 1e-9 {
        return None;
    }
    if rate > MAX_RATE && seconds / MAX_RATE < MIN_CLIP_SECONDS {
        return Some(format!(
            "{rate} is over the fastest this cut plays footage ({MAX_RATE}), and even that would leave \
             {:.2} s on screen under the shortest clip the render makes ({MIN_CLIP_SECONDS} s)",
            seconds / MAX_RATE
        ));
    }
    why_rate(rate, seconds)
}

/// P.machine.footageWindow: the floor is the video's own length, the ceiling what [`MAX_RATE`] could fit.
pub fn footage_window(target: f64) -> (f64, f64) {
    if target <= NO_TARGET {
        return (0.0, 0.0);
    }
    // A long target is a wish (half under allowed); under a minute it is a promise, a fifth over at most.
    let high = if target <= SHORT_TARGET_SECONDS {
        target * 1.2
    } else {
        target * 1.5
    };
    (target * 0.6, high * MAX_RATE)
}

/// P.machine.suggestMinSegments: about one per half minute, at least four.
pub fn min_segments(target: f64) -> usize {
    (1 + (target / 30.0) as usize).min(4)
}

/// P.machine.suggestMaxSegments: catches a runaway answer an order of magnitude off.
pub fn max_segments(target: f64) -> usize {
    ((target / 5.0) as usize).max(40)
}

/// Worst first: footage kept, segment count, short scenes; the length leads as it says what to add or drop.
pub fn cut_problems(status: &Status) -> Vec<String> {
    let mut problems = Vec::new();
    let (low, high) = status.window;
    if low > 0.0 && status.footage < low {
        problems.push(format!(
            "{} kept is under the {} this cut accepts -- add footage or speed it up",
            crate::tools::mm_ss(status.footage),
            crate::tools::mm_ss(low)
        ));
    } else if high > 0.0 && status.footage > high {
        problems.push(format!(
            "{} kept is over the {} this cut accepts -- drop some footage",
            crate::tools::mm_ss(status.footage),
            crate::tools::mm_ss(high)
        ));
    }
    if status.segments < status.min_segments {
        problems.push(format!(
            "{} segments is under the {} this cut needs -- add more",
            status.segments, status.min_segments
        ));
    }
    if status.segments > status.max_segments {
        problems.push(format!(
            "{} segments is over the {} this cut allows -- merge or drop some",
            status.segments, status.max_segments
        ));
    }
    if let Some(short) = status.short_scenes.first() {
        problems.push(format!(
            "the segment at {} runs {:.1} s on screen, under the shortest stretch this cut keeps \
             ({MIN_SCENE_SECONDS} s)",
            crate::tools::mm_ss(short.0),
            short.1
        ));
    }
    problems
}
