//! F5.1 ▶ Produce (`spec/08-produce.md` F5.1) — the run's own decisions, with no window in them.
//! Both halves (words F5.6, render F5.2) arrive as closures ([`run_with`]).

use crate::cut::{self, Cut, NO_CUT_YET};
use crate::layout::Tree;
use crate::narration::Entry;
use crate::produce_embed;
use crate::produce_render as render;
use crate::produce_stamp;
use crate::project::{Codec, Container, Produce, Publish};
use crate::run::{self, Snapshot};

/// S1: the first refusal line, or `None` when both gates stand open; busy comes first.
pub fn refuse(busy: bool, has_cut: bool) -> Option<&'static str> {
    if busy {
        return Some(run::PAUSING);
    }
    if !has_cut {
        return Some(NO_CUT_YET);
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Skip,
    ConfirmOverwrite,
    Encode,
}

pub const SKIP_LOG: &str =
    ">>> the video is already what this page describes \u{2014} not encoding it again \
(\u{21bb} beside Transcode encodes anyway)";

/// S2's confirmation title; `base` is the file name without its folder.
pub fn overwrite_title(base: &str) -> String {
    format!("Overwrite {base}?")
}

pub fn overwrite_detail(path: &str, size: &str, age: &str) -> String {
    format!(
        "{path} \u{2014} {size}, {age}\n\nThe encode takes minutes and there is no undo for it."
    )
}

/// S2's (title, body); the age is said as an age ("3 minutes old"), not a timestamp.
pub fn overwrite_asked(video: &std::path::Path) -> (String, String) {
    let base = video
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "final".to_string());
    let (bytes, mtime) = produce_stamp::disk_facts(video);
    (
        overwrite_title(&base),
        overwrite_detail(
            &video.to_string_lossy(),
            &crate::produce_runs::human_size(bytes),
            &age_of(mtime),
        ),
    )
}

fn age_of(mtime: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|span| span.as_secs())
        .unwrap_or(0);
    let ago = now.saturating_sub(mtime);
    let unit = |count: u64, name: &str| format!("{count} {name} old");
    if ago < 60 {
        unit(ago.max(1), if ago == 1 { "second" } else { "seconds" })
    } else if ago < 3600 {
        let m = ago / 60;
        unit(m, if m == 1 { "minute" } else { "minutes" })
    } else if ago < 86_400 {
        let h = ago / 3600;
        unit(h, if h == 1 { "hour" } else { "hours" })
    } else {
        let d = ago / 86_400;
        unit(d, if d == 1 { "day" } else { "days" })
    }
}

pub const ANSWER_OVERWRITE: &str = "overwrite";
pub const ANSWER_CANCEL: &str = "cancel";

/// Only the deliberate word encodes: Cancel, × and any unknown id leave the standing video alone.
pub fn overwrite_proceeds(answer: &str) -> bool {
    answer == ANSWER_OVERWRITE
}

/// S2: a matching stamp with no video behind it is missing, and gets encoded.
pub fn gate(stamp_matches: bool, video_exists: bool) -> Gate {
    if stamp_matches && video_exists {
        return Gate::Skip;
    }
    if video_exists {
        Gate::ConfirmOverwrite
    } else {
        Gate::Encode
    }
}

/// Everything the run works from, gathered once at the press: the page stays editable during the render.
#[derive(Debug, Clone)]
pub struct Run {
    pub cut: Cut,
    pub lines: Vec<Entry>,
    pub settings: Produce,
    pub sources: Snapshot,
    pub publish: Option<Publish>,
    pub aspect: String,
    pub clips: usize,
    pub publish_written: bool,
    pub voice: String,
}

impl Run {
    pub fn video_file(&self) -> String {
        format!("produce/final.{}", container_name(self.settings.container))
    }
}

/// S3: the one "what is the cut" for render, subtitles, brief and stamp: the page's segments win, else the file.
pub fn what_is_the_cut(page_cut: Option<Cut>, tree: &Tree) -> Cut {
    match page_cut {
        Some(cut) if !cut.segs.is_empty() => cut,
        _ => cut::load(tree).unwrap_or_default(),
    }
}

/// S4: the opening line; its tail says whether the thumbnail and upload text are left, redrawn or written.
pub fn opening_line(run: &Run, redraw_pic: bool) -> String {
    let middle = format!(
        "{} clips at {}/{} crf {}",
        run.clips,
        container_name(run.settings.container),
        codec_name(run.settings.codec),
        run.settings.crf
    );
    if !run.publish_written {
        return format!(
            ">>> transcoding {}: {middle} \u{2014} the thumbnail and the upload text are left as they are",
            run.video_file()
        );
    }
    if redraw_pic {
        return format!(
            ">>> producing {}: {middle} and the thumbnail redrawn beside them",
            run.video_file()
        );
    }
    format!(
        ">>> producing {}: {middle} and the upload text and thumbnail written beside them",
        run.video_file()
    )
}

pub const WORDS_FAILED_TAIL: &str = "-- the render carries on";

pub fn words_failed(reason: &str) -> String {
    format!("!!! the upload text and thumbnail failed: {reason} {WORDS_FAILED_TAIL}")
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rendered {
    /// The run's verdict (S6), not the tag page's outcome.
    pub ok: bool,
    pub tag_ok: bool,
    /// S10: a stop outranks a failure.
    pub stopped: bool,
    pub seconds: f64,
    pub size: String,
}

impl Default for Rendered {
    fn default() -> Self {
        Rendered {
            ok: false,
            tag_ok: false,
            stopped: false,
            seconds: 0.0,
            size: "0 B".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Halves {
    pub words_ok: bool,
    pub words_reason: Option<String>,
    pub render_ok: bool,
    pub tag_ok: bool,
    pub stopped: bool,
    pub seconds: f64,
    pub size: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ending {
    pub status: &'static str,
    pub log: String,
    pub progress: String,
}

/// S6: the render's error is the verdict; the tag outcome is discarded on purpose (a finished video stands).
/// A stop outranks everything and is not a failure; no stamp is written.
pub fn finish(halves: &Halves) -> Ending {
    if halves.stopped {
        return Ending {
            status: render::stopped_log(),
            log: render::stopped_log().to_string(),
            progress: String::new(),
        };
    }
    let failed = produce_embed::render_verdict(!halves.render_ok, !halves.tag_ok);
    if failed {
        return Ending {
            status: render::failure_log(),
            log: render::failure_log().to_string(),
            progress: String::new(),
        };
    }
    Ending {
        status: render::STAGE_DONE,
        // The file name comes from `ending_for`; `finish` alone reports the word only.
        log: render::STAGE_DONE.to_string(),
        progress: String::new(),
    }
}

/// S6: the progress text, `produced <file> — X s, size`; the log keeps [`render::finished_log`]'s two-space form.
pub fn progress_text(file: &str, seconds: f64, size: &str) -> String {
    format!("produced {file} \u{2014} {size}, took {seconds:.1} s")
}

/// S6 with the file named; a stop and a failure keep their single-word lines.
pub fn ending_for(file: &str, halves: &Halves) -> Ending {
    let mut ending = finish(halves);
    if ending.status == render::STAGE_DONE {
        ending.log = render::finished_log(file, halves.seconds, &halves.size);
        ending.progress = progress_text(file, halves.seconds, &halves.size);
    }
    ending
}

pub fn run_with<FWords, FRender>(run: &Run, words: FWords, render_half: FRender) -> Ending
where
    FWords: FnMut(&Run) -> (bool, Option<String>),
    FRender: FnMut(&Run) -> Rendered,
{
    run_with_named(&run.video_file(), run, words, render_half)
}

/// [`run_with`] with the produced file given, so no folder is needed for the done line's path.
pub fn run_with_named<FWords, FRender>(
    file: &str,
    run: &Run,
    mut words: FWords,
    mut render_half: FRender,
) -> Ending
where
    FWords: FnMut(&Run) -> (bool, Option<String>),
    FRender: FnMut(&Run) -> Rendered,
{
    let (words_ok, words_reason) = words(run);
    let made = render_half(run);
    // One `Halves`, so the done log line and the bar's progress text read the same numbers.
    let halves = Halves {
        words_ok,
        words_reason,
        render_ok: made.ok,
        tag_ok: made.tag_ok,
        stopped: made.stopped,
        seconds: made.seconds,
        size: made.size,
    };
    ending_for(file, &halves)
}

pub(crate) fn container_name(c: Container) -> &'static str {
    match c {
        Container::Mp4 => "mp4",
        Container::Mkv => "mkv",
        Container::Webm => "webm",
    }
}

pub(crate) fn codec_name(c: Codec) -> &'static str {
    match c {
        Codec::H264 => "h264",
        Codec::H265 => "h265",
        Codec::Vp9 => "vp9",
    }
}
