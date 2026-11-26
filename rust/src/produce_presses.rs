//! F5.7 Page runs — the seven presses of §08's Produce page as **pure walks with injected legs**.

use crate::produce_runs as runs;
use crate::produce_upload::{self as upload};

pub type WordsOf = Box<dyn Fn(&str) -> Vec<String>>;
/// §F5.7's "clears `own`"; may refuse.
pub type ClearOwn = Box<dyn Fn() -> Result<(), String>>;
pub type RunArgv = Box<dyn Fn(&[String]) -> Result<(), String>>;
pub type CopyOut = Box<dyn Fn(&str) -> Result<(), String>>;
pub type JpegLadder = dyn Fn(&str) -> Vec<u64>;

pub struct Legs {
    pub has_cut: Box<dyn Fn() -> bool>,
    pub has_video: Box<dyn Fn() -> bool>,
    pub has_picture: Box<dyn Fn() -> bool>,
    /// A copy taken mid-render is a short video that looks done.
    pub rendering: Box<dyn Fn() -> bool>,
    pub words_of: WordsOf,
    pub print: Box<upload::PrintWords>,
    pub encode: RunArgv,
    pub copy: CopyOut,
    pub jpeg_sizes: Box<JpegLadder>,
    /// Decides "stopped" vs "failed — see log".
    pub was_stopped: Box<dyn Fn() -> bool>,
    pub clear_own: ClearOwn,
    pub count_prints: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outcome {
    pub calls: Vec<String>,
    /// A redraw is exactly 1; a re-word, a set-from-image, an export and a transcode are 0.
    pub sd_calls: usize,
    pub llm_calls: usize,
    pub prints: u32,
    pub status: String,
    /// A refusal is not an error unless it came from a leg.
    pub error: Option<String>,
    pub refused: bool,
}

impl Outcome {
    fn refusal(sentence: &str) -> Self {
        Outcome {
            status: sentence.to_string(),
            refused: true,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Redrawn {
    /// One sd.cpp call drew the picture, and `own` is cleared.
    Drawn,
    Taken,
}

/// ↻ over the thumbnail: one LLM call names a frame or an instruction; only an instruction goes to sd.cpp.
pub fn press_redraw_thumbnail(
    legs: &Legs,
    draw: impl FnOnce() -> Result<Redrawn, String>,
    mut log: impl FnMut(&str),
) -> Outcome {
    let mut out = Outcome::default();
    if !(legs.has_cut)() {
        return Outcome::refusal(runs::REDRAW_NO_CUT);
    }
    log(runs::DRAW_AGAIN_LOG);
    out.llm_calls = 1;
    let redrawn = match draw() {
        Ok(redrawn) => redrawn,
        Err(why) => return fail(out, "the thumbnail", &why, legs),
    };
    if redrawn == Redrawn::Taken {
        out.calls.push("take".to_string());
        out.status = runs::ending("the thumbnail", runs::REDRAW_TAKEN, true, false);
        return out;
    }
    out.sd_calls = 1;
    out.calls.push("draw".to_string());
    if let Err(why) = (legs.clear_own)() {
        return fail(out, "the thumbnail", &why, legs);
    }
    out.calls.push("clear-own".to_string());
    out.status = runs::ending("the thumbnail", runs::REDRAW_DONE, true, false);
    out
}

pub fn press_reword(
    legs: &Legs,
    words: impl FnOnce() -> Result<(), String>,
    mut log: impl FnMut(&str),
) -> Outcome {
    let mut out = Outcome::default();
    if !(legs.has_cut)() {
        return Outcome::refusal(runs::REWORD_NO_CUT);
    }
    log(runs::REWORD_LOG);
    out.llm_calls = 1;
    if let Err(why) = words() {
        return fail(out, "the text", &why, legs);
    }
    out.calls.push("model".to_string());
    out.status = runs::ending("the text", runs::REWORD_DONE, true, false);
    out
}

pub fn press_set_thumbnail(file: &str, legs: &Legs, mut log: impl FnMut(&str)) -> Outcome {
    let mut out = Outcome::default();
    if !(legs.has_cut)() {
        // The crop is to the video's shape: with no cut there is no shape to crop to.
        return Outcome::refusal(runs::REDRAW_NO_CUT);
    }
    if let Err(why) = print_words(legs, &mut out) {
        return fail(out, "the thumbnail", &why, legs);
    }
    let status = runs::taken_log(file);
    log(&status);
    out.status = status;
    out
}

pub fn press_export(path: &str, legs: &Legs) -> Outcome {
    if !(legs.has_picture)() {
        return Outcome::refusal(runs::EXPORT_NO_PICTURE);
    }
    let sizes = (legs.jpeg_sizes)(path);
    // No rung answered: every encode failed, the same "nothing to export" as no picture.
    let Some(rung) = runs::jpeg_rung(&sizes).filter(|_| !sizes.is_empty()) else {
        return Outcome::refusal(runs::EXPORT_NO_PICTURE);
    };
    let measured = match std::fs::metadata(path) {
        Ok(meta) => meta.len(),
        Err(why) => {
            let mut refused = Outcome::refusal(runs::EXPORT_NO_PICTURE);
            refused.error = Some(format!("{path}: {why}"));
            return refused;
        }
    };
    // §F5.7 keeps the last attempt "even if it still doesn't fit"; `jpeg_target`'s reason is the `!!!` line.
    let overshoot = runs::jpeg_target(measured).err();
    Outcome {
        calls: vec![format!("export-rung{}", runs::JPEG_QUALITIES[rung])],
        status: runs::exported_log(path, measured),
        error: overshoot,
        ..Default::default()
    }
}

pub fn press_save_video(file: &str, bytes: u64, legs: &Legs, mut log: impl FnMut(&str)) -> Outcome {
    let mut out = Outcome::default();
    if !(legs.has_video)() {
        return Outcome::refusal(runs::SAVE_NO_VIDEO);
    }
    // A render in flight means the source is still being written: refuse rather than copy a half file out.
    if let Err(reason) = runs::copy_plan(file, file, (legs.rendering)(), bytes) {
        let mut refused = Outcome::refusal(&reason);
        refused.error = Some(reason);
        return refused;
    }
    log(&runs::saving_log(file));
    if let Err(why) = (legs.copy)(file) {
        return fail(out, "the copy", &why, legs);
    }
    out.calls.push("copy".to_string());
    out.status = runs::saved_log(file, bytes);
    out
}

pub fn press_transcode(
    source: &str,
    out_path: &str,
    settings: &crate::project::Produce,
    legs: &Legs,
    mut log: impl FnMut(&str),
) -> Outcome {
    let mut out = Outcome::default();
    if !std::path::Path::new(source).is_file() {
        return Outcome::refusal(runs::TRANSCODE_NO_VIDEO);
    }
    // ffmpeg refuses to write onto its own input: encode to a sibling and replace only on success.
    let in_place = source == out_path;
    let written = if in_place {
        runs::transcode_scratch(out_path)
    } else {
        out_path.to_string()
    };
    let args = runs::transcode_args(source, &written, settings);
    if let Err(reason) = runs::transcode_plan(source, &args, (legs.rendering)()) {
        let mut refused = Outcome::refusal(&reason);
        refused.error = Some(reason);
        return refused;
    }
    log(&runs::transcode_started(source, settings));
    if let Err(why) = (legs.encode)(&args) {
        if in_place {
            let _ = std::fs::remove_file(&written);
        }
        return fail(out, "the transcode", &why, legs);
    }
    if in_place {
        if let Err(why) = std::fs::rename(&written, out_path) {
            let _ = std::fs::remove_file(&written);
            return fail(
                out,
                "the transcode",
                &format!("{written} -> {out_path}: {why}"),
                legs,
            );
        }
    }
    out.calls.push("encode".to_string());
    let done = runs::transcode_finished(out_path);
    log(&done);
    out.status = done;
    out
}

fn print_words(legs: &Legs, out: &mut Outcome) -> Result<(), String> {
    for kind in upload::print_order() {
        let words = (legs.words_of)(kind);
        if words.is_empty() {
            continue;
        }
        if legs.count_prints {
            out.prints += 1;
        }
        (legs.print)(kind, &words)?;
        out.calls.push(format!("print-{kind}"));
    }
    Ok(())
}

fn fail(mut out: Outcome, what: &str, why: &str, legs: &Legs) -> Outcome {
    let stopped = (legs.was_stopped)();
    out.error = Some(why.to_string());
    out.status = runs::ending(what, "", false, stopped);
    out
}
