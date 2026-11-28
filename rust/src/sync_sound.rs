//! 04-prepare F1.14: line the recordings up by sound. What is left after the names placed everything is
//! measured and taken out of the copy in `sources/`; nothing is stored, so nothing downstream knows.

use std::path::{Path, PathBuf};

use crate::layout::{self, Tree};
use crate::project::Project;
use crate::run_stages;

pub const SYNC_TASK: &str = "naivepost:sync";

/// Mono at this rate: enough for speech, and an hour is 29 MB.
pub const RATE: usize = 8000;
const HOP: usize = RATE / 100;

/// P.eng.syncProbeSeconds: how much shared sound the coarse search compares.
pub const PROBE_SECONDS: f64 = 120.0;
/// P.eng.syncSearchSeconds: how far either way the coarse search looks.
pub const SEARCH_SECONDS: f64 = 600.0;
/// P.eng.syncMinWindows: this many windows in a row must agree before an offset is believed.
pub const MIN_WINDOWS: usize = 6;
/// P.eng.syncMinMatch: the least correlation a window counts with.
pub const MIN_MATCH: f64 = 0.5;
/// P.eng.syncDriftPpm: a slope past this is two clocks drifting apart.
pub const DRIFT_PPM: f64 = 20.0;
pub const VIDEO_CRF: u32 = 16;
/// Under this either way a recording already lines up.
pub const ALIGNED_SECONDS: f64 = 0.005;
/// A picture is only encoded again past half a frame of 25 a second.
pub const VIDEO_ALIGNED_SECONDS: f64 = 0.02;
const STEP_SECONDS: f64 = 5.0;
const WINDOW_SECONDS: f64 = 10.0;
const AROUND_SECONDS: f64 = 0.6;
const FINE_SECONDS: f64 = 0.015;
const FINE_WINDOW_SECONDS: f64 = 4.0;
const AGREE_FINE: f64 = 0.002;
const AGREE_COARSE: f64 = 0.006;
/// A later window this far from the offset in force, twice in a row, is a jump.
const JUMP_SECONDS: f64 = 0.02;

/// `fine`: the samples agreed too, not just the loudness (two microphones in one room often agree only so).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub at: f64,
    pub offset: f64,
    pub score: f64,
    pub fine: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Jump {
    pub at: f64,
    /// The change of the offset: negative when the reference lost sound the other kept.
    pub by: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// `offset` > 0: the other started that long after the reference (silence goes in front); < 0: before.
    Found {
        offset: f64,
        jumps: Vec<Jump>,
        /// Milliseconds a minute the other drifts against the reference, when past [`DRIFT_PPM`].
        drift_ms_per_minute: Option<f64>,
    },
    NotFound,
}

pub fn envelope(samples: &[f32]) -> Vec<f32> {
    let mut curve: Vec<f32> = samples
        .as_chunks::<HOP>()
        .0
        .iter()
        .map(|chunk| {
            let power: f32 = chunk.iter().map(|x| x * x).sum::<f32>() / HOP as f32;
            (power + 1e-9).ln()
        })
        .collect();
    let mean = curve.iter().sum::<f32>() / curve.len().max(1) as f32;
    for value in &mut curve {
        *value -= mean;
    }
    curve
}

/// Pearson's correlation of two equal stretches; 0 when either is flat.
fn pearson(a: &[f32], b: &[f32]) -> f64 {
    let n = a.len().min(b.len());
    if n == 0 {
        return 0.0;
    }
    let (a, b) = (&a[..n], &b[..n]);
    let mean_a = a.iter().sum::<f32>() / n as f32;
    let mean_b = b.iter().sum::<f32>() / n as f32;
    let (mut ab, mut aa, mut bb) = (0f64, 0f64, 0f64);
    for (x, y) in a.iter().zip(b) {
        let (x, y) = ((x - mean_a) as f64, (y - mean_b) as f64);
        ab += x * y;
        aa += x * x;
        bb += y * y;
    }
    if aa <= 0.0 || bb <= 0.0 {
        return 0.0;
    }
    ab / (aa * bb).sqrt()
}

/// The peak is placed between two steps by its shape. Lag L pairs `reference[at + i]` with `other[at - L + i]`.
fn best_lag(
    reference: &[f32],
    other: &[f32],
    at: usize,
    len: usize,
    lags: std::ops::RangeInclusive<i64>,
) -> Option<(f64, f64)> {
    let mut scores: Vec<(i64, f64)> = Vec::new();
    for lag in lags {
        let start = at as i64 - lag;
        if start < 0 || at + len > reference.len() || start as usize + len > other.len() {
            continue;
        }
        let start = start as usize;
        scores.push((
            lag,
            pearson(&reference[at..at + len], &other[start..start + len]),
        ));
    }
    let (index, &(lag, score)) = scores
        .iter()
        .enumerate()
        .max_by(|a, b| a.1 .1.total_cmp(&b.1 .1))?;
    let mut exact = lag as f64;
    if index > 0 && index + 1 < scores.len() {
        let (before, after) = (scores[index - 1].1, scores[index + 1].1);
        let bend = before - 2.0 * score + after;
        if bend < 0.0 {
            exact += 0.5 * (before - after) / bend;
        }
    }
    Some((exact, score))
}

pub fn coarse(reference: &[f32], other: &[f32], expected: f64, search: f64) -> Option<(f64, f64)> {
    let probe = (PROBE_SECONDS * 100.0) as usize;
    let centre = (expected * 100.0).round() as i64;
    let reach = (search * 100.0) as i64;
    let mut best: Option<(i64, f64)> = None;
    for lag in centre - reach..=centre + reach {
        // ⏹ is felt inside the search: it tries up to 120,000 lags, seconds of work on a long recording.
        if lag % 1000 == 0 && crate::cancel_leg::cancelled() {
            return None;
        }
        let at = lag.max(0) as usize;
        let start = (at as i64 - lag) as usize;
        let len = probe
            .min(reference.len().saturating_sub(at))
            .min(other.len().saturating_sub(start));
        // Under a quarter of the probe there is too little shared sound to believe a peak.
        if len < probe / 4 {
            continue;
        }
        let score = pearson(&reference[at..at + len], &other[start..start + len]);
        if best.is_none_or(|(_, had)| score > had) {
            best = Some((lag, score));
        }
    }
    best.map(|(lag, score)| (lag as f64 / 100.0, score))
}

pub fn windows(reference: &[f32], other: &[f32], start_offset: f64) -> Vec<Window> {
    let reference_env = envelope(reference);
    let other_env = envelope(other);
    let overall = rms(reference);
    let window = (WINDOW_SECONDS * RATE as f64) as usize;
    let fine_window = (FINE_WINDOW_SECONDS * RATE as f64) as usize;
    let mut found = Vec::new();
    let mut around = start_offset;
    let mut at = STEP_SECONDS.max(start_offset + STEP_SECONDS);
    while ((at + WINDOW_SECONDS) * RATE as f64) as usize <= reference.len() {
        if crate::cancel_leg::cancelled() {
            return found;
        }
        let from = (at * RATE as f64) as usize;
        if rms(&reference[from..from + window]) < overall * 0.05 {
            at += STEP_SECONDS;
            continue;
        }
        let env_at = (at * 100.0) as usize;
        let env_len = (WINDOW_SECONDS * 100.0) as usize;
        let centre = (around * 100.0).round() as i64;
        let reach = (AROUND_SECONDS * 100.0) as i64;
        if let Some((lag, score)) = best_lag(
            &reference_env,
            &other_env,
            env_at,
            env_len,
            centre - reach..=centre + reach,
        ) {
            let by_loudness = lag / 100.0;
            let centre = (by_loudness * RATE as f64).round() as i64;
            let reach = (FINE_SECONDS * RATE as f64) as i64;
            let fine = best_lag(
                reference,
                other,
                from,
                fine_window,
                centre - reach..=centre + reach,
            )
            .filter(|(_, score)| *score >= MIN_MATCH);
            let answer = match fine {
                Some((lag, score)) => Some(Window {
                    at,
                    offset: lag / RATE as f64,
                    score,
                    fine: true,
                }),
                None if score >= MIN_MATCH => Some(Window {
                    at,
                    offset: by_loudness,
                    score,
                    fine: false,
                }),
                None => None,
            };
            if let Some(answer) = answer {
                around = answer.offset;
                found.push(answer);
            }
        }
        at += STEP_SECONDS;
    }
    found
}

fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).sqrt()
}

fn agree(a: &Window, b: &Window) -> bool {
    let within = if a.fine && b.fine {
        AGREE_FINE
    } else {
        AGREE_COARSE
    };
    (a.offset - b.offset).abs() <= within
}

/// S4: the offset of the first [`MIN_WINDOWS`] windows in a row that agree, every later jump, and a drift.
pub fn verdict(found: &[Window]) -> Verdict {
    let Some(first) = (0..found.len()).find(|&i| {
        i + MIN_WINDOWS <= found.len()
            && found[i..i + MIN_WINDOWS].windows(2).all(|pair| {
                agree(&pair[0], &pair[1]) && pair[1].at - pair[0].at <= STEP_SECONDS * 2.5
            })
    }) else {
        return Verdict::NotFound;
    };
    let mut run: Vec<f64> = found[first..first + MIN_WINDOWS]
        .iter()
        .map(|window| window.offset)
        .collect();
    run.sort_by(f64::total_cmp);
    let offset = run[run.len() / 2];

    let mut jumps = Vec::new();
    let mut in_force = offset;
    let mut steady_until = first;
    for i in first + 1..found.len() {
        let away = found[i].offset - in_force;
        if away.abs() <= JUMP_SECONDS {
            if jumps.is_empty() {
                steady_until = i;
            }
            in_force = found[i].offset;
            continue;
        }
        if found.get(i + 1).is_some_and(|next| agree(&found[i], next)) {
            jumps.push(Jump {
                at: found[i].at,
                by: away,
            });
            in_force = found[i].offset;
        }
    }

    let (from, to) = (&found[first], &found[steady_until]);
    let span = to.at - from.at;
    let drift_ms_per_minute = (span >= 60.0)
        .then(|| (to.offset - from.offset) / span)
        .filter(|slope| slope.abs() * 1e6 > DRIFT_PPM)
        .map(|slope| slope * 60.0 * 1000.0);

    Verdict::Found {
        offset,
        jumps,
        drift_ms_per_minute,
    }
}

/// `expected` is what their names already account for; the answer is in each file's own seconds.
pub fn measure(reference: &[f32], other: &[f32], expected: f64) -> Verdict {
    let Some((rough, _)) = coarse(
        &envelope(reference),
        &envelope(other),
        expected,
        SEARCH_SECONDS,
    ) else {
        return Verdict::NotFound;
    };
    verdict(&windows(reference, other, rough))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Move {
    Aligned,
    Sound,
    Picture,
    /// Converting lossy sound changes its name, which this build does not do yet.
    LossySound,
    Outside,
}

pub fn decide(path: &Path, sources_dir: &Path, offset: f64) -> Move {
    let video = crate::add_sources::is_video(path);
    let threshold = if video {
        VIDEO_ALIGNED_SECONDS
    } else {
        ALIGNED_SECONDS
    };
    if offset.abs() < threshold {
        return Move::Aligned;
    }
    if path.parent() != Some(sources_dir) {
        return Move::Outside;
    }
    if video {
        return Move::Picture;
    }
    match extension(path).as_str() {
        "flac" | "wav" => Move::Sound,
        _ => Move::LossySound,
    }
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Silence in front or the start off, every other sample as it was; the rate and a `.wav`'s codec are its own.
pub fn sound_args(
    from: &Path,
    to: &Path,
    offset: f64,
    sample_rate: u32,
    codec: &str,
) -> Vec<String> {
    let samples = (offset.abs() * sample_rate as f64).round() as u64;
    let filter = if offset > 0.0 {
        format!("adelay={samples}S:all=1")
    } else {
        format!("atrim=start_sample={samples},asetpts=PTS-STARTPTS")
    };
    let mut args: Vec<String> = ["-v", "error", "-y", "-i"].map(String::from).to_vec();
    args.push(from.display().to_string());
    args.extend(["-map", "0:a", "-af"].map(String::from));
    args.push(filter);
    args.push("-c:a".into());
    args.push(codec.to_string());
    args.push(to.display().to_string());
    args
}

pub fn picture_args(from: &Path, to: &Path, offset: f64) -> Vec<String> {
    let seconds = format!("{:.6}", offset.abs());
    let millis = format!("{:.3}", offset.abs() * 1000.0);
    let (video, audio) = if offset > 0.0 {
        (
            format!("tpad=start_duration={seconds}:color=black"),
            format!("adelay={millis}:all=1"),
        )
    } else {
        (
            format!("trim=start={seconds},setpts=PTS-STARTPTS"),
            format!("atrim=start={seconds},asetpts=PTS-STARTPTS"),
        )
    };
    let audio_codec: &[&str] = if extension(from) == "mkv" {
        &["-c:a", "flac"]
    } else {
        &["-c:a", "aac", "-b:a", "256k"]
    };
    let mut args: Vec<String> = ["-v", "error", "-y", "-i"].map(String::from).to_vec();
    args.push(from.display().to_string());
    args.extend(["-map", "0:v:0", "-map", "0:a?", "-vf"].map(String::from));
    args.push(video);
    args.push("-af".into());
    args.push(audio);
    args.extend(
        [
            "-fps_mode",
            "passthrough",
            "-c:v",
            "libx264",
            "-preset",
            "fast",
            "-crf",
        ]
        .map(String::from),
    );
    args.push(VIDEO_CRF.to_string());
    args.extend(audio_codec.iter().map(|part| part.to_string()));
    args.push(to.display().to_string());
    args
}

fn started(offset: f64) -> String {
    if offset > 0.0 {
        format!("{:.3} s after", offset)
    } else {
        format!("{:.3} s before", -offset)
    }
}

pub fn moved_line(name: &str, reference: &str, offset: f64, how: &Move) -> String {
    let what = match (how, offset > 0.0) {
        (Move::Picture, true) => format!(
            "the copy in sources/ is encoded again with that much black in front (one generation, CRF {VIDEO_CRF}; the recording itself is untouched)"
        ),
        (Move::Picture, false) => format!(
            "the copy in sources/ is encoded again with that much taken off its start (one generation, CRF {VIDEO_CRF}; the recording itself is untouched)"
        ),
        (_, true) => "that much silence is put in front of the copy in sources/".to_string(),
        (_, false) => "that much is taken off the start of the copy in sources/".to_string(),
    };
    format!(
        ">>> sync: {name} started {} {reference} -- {what}",
        started(offset)
    )
}

/// Planned whenever two sources could share seconds; whether they do is known only after decoding (S1).
pub fn stage(project: &Project) -> run_stages::Stage {
    let tasks = if project.sources.len() >= 2 {
        vec![run_stages::Task::run_it(
            "lining up the recordings",
            SYNC_TASK,
            Vec::new(),
        )]
    } else {
        Vec::new()
    };
    run_stages::Stage {
        track: crate::runqueue::TRACK_FRAMES,
        name: "sync",
        phase: 1,
        of: 2,
        kind: "file",
        tasks,
    }
}

pub fn run_task(_task: &run_stages::Task, log: &mut impl FnMut(&str)) -> Result<(), String> {
    let session = crate::startup::open_dir();
    let tree = Tree::new(&session)
        .map_err(|_| format!("{}: not a project folder to line up in", session.display()))?;
    let project = crate::project::load(&session)?;
    let configured = crate::settings::from_environment()
        .map(|paths| crate::settings::read(&paths).unwrap_or_default().ffmpeg)
        .unwrap_or_default();
    let tools = Tools {
        ffmpeg: crate::separate_media::program(&configured),
        ffprobe: crate::services::ffprobe_for(&configured, "ffprobe"),
    };
    pass(&tree, &project, &tools, log)
}

pub struct Tools {
    pub ffmpeg: String,
    pub ffprobe: String,
}

struct Heard {
    name: String,
    path: PathBuf,
    footage: bool,
    /// F1.15: the recordings this video hears in place of its own sound ([`crate::sources::heard_by`]), by row name.
    hears: Vec<String>,
    /// F1.15: the recordings its copy already carries in place of its own sound, by row name.
    carries: Vec<String>,
    placed: f64,
    samples: Vec<f32>,
}

impl Heard {
    fn seconds(&self) -> f64 {
        self.samples.len() as f64 / RATE as f64
    }
    fn shares_with(&self, other: &Heard) -> bool {
        self.placed < other.placed + other.seconds() && other.placed < self.placed + self.seconds()
    }
}

pub fn pass(
    tree: &Tree,
    project: &Project,
    tools: &Tools,
    log: &mut impl FnMut(&str),
) -> Result<(), String> {
    let names: Vec<String> = project
        .sources
        .iter()
        .map(|source| crate::audio_task::source_lane(&source.path))
        .collect();
    let clock = crate::group_time::clock(project);

    // S1 before S3: whether a recording shares seconds is read off its name and probed length before any decode;
    // an unreadable length counts as sharing.
    let spans: Vec<Option<(f64, f64)>> = project
        .sources
        .iter()
        .enumerate()
        .map(|(index, source)| {
            let path = layout::resolve(tree.dir(), tree.dir(), &source.path);
            let seconds = probed_seconds(&tools.ffprobe, &path)?;
            let at = clock.offset(index);
            Some((at, at + seconds))
        })
        .collect();
    let shares = |index: usize| -> bool {
        let Some((from, to)) = spans[index] else {
            return true;
        };
        spans.iter().enumerate().any(|(other, span)| {
            other != index
                && span.is_none_or(|(other_from, other_to)| from < other_to && other_from < to)
        })
    };

    let mut heard = Vec::new();
    for (index, source) in project.sources.iter().enumerate() {
        if crate::cancel_leg::cancelled() {
            return Ok(());
        }
        let path = layout::resolve(tree.dir(), tree.dir(), &source.path);
        // A camera hearing another recording (F1.15) is read whatever it shares.
        let hears: Vec<String> = crate::sources::heard_by(project, index)
            .into_iter()
            .map(|other| names[other].clone())
            .collect();
        if source.clip || !path.exists() || !(shares(index) || !hears.is_empty()) {
            continue;
        }
        // No sound, or unreadable: it stays where its name puts it and the run goes on.
        let samples = match decode(tree, &path, &names[index], tools, log) {
            Ok(samples) if samples.len() >= RATE => samples,
            Ok(_) => continue,
            // ⏹ killed the decode: that is the stop, not a file with no sound.
            Err(_) if crate::cancel_leg::cancelled() => return Ok(()),
            Err(why) => {
                log(&format!(
                    ">>> sync: {} has no sound to line it up by -- left where its name puts it ({})",
                    names[index],
                    why.lines().last().unwrap_or_default()
                ));
                continue;
            }
        };
        // What an earlier ▶ already put into the copy: its own sound is gone, so it is lined up through those.
        let carries = if hears.is_empty() {
            Vec::new()
        } else {
            carried_tag(&path, tools, log)
                .map(|tag| tag.split('+').map(str::to_string).collect())
                .unwrap_or_default()
        };
        heard.push(Heard {
            name: names[index].clone(),
            path,
            footage: source.footage,
            hears,
            carries,
            placed: clock.offset(index),
            samples,
        });
    }
    if heard.len() < 2 {
        return lend(tree, &heard, &[], tools, log);
    }

    let reference = heard.iter().position(|source| source.footage).unwrap_or(0);
    let sources_dir = tree.dir().join("sources");
    let mut placed_ok = vec![false; heard.len()];
    placed_ok[reference] = true;
    // A camera that carries recordings was lined up when it was given them, and its own sound to measure is gone;
    // two groups' cameras carry two different microphones, which agree only as far as each hears the other.
    for (index, camera) in heard.iter().enumerate() {
        if !camera.carries.is_empty() {
            placed_ok[index] = true;
        }
    }
    for index in 0..heard.len() {
        if index == reference || !heard[index].carries.is_empty() {
            continue;
        }
        if crate::cancel_leg::cancelled() {
            return Ok(());
        }
        // A recording a camera carries is measured against that camera, whose sound it is.
        let carrier = (0..heard.len()).find(|&other| {
            heard[other].carries.contains(&heard[index].name)
                && heard[index].shares_with(&heard[other])
        });
        let Some(against) = carrier
            .into_iter()
            .chain(std::iter::once(reference))
            .chain(0..heard.len())
            .find(|&other| {
                other != index && placed_ok[other] && heard[index].shares_with(&heard[other])
            })
            // Nothing placed runs over it: a camera that hears it is whose sound it is, wherever that camera stands
            // (a later take with a recording of its own).
            .or_else(|| {
                (0..heard.len()).find(|&other| {
                    heard[other].hears.contains(&heard[index].name)
                        && heard[index].shares_with(&heard[other])
                })
            })
        else {
            continue;
        };
        let (this, that) = (&heard[index], &heard[against]);
        let expected = this.placed - that.placed;
        let found = measure(&that.samples, &this.samples, expected);
        if crate::cancel_leg::cancelled() {
            return Ok(());
        }
        let Verdict::Found {
            offset,
            jumps,
            drift_ms_per_minute,
        } = found
        else {
            log(&format!(
                "!!! sync: {} could not be placed against {} by its sound -- it stays where its name puts it",
                this.name, that.name
            ));
            continue;
        };
        let left = offset - expected;
        for jump in &jumps {
            log(&format!(
                ">>> sync: {}'s own sound jumps against {} around {} ({:+.2} s)",
                that.name,
                this.name,
                crate::tools::mm_ss(jump.at),
                jump.by
            ));
        }
        if let Some(drift) = drift_ms_per_minute {
            log(&format!(
                ">>> sync: {} drifts {:.1} ms a minute against {} -- lined up at the start",
                this.name, drift, that.name
            ));
        }
        let how = decide(&this.path, &sources_dir, left);
        match how {
            Move::Aligned => log(&format!(
                ">>> sync: {} already lines up with {}",
                this.name, that.name
            )),
            Move::Outside => log(&format!(
                "!!! sync: {} is {:.3} s off {} and is not in the project's sources/ -- add it again to have it lined up",
                this.name,
                left.abs(),
                that.name
            )),
            Move::LossySound => log(&format!(
                "!!! sync: {} started {} {} -- a .{} is not written again yet, so it stays where its name puts it",
                this.name,
                started(left),
                that.name,
                extension(&this.path)
            )),
            Move::Sound | Move::Picture => {
                write_again(&this.path, left, &how, tools, log)?;
                log(&moved_line(&this.name, &that.name, left, &how));
                let inputs = tree.input_dir(&this.name);
                if inputs.exists() && std::fs::remove_dir_all(&inputs).is_ok() {
                    log(&format!(
                        ">>> sync: {}'s transcript and frames are made again, on its new start",
                        this.name
                    ));
                }
                placed_ok[index] = true;
                // The samples in hand are moved the same way, since they may still serve as a reference.
                let moved = shifted(&heard[index].samples, left);
                heard[index].samples = moved;
                continue;
            }
        }
        placed_ok[index] = matches!(how, Move::Aligned);
    }
    lend(tree, &heard, &placed_ok, tools, log)
}

pub const SOUND_TAG: &str = "NAIVEPOST_SOUND";

/// One `‹base›\t‹carrier›` line per row whose sound is the carrier's, so it is not transcribed again.
pub fn same_sound_path(tree: &Tree) -> PathBuf {
    tree.prepare_dir().join("same_sound.tsv")
}

pub fn same_as(tree: &Tree, base: &str) -> Option<String> {
    let listed = std::fs::read_to_string(same_sound_path(tree)).ok()?;
    listed.lines().find_map(|line| {
        let (row, carrier) = line.split_once('\t')?;
        (row == base).then(|| carrier.to_string())
    })
}

/// Read off `carried.tsv` (what ▶ Prepare did), never the groups: a grouping ▶ has not acted on names nothing.
pub fn carried_names(carried: &str) -> std::collections::BTreeMap<String, String> {
    carried
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(camera, recordings)| (camera.to_string(), recordings.replace('+', " + ")))
        .collect()
}

fn carried_codec(camera: &Path) -> &'static [&'static str] {
    match extension(camera).as_str() {
        "mkv" => &["-c:a", "flac"],
        "mp4" | "mov" => &["-c:a", "alac"],
        "webm" => &["-c:a", "libopus", "-b:a", "192k"],
        _ => &["-c:a", "aac", "-b:a", "256k"],
    }
}

/// F1.15 S2: the camera's pictures copied, the recording's sound in place of its own, cut to its seconds.
pub fn lend_args(
    camera: &Path,
    recording: &Path,
    to: &Path,
    lead: f64,
    camera_seconds: f64,
    recording_name: &str,
) -> Vec<String> {
    let placed = if lead >= 0.0 {
        format!("atrim=start={lead:.6},asetpts=PTS-STARTPTS")
    } else {
        format!("adelay={:.3}:all=1", -lead * 1000.0)
    };
    let mut args: Vec<String> = ["-v", "error", "-y", "-i"].map(String::from).to_vec();
    args.push(camera.display().to_string());
    args.push("-i".into());
    args.push(recording.display().to_string());
    args.extend(["-map", "0:v", "-map", "1:a:0", "-c:v", "copy", "-af"].map(String::from));
    args.push(format!("{placed},atrim=end={camera_seconds:.6}"));
    args.extend(carried_codec(camera).iter().map(|part| part.to_string()));
    args.push("-metadata".into());
    args.push(format!("{SOUND_TAG}={recording_name}"));
    args.push(to.display().to_string());
    args
}

pub fn mix_args(
    camera: &Path,
    recordings: &[(&Path, f64)],
    to: &Path,
    camera_seconds: f64,
    carried: &str,
) -> Vec<String> {
    if let [(recording, lead)] = recordings {
        return lend_args(camera, recording, to, *lead, camera_seconds, carried);
    }
    let mut args: Vec<String> = ["-v", "error", "-y", "-i"].map(String::from).to_vec();
    args.push(camera.display().to_string());
    let mut graph = String::new();
    for (index, (recording, lead)) in recordings.iter().enumerate() {
        args.push("-i".into());
        args.push(recording.display().to_string());
        let placed = if *lead >= 0.0 {
            format!("atrim=start={lead:.6},asetpts=PTS-STARTPTS")
        } else {
            format!("adelay={:.3}:all=1", -lead * 1000.0)
        };
        graph.push_str(&format!("[{}:a:0]{placed}[r{index}];", index + 1));
    }
    for index in 0..recordings.len() {
        graph.push_str(&format!("[r{index}]"));
    }
    graph.push_str(&format!(
        "amix=inputs={}:normalize=0:duration=longest,atrim=end={camera_seconds:.6}[mix]",
        recordings.len()
    ));
    args.extend(["-filter_complex".to_string(), graph]);
    args.extend(["-map", "0:v", "-map", "[mix]", "-c:v", "copy"].map(String::from));
    args.extend(carried_codec(camera).iter().map(|part| part.to_string()));
    args.push("-metadata".into());
    args.push(format!("{SOUND_TAG}={carried}"));
    args.push(to.display().to_string());
    args
}

/// Everything a transcript was made into, so it is made again under the row's new sound.
pub fn forget_transcript(tree: &Tree, base: &str) {
    for file in [
        tree.transcript_fixed_tsv(base),
        tree.commentary_fixed_tsv(base),
        tree.subtitles_srt(base),
        tree.voice16k_wav(base),
        tree.input_dir(base).join("voice16k.clock"),
        words_mark(tree, base),
        tree.words_json(base),
        tree.asrchunks_json(base),
        tree.words_aligned_json(base),
        tree.turns_json(base),
        tree.transcript_txt(base),
        tree.transcript_tsv(base),
        tree.transcript_srt(base),
    ] {
        let _ = std::fs::remove_file(file);
    }
}

/// What each camera plays, `‹camera›⇥‹recordings›` (`a+b`): its group's recordings, which a camera transcribed as
/// another's ([`same_as`]) no longer says by itself.
pub fn carried_path(tree: &Tree) -> PathBuf {
    tree.prepare_dir().join("carried.tsv")
}

/// The recordings whose mix a camera's words were heard from, when they are more than it plays (F1.15 S3).
fn words_mark(tree: &Tree, base: &str) -> PathBuf {
    tree.input_dir(base).join("voice16k.mix")
}

/// F1.15 S3: the conversation's recordings mixed onto the camera's clock, as the decode writes `voice16k.wav`.
pub fn words_mix_args(recordings: &[(&Path, f64)], to: &Path, camera_seconds: f64) -> Vec<String> {
    let mut args: Vec<String> = ["-v", "error", "-y"].map(String::from).to_vec();
    let mut graph = String::new();
    for (index, (recording, lead)) in recordings.iter().enumerate() {
        args.push("-i".into());
        args.push(recording.display().to_string());
        let placed = if *lead >= 0.0 {
            format!("atrim=start={lead:.6},asetpts=PTS-STARTPTS")
        } else {
            format!("adelay={:.3}:all=1", -lead * 1000.0)
        };
        graph.push_str(&format!("[{index}:a:0]{placed}[r{index}];"));
    }
    for index in 0..recordings.len() {
        graph.push_str(&format!("[r{index}]"));
    }
    graph.push_str(&format!(
        "amix=inputs={}:normalize=0:duration=longest,atrim=end={camera_seconds:.6}[mix]",
        recordings.len()
    ));
    args.extend(["-filter_complex".to_string(), graph]);
    // The decode's shape (`decode_audio::decode_plan`); the graph already put every recording on the camera's clock.
    let rate = crate::transcribe::SAMPLE_RATE.to_string();
    args.extend(
        [
            "-map",
            "[mix]",
            "-ar",
            &rate,
            "-ac",
            "1",
            "-c:a",
            "pcm_s16le",
        ]
        .map(String::from),
    );
    args.push(to.display().to_string());
    args
}

/// F1.15: each video plays the mix of the recordings it hears that run over it and were lined up; the cameras of one
/// conversation are transcribed once, from all their recordings (`same_sound.tsv`).
fn lend(
    tree: &Tree,
    heard: &[Heard],
    placed_ok: &[bool],
    tools: &Tools,
    log: &mut impl FnMut(&str),
) -> Result<(), String> {
    let before = std::fs::read_to_string(same_sound_path(tree)).unwrap_or_default();
    let mut own: Vec<&str> = Vec::new();
    // Each camera given sound, with the recordings it plays, in the list's order.
    let mut lent: Vec<(&Heard, Vec<&Heard>)> = Vec::new();
    for camera in heard.iter().filter(|source| !source.hears.is_empty()) {
        if crate::cancel_leg::cancelled() {
            return Ok(());
        }
        let shared = |other: &Heard| {
            (camera.placed + camera.seconds()).min(other.placed + other.seconds())
                - camera.placed.max(other.placed)
        };
        let lendable = |index: usize, other: &Heard| {
            !crate::add_sources::is_video(&other.path)
                && placed_ok.get(index).copied().unwrap_or(false)
                && shared(other) > 0.0
        };
        // Every recording it hears that runs over it: a take of its group's microphone, or the room's in no group.
        let lenders: Vec<&Heard> = heard
            .iter()
            .enumerate()
            .filter(|(index, other)| camera.hears.contains(&other.name) && lendable(*index, other))
            .map(|(_, other)| other)
            .collect();
        if lenders.is_empty() {
            own.push(&camera.name);
            continue;
        }
        let carried = joined(&lenders);
        // Read before the lining up, which leaves a camera that carries recordings where it is.
        if camera.carries.join("+") != carried {
            let mut flight = camera.path.as_os_str().to_os_string();
            flight.push(format!(".part.{}", extension(&camera.path)));
            let flight = PathBuf::from(flight);
            let recordings: Vec<(&Path, f64)> = lenders
                .iter()
                .map(|lender| (lender.path.as_path(), camera.placed - lender.placed))
                .collect();
            let args = mix_args(
                &camera.path,
                &recordings,
                &flight,
                camera.seconds(),
                &carried,
            );
            let flags: Vec<&str> = args.iter().map(String::as_str).collect();
            if let Err(err) = crate::subprocess::run_listed(&tools.ffmpeg, &flags, |line| log(line))
            {
                let _ = std::fs::remove_file(&flight);
                return Err(format!(
                    "{}: could not be given {carried}'s sound -- {err}",
                    camera.name
                ));
            }
            std::fs::rename(&flight, &camera.path)
                .map_err(|err| format!("{}: {err}", camera.path.display()))?;
            forget_transcript(tree, &camera.name);
            log(&if lenders.len() == 1 {
                format!(
                    ">>> sound: {} now carries {carried}'s sound -- its own is replaced in the copy in sources/, the pictures are as they were",
                    camera.name
                )
            } else {
                format!(
                    ">>> sound: {} now carries the mix of {} recordings ({carried}) -- its own is replaced in the copy in sources/, the pictures are as they were",
                    camera.name,
                    lenders.len()
                )
            });
        }
        lent.push((camera, lenders));
    }
    // One line for all of them: a lecture of twenty takes and one narration says it once, not twenty times.
    if !own.is_empty() {
        log(&if let [one] = own.as_slice() {
            format!(
                ">>> sound: {one} keeps its own sound -- no recording it hears runs over it and was lined up by its sound"
            )
        } else {
            format!(
                ">>> sound: {} keep their own sound -- no recording they hear runs over them and was lined up by its sound",
                own.join(", ")
            )
        });
    }

    // S3: cameras that run at the same time are one conversation, its words heard once, by the first of them, from
    // every recording any of them plays; each microphone hears the other people too, so a transcript per camera
    // would hold every sentence twice. Takes one after another are conversations of their own.
    let mut talks: Vec<Vec<usize>> = Vec::new();
    for (at, (camera, _)) in lent.iter().enumerate() {
        let talk = talks
            .iter_mut()
            .find(|talk| talk.iter().any(|&other| lent[other].0.shares_with(camera)));
        match talk {
            Some(talk) => talk.push(at),
            None => talks.push(vec![at]),
        }
    }
    let mut same: Vec<(String, String)> = Vec::new();
    let mut words_from: Vec<(&Heard, Vec<&Heard>)> = Vec::new();
    for talk in &talks {
        let carrier = lent[talk[0]].0;
        let mut all: Vec<&Heard> = Vec::new();
        for &at in talk {
            let (camera, lenders) = &lent[at];
            if camera.name != carrier.name {
                same.push((camera.name.clone(), carrier.name.clone()));
            }
            for lender in lenders {
                if !all.iter().any(|held| held.name == lender.name) {
                    all.push(lender);
                }
            }
        }
        for lender in &all {
            if !same.iter().any(|(row, _)| row == &lender.name) {
                same.push((lender.name.clone(), carrier.name.clone()));
            }
        }
        words_from.push((carrier, all));
    }

    let now: String = same
        .iter()
        .map(|(row, carrier)| format!("{row}\t{carrier}\n"))
        .collect();
    if now != before {
        // A row that joins or leaves the list was transcribed under the other rule, so it is made again.
        let listed = |text: &str| -> Vec<String> {
            text.lines()
                .filter_map(|line| line.split_once('\t').map(|(row, _)| row.to_string()))
                .collect()
        };
        let (was, is) = (listed(&before), listed(&now));
        for base in was
            .iter()
            .filter(|base| !is.contains(base))
            .chain(is.iter().filter(|base| !was.contains(base)))
        {
            forget_transcript(tree, base);
        }
    }
    write_or_remove(&same_sound_path(tree), &now)?;
    let carried: String = lent
        .iter()
        .map(|(camera, lenders)| format!("{}\t{}\n", camera.name, joined(lenders)))
        .collect();
    write_or_remove(&carried_path(tree), &carried)?;

    // After every forget above, so a decode written here is not thrown away again.
    for (carrier, all) in &words_from {
        let plays = lent
            .iter()
            .find(|(camera, _)| camera.name == carrier.name)
            .map(|(_, lenders)| joined(lenders))
            .unwrap_or_default();
        let wanted = joined(all);
        let mark = words_mark(tree, &carrier.name);
        let held = std::fs::read_to_string(&mark).ok();
        if wanted == plays {
            if held.is_some() {
                forget_transcript(tree, &carrier.name);
            }
            continue;
        }
        if held.as_deref() == Some(wanted.as_str()) {
            continue;
        }
        forget_transcript(tree, &carrier.name);
        let out = tree.voice16k_wav(&carrier.name);
        std::fs::create_dir_all(tree.input_dir(&carrier.name))
            .map_err(|err| format!("{}: {err}", tree.input_dir(&carrier.name).display()))?;
        let recordings: Vec<(&Path, f64)> = all
            .iter()
            .map(|lender| (lender.path.as_path(), carrier.placed - lender.placed))
            .collect();
        let args = words_mix_args(&recordings, &out, carrier.seconds());
        let flags: Vec<&str> = args.iter().map(String::as_str).collect();
        if let Err(err) = crate::subprocess::run_listed(&tools.ffmpeg, &flags, |line| log(line)) {
            let _ = std::fs::remove_file(&out);
            return Err(format!(
                "{}: could not mix {wanted} to hear its words -- {err}",
                carrier.name
            ));
        }
        std::fs::write(
            crate::decode_audio::clock_mark(tree, &carrier.name),
            "the recording's own clock\n",
        )
        .and_then(|()| std::fs::write(&mark, &wanted))
        .map_err(|err| format!("{}: {err}", mark.display()))?;
        // The envelope is drawn from the decode, so it is made again from this one.
        let _ = std::fs::remove_file(tree.wave(&carrier.name));
        log(&format!(
            ">>> sound: {}'s words are heard from the mix of {wanted} -- it plays {plays}, but every microphone of the conversation is listened to once",
            carrier.name
        ));
    }
    for (row, carrier) in &same {
        log(&format!(
            ">>> sound: {row} is the same sound as {carrier} -- transcribed once, as {carrier}'s"
        ));
    }
    Ok(())
}

fn joined(recordings: &[&Heard]) -> String {
    recordings
        .iter()
        .map(|recording| recording.name.as_str())
        .collect::<Vec<_>>()
        .join("+")
}

fn write_or_remove(path: &Path, text: &str) -> Result<(), String> {
    if text.is_empty() {
        let _ = std::fs::remove_file(path);
        return Ok(());
    }
    if std::fs::read_to_string(path).ok().as_deref() == Some(text) {
        return Ok(());
    }
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(path, text))
        .map_err(|err| format!("{}: {err}", path.display()))
}

fn carried_tag(path: &Path, tools: &Tools, log: &mut impl FnMut(&str)) -> Option<String> {
    let shown = path.display().to_string();
    let args = [
        "-v",
        "error",
        "-show_entries",
        "format_tags",
        "-of",
        "default=nw=1",
        &shown,
    ];
    let answer = crate::subprocess::run(&tools.ffprobe, &args, |line| log(line)).ok()?;
    answer.lines().find_map(|line| {
        let (key, value) = line.trim().strip_prefix("TAG:")?.split_once('=')?;
        key.eq_ignore_ascii_case(SOUND_TAG)
            .then(|| value.to_string())
    })
}

fn shifted(samples: &[f32], offset: f64) -> Vec<f32> {
    let count = (offset.abs() * RATE as f64).round() as usize;
    if offset > 0.0 {
        let mut out = vec![0.0; count];
        out.extend_from_slice(samples);
        out
    } else {
        samples[count.min(samples.len())..].to_vec()
    }
}

fn probed_seconds(ffprobe: &str, path: &Path) -> Option<f64> {
    if !path.exists() {
        return None;
    }
    let shown = path.display().to_string();
    let out = crate::subprocess::run(
        ffprobe,
        &[
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
            &shown,
        ],
        |_| {},
    )
    .ok()?;
    out.trim()
        .parse::<f64>()
        .ok()
        .filter(|seconds| *seconds > 0.0)
}

fn decode(
    tree: &Tree,
    path: &Path,
    name: &str,
    tools: &Tools,
    log: &mut impl FnMut(&str),
) -> Result<Vec<f32>, String> {
    let scratch = tree.dir().join("cache");
    std::fs::create_dir_all(&scratch).map_err(|err| format!("{}: {err}", scratch.display()))?;
    let raw = scratch.join(format!("sync-{name}.s16"));
    let shown = path.display().to_string();
    let out = raw.display().to_string();
    let rate = RATE.to_string();
    let args = [
        "-v",
        "error",
        "-y",
        "-i",
        &shown,
        "-vn",
        "-map",
        "0:a:0",
        "-af",
        "aresample=async=1:first_pts=0",
        "-ac",
        "1",
        "-ar",
        &rate,
        "-f",
        "s16le",
        &out,
    ];
    let ran = crate::subprocess::run_listed(&tools.ffmpeg, &args, |line| log(line));
    let bytes = std::fs::read(&raw);
    let _ = std::fs::remove_file(&raw);
    ran.map_err(|err| format!("{name}: its sound could not be read to line it up -- {err}"))?;
    let bytes = bytes.map_err(|err| format!("{}: {err}", raw.display()))?;
    Ok(bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]) as f32 / 32768.0)
        .collect())
}

fn write_again(
    path: &Path,
    offset: f64,
    how: &Move,
    tools: &Tools,
    log: &mut impl FnMut(&str),
) -> Result<(), String> {
    let mut flight = path.as_os_str().to_os_string();
    flight.push(format!(".part.{}", extension(path)));
    let flight = PathBuf::from(flight);
    let args = match how {
        Move::Picture => picture_args(path, &flight, offset),
        _ => {
            let (rate, codec) = sound_facts(path, tools, log)?;
            let codec = if extension(path) == "flac" {
                "flac".to_string()
            } else {
                codec
            };
            sound_args(path, &flight, offset, rate, &codec)
        }
    };
    let flags: Vec<&str> = args.iter().map(String::as_str).collect();
    if let Err(err) = crate::subprocess::run_listed(&tools.ffmpeg, &flags, |line| log(line)) {
        let _ = std::fs::remove_file(&flight);
        return Err(format!(
            "{}: could not be written again to line it up -- {err}",
            path.display()
        ));
    }
    std::fs::rename(&flight, path).map_err(|err| format!("{}: {err}", path.display()))
}

fn sound_facts(
    path: &Path,
    tools: &Tools,
    log: &mut impl FnMut(&str),
) -> Result<(u32, String), String> {
    let shown = path.display().to_string();
    let args = [
        "-v",
        "error",
        "-select_streams",
        "a:0",
        "-show_entries",
        "stream=codec_name,sample_rate",
        "-of",
        "default=nw=1",
        &shown,
    ];
    let answer = crate::subprocess::run(&tools.ffprobe, &args, |line| log(line))?;
    let field = |key: &str| {
        answer
            .lines()
            .find_map(|line| line.trim().strip_prefix(key))
            .map(str::to_string)
    };
    let rate = field("sample_rate=")
        .and_then(|text| text.parse::<u32>().ok())
        .ok_or_else(|| format!("{}: ffprobe named no sample rate", path.display()))?;
    let codec = field("codec_name=")
        .ok_or_else(|| format!("{}: ffprobe named no codec", path.display()))?;
    Ok((rate, codec))
}
