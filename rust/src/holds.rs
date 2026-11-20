//! 04 F1.6 S7: visible stutter. A recording stutters where its picture stands still for a moment while something
//! is moving and then jumps. A recorder that cannot keep up writes the picture it has again (the frames come on
//! time, some show nothing new); a camera or capture that delivers frames late leaves gaps in a variable frame
//! rate. Both are found from one ffmpeg pass over every frame, as the time between two frames that show
//! something new.
//!
//! The measure is the LARGEST change anywhere in the picture from one frame to the next, on the picture scaled to
//! [`SCAN_WIDTH`] and made 8-bit grey. The mean is not enough: on a screen recording with a webcam corner the
//! slide stands still and a moving face hardly moves the mean. An exact comparison is not enough either: a
//! repeated frame compressed again comes back changed by 1 or 2.

/// The width the scan looks at: enough to tell "nothing new" from "a little new", cheap to decode.
pub const SCAN_WIDTH: u32 = 480;
/// A frame whose largest change (of 255) is at most this shows nothing new. P.eng.freezeChange.
pub const SAME_PICTURE: f64 = 3.0;
/// The shortest freeze counted: two or three repeated frames are not seen. P.eng.freezeSeconds.
pub const FREEZE_MIN_SECONDS: f64 = 0.1;
/// The longest freeze counted: past it the picture is not stuttering, it is standing (a slide, a pause).
pub const FREEZE_MAX_SECONDS: f64 = 1.0;
/// How many new frames before a freeze say how much the picture was moving.
pub const JUMP_BEFORE_FRAMES: usize = 10;
/// A freeze is visible when the picture resumes with a change at least this many times its median before.
pub const JUMP_FACTOR: f64 = 2.0;
/// From this many visible freezes a minute a recording is said to stutter. P.eng.stutterPerMinute.
pub const STUTTER_PER_MINUTE: f64 = 3.0;
/// The longest freeze the frame-interpolation service is asked to fill. P.eng.smoothMaxSeconds.
pub const SMOOTH_MAX_SECONDS: f64 = 0.25;
/// The first line of `holds.tsv`: a file without it was made by the earlier measure and is made again.
pub const TSV_HEADER: &str = "# freezes 2";

/// One visible freeze: where it starts in the file, how long the picture stands, and whether frames repeat inside
/// it (`late` = none do: the next frame came late).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hold {
    pub at: f64,
    pub seconds: f64,
    pub late: bool,
}

/// ffmpeg's arguments for the scan: every frame, its time and its largest change against the frame before.
pub fn scan_plan() -> Vec<String> {
    vec![
        "-an".to_string(),
        "-vf".to_string(),
        format!(
            "scale={SCAN_WIDTH}:-2,format=gray,tblend=all_mode=difference,signalstats,metadata=print:key=lavfi.signalstats.YMAX:file=-"
        ),
        "-f".to_string(),
        "null".to_string(),
        "-".to_string(),
    ]
}

/// The scan's output as `(time, change)` per frame.
pub fn parse_scan(out: &str) -> Vec<(f64, f64)> {
    let mut frames = Vec::new();
    let mut at: Option<f64> = None;
    for line in out.lines() {
        if let Some(time) = line
            .split_whitespace()
            .find_map(|field| field.strip_prefix("pts_time:"))
            .and_then(|text| text.parse::<f64>().ok())
        {
            at = Some(time);
        } else if let Some(value) = line.trim().strip_prefix("lavfi.signalstats.YMAX=") {
            if let (Some(time), Ok(change)) = (at.take(), value.parse::<f64>()) {
                frames.push((time, change));
            }
        }
    }
    frames
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        values[mid]
    } else {
        (values[mid - 1] + values[mid]) / 2.0
    }
}

/// The visible freezes of a scan: from one frame that shows something new to the next, between
/// [`FREEZE_MIN_SECONDS`] and [`FREEZE_MAX_SECONDS`] apart, where the picture jumps as it resumes.
pub fn holds(frames: &[(f64, f64)]) -> Vec<Hold> {
    let new: Vec<(usize, f64, f64)> = frames
        .iter()
        .enumerate()
        .filter(|(_, (_, change))| *change > SAME_PICTURE)
        .map(|(index, (at, change))| (index, *at, *change))
        .collect();
    let mut out = Vec::new();
    for i in 1..new.len() {
        let (from_index, from, _) = new[i - 1];
        let (to_index, to, _) = new[i];
        let seconds = to - from;
        if !(FREEZE_MIN_SECONDS - 1e-9..=FREEZE_MAX_SECONDS).contains(&seconds) {
            continue;
        }
        let mut before: Vec<f64> = new[i.saturating_sub(JUMP_BEFORE_FRAMES)..i]
            .iter()
            .map(|n| n.2)
            .collect();
        // Too little before it to say how the picture was moving: the first frames of a file.
        if before.len() < 3 {
            continue;
        }
        let moving = median(&mut before);
        // The encoder spreads the first new frame, so the jump is the larger of the first two.
        let jump = new[i..(i + 2).min(new.len())]
            .iter()
            .map(|n| n.2)
            .fold(0.0, f64::max);
        if jump < JUMP_FACTOR * moving {
            continue;
        }
        out.push(Hold {
            at: from,
            seconds,
            late: to_index == from_index + 1,
        });
    }
    out
}

/// Visible freezes a minute over `length` seconds.
pub fn per_minute(holds: &[Hold], length: f64) -> f64 {
    if length <= 0.0 {
        return 0.0;
    }
    holds.len() as f64 * 60.0 / length
}

/// Does the recording stutter visibly (F1.6 S7)?
pub fn stutters(holds: &[Hold], length: f64) -> bool {
    per_minute(holds, length) >= STUTTER_PER_MINUTE
}

/// The freezes the frame-interpolation service can fill: frames repeat inside them, and they are short.
pub fn fillable(holds: &[Hold]) -> Vec<Hold> {
    holds
        .iter()
        .copied()
        .filter(|hold| !hold.late && hold.seconds <= SMOOTH_MAX_SECONDS + 1e-9)
        .collect()
}

/// Is the recording worth sending to the frame-interpolation service (F1.17 S2)?
pub fn worth_smoothing(holds: &[Hold], length: f64) -> bool {
    per_minute(&fillable(holds), length) >= STUTTER_PER_MINUTE
}

/// `holds.tsv`: [`TSV_HEADER`], then one freeze a line, `start\tseconds\trepeat|late`, to the millisecond.
pub fn tsv(holds: &[Hold]) -> String {
    let mut text = format!("{TSV_HEADER}\n");
    for hold in holds {
        let kind = if hold.late { "late" } else { "repeat" };
        text.push_str(&format!("{:.3}\t{:.3}\t{kind}\n", hold.at, hold.seconds));
    }
    text
}

/// Is this `holds.tsv` from the current measure?
pub fn tsv_is_current(text: &str) -> bool {
    text.lines().next() == Some(TSV_HEADER)
}

pub fn parse_tsv(text: &str) -> Vec<Hold> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let at = fields.next()?.parse().ok()?;
            let seconds = fields.next()?.trim().parse().ok()?;
            let late = fields.next().map(str::trim) == Some("late");
            Some(Hold { at, seconds, late })
        })
        .collect()
}

/// What is said of a stuttering recording: a warning, since it is something to act on, with the worst place named
/// and, when smoothing cannot help, what can.
pub fn stutter_log(lane: &str, holds: &[Hold], length: f64) -> String {
    // The first of the longest: where to look first.
    let worst = holds.iter().copied().fold(
        Hold {
            at: 0.0,
            seconds: 0.0,
            late: false,
        },
        |worst, hold| {
            if hold.seconds > worst.seconds {
                hold
            } else {
                worst
            }
        },
    );
    let mut line = format!(
        "!!! [{lane}] stutters: {} visible freeze(s), {:.0} a minute, up to {:.0} ms (the longest at {})",
        holds.len(),
        per_minute(holds, length),
        worst.seconds * 1000.0,
        crate::tools::mm_ss(worst.at)
    );
    if !worth_smoothing(holds, length) {
        line.push_str(" -- the frames come late or stand too long to be filled in: record at a steady frame rate");
    }
    line
}
