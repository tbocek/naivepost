//! 04 F1.6 S7 (new): held pictures. A recorder that cannot keep up writes the picture it has again, so the
//! file's frames come on time and some of them show nothing new: the video stutters. This finds those stretches
//! per recording, from one pass over every frame, and says which recordings are choppy.
//!
//! The measure is the mean change of the luma from one frame to the next, on the picture scaled to
//! [`SCAN_WIDTH`]. A camera's picture always changes a little (its own noise); a frame written again changes by
//! nothing.

/// The width the scan looks at: enough to tell "nothing new" from "almost nothing", cheap to decode.
pub const SCAN_WIDTH: u32 = 480;
/// A frame that changed by less than this (mean luma, of 255) shows the picture before it again.
pub const SAME_PICTURE: f64 = 0.03;
/// The shortest stretch counted: one repeated frame is how a 30 fps camera looks in a 60 fps file.
pub const HOLD_MIN_SECONDS: f64 = 0.05;
/// The longest stretch counted: past it the picture is not stuttering, it is standing (a slide, a pause).
pub const HOLD_MAX_SECONDS: f64 = 1.0;
/// A recording is called choppy when it shows held pictures for more than this share of its length.
pub const CHOPPY_SHARE: f64 = 0.03;

/// One stretch in which the picture did not change: where it starts in the file and how long it stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hold {
    pub at: f64,
    pub seconds: f64,
}

/// ffmpeg's arguments for the scan: every frame, its time and its change against the frame before.
pub fn scan_plan() -> Vec<String> {
    vec![
        "-an".to_string(),
        "-vf".to_string(),
        format!(
            "scale={SCAN_WIDTH}:-2,tblend=all_mode=difference,signalstats,metadata=print:key=lavfi.signalstats.YAVG:file=-"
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
        } else if let Some(value) = line.trim().strip_prefix("lavfi.signalstats.YAVG=") {
            if let (Some(time), Ok(change)) = (at.take(), value.parse::<f64>()) {
                frames.push((time, change));
            }
        }
    }
    frames
}

/// The held stretches of a scan: runs of frames that show the picture before them again, between
/// [`HOLD_MIN_SECONDS`] and [`HOLD_MAX_SECONDS`] long. A run's length is from its first repeated frame to the
/// next frame that shows something new.
pub fn holds(frames: &[(f64, f64)]) -> Vec<Hold> {
    let mut out = Vec::new();
    let mut started: Option<f64> = None;
    for (at, change) in frames {
        match (started, *change < SAME_PICTURE) {
            (None, true) => started = Some(*at),
            (Some(from), false) => {
                let seconds = at - from;
                if (HOLD_MIN_SECONDS - 1e-9..=HOLD_MAX_SECONDS).contains(&seconds) {
                    out.push(Hold { at: from, seconds });
                }
                started = None;
            }
            _ => {}
        }
    }
    out
}

/// How much of `length` seconds stands in held pictures.
pub fn held_share(holds: &[Hold], length: f64) -> f64 {
    if length <= 0.0 {
        return 0.0;
    }
    holds.iter().map(|hold| hold.seconds).sum::<f64>() / length
}

pub fn is_choppy(holds: &[Hold], length: f64) -> bool {
    held_share(holds, length) > CHOPPY_SHARE
}

/// `holds.tsv`: one stretch a line, `start\tseconds`, to the millisecond.
pub fn tsv(holds: &[Hold]) -> String {
    holds
        .iter()
        .map(|hold| format!("{:.3}\t{:.3}\n", hold.at, hold.seconds))
        .collect()
}

pub fn parse_tsv(text: &str) -> Vec<Hold> {
    text.lines()
        .filter_map(|line| {
            let (at, seconds) = line.split_once('\t')?;
            Some(Hold {
                at: at.parse().ok()?,
                seconds: seconds.trim().parse().ok()?,
            })
        })
        .collect()
}

/// What is said of a choppy recording: a warning, since it is something to act on, with the worst place named.
pub fn choppy_log(lane: &str, holds: &[Hold], length: f64) -> String {
    let worst = holds
        .iter()
        .copied()
        .max_by(|a, b| a.seconds.total_cmp(&b.seconds))
        .unwrap_or(Hold { at: 0.0, seconds: 0.0 });
    format!(
        "!!! [{lane}] choppy: the picture stands still {} time(s), {:.0}% of the recording, for up to {:.0} ms (the longest at {})",
        holds.len(),
        held_share(holds, length) * 100.0,
        worst.seconds * 1000.0,
        crate::tools::mm_ss(worst.at)
    )
}
