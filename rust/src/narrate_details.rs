//! §07-narrate#6: the page's messages and the small rules behind them, as plain functions.

use crate::tools::mm_ss;

/// P.machine.refWantSeconds: what the automatic reference pick aims for and [`commit_status`] judges against.
pub const REFERENCE_WANTED_SECONDS: f64 = 14.0;

pub const NO_CUT_LINE: &str = "no cut yet \u{2014} build one on the Cut step";

pub fn stale_mark(unwritten_clips: usize, lines_off_cut: usize) -> String {
    let mut parts: Vec<String> = Vec::new();
    if unwritten_clips > 0 {
        parts.push(format!("{} unwritten", plural(unwritten_clips, "clip")));
    }
    if lines_off_cut > 0 {
        parts.push(format!("{} off the cut", plural(lines_off_cut, "line")));
    }
    parts.join(", ")
}

pub fn timeline_line(lines: usize) -> Option<String> {
    if lines == 0 {
        return None;
    }
    let window = crate::narrate_pass::CONTEXT_SECONDS;
    Some(format!(
        "prepare/transcript/session.tsv — {lines} lines; the ones falling inside a clip (±{window:.0} s) go with that clip"
    ))
}

/// Named in the tooltip alone: the picker beside it already says which voice.
pub fn voice_line(voice: &str, pitch_semitones: f64) -> String {
    format!("Spoken by {voice} at {pitch_semitones:+.1} semitones (narrate/voice_ref.wav)")
}

pub fn cut_detail(clips: usize, seconds: f64) -> String {
    format!(
        "cut/cut.json \u{2014} {clips} clips, {} of video to write for",
        mm_ss(seconds)
    )
}

/// In §6's order: cut file, staleness and its fix, transcript with its window, session context verbatim, voice.
pub fn inputs_tooltip(
    clips: usize,
    seconds: f64,
    stale_why: &str,
    transcript_lines: usize,
    session_context: &str,
    voice: Option<(&str, f64)>,
) -> String {
    let mut rows: Vec<String> = Vec::new();
    if clips > 0 {
        rows.push(cut_detail(clips, seconds));
    }
    if !stale_why.is_empty() {
        rows.push(format!(
            "\u{26a0} {stale_why} \u{2014} \u{25b6} writes the narration again"
        ));
    }
    if let Some(row) = timeline_line(transcript_lines) {
        rows.push(row);
    }
    if !session_context.is_empty() {
        rows.push(format!(
            "Session context (Describe), sent with the narration:\n{session_context}"
        ));
    }
    if let Some((name, pitch)) = voice {
        rows.push(voice_line(name, pitch));
    }
    rows.join("\n\n")
}

/// §6 [F4.1]: a continuation line (four leading spaces), written only once a valid narration came back.
pub fn previous_kept_log(path: &str) -> String {
    format!("    the narration it replaced is kept at {path}")
}

/// Naming the kept file keeps a fallback start from looking like a fresh session.
pub fn previous_fallback_log(path: &std::path::Path) -> String {
    format!(
        "    narration.json could not be read -- starting from the kept copy at {}",
        path.display()
    )
}

pub fn re_roll_captions_refusal() -> &'static str {
    "no audio is chosen \u{2014} a caption has no take to re-roll"
}

/// `line` counts from 0; the status says the number the listener hears.
pub fn new_take_status(line: usize) -> String {
    format!("line {}: new take, speaking it", line + 1)
}

pub fn pick_a_voice_refusal() -> &'static str {
    "pick a voice first"
}

pub fn no_voice_to_sample_refusal() -> &'static str {
    "no audio is chosen \u{2014} there is no voice to sample"
}

pub fn empty_sample_refusal() -> &'static str {
    "type a sample sentence to hear the voice"
}

pub fn speaking_line_status(line_no: usize) -> String {
    format!("speaking line {line_no}\u{2026} \u{23f9} gives up on it")
}

pub fn busy_sample_status() -> &'static str {
    "still synthesizing the last sample\u{2026}"
}

pub fn sample_status() -> &'static str {
    "synthesizing the sample\u{2026}"
}

pub fn sample_playing_status() -> &'static str {
    "sample playing"
}

pub fn sample_paused_status() -> &'static str {
    "sample paused \u{2014} \u{25b6} resumes, \u{23f9} starts over"
}

pub fn sample_stopped_status() -> &'static str {
    "sample stopped"
}

/// §6: logged before anything can go wrong; `take` is the row's re-roll count, `None` for a first take.
pub fn sample_log(voice: &str, pitch_semitones: f64, take: Option<usize>, text: &str) -> String {
    let take = take.map_or(String::new(), |roll| format!(" take {}", roll + 1));
    format!(">>> sample{take}: {voice} at {pitch_semitones:+.1} semitones \u{2014} \"{text}\"")
}

/// `spoken_in` is how long synthesis took, `None` for a cached one.
pub fn sample_file_log(file: &str, bytes: u64, spoken_in: Option<&str>) -> String {
    let spoken = spoken_in.map_or("spoken earlier".to_string(), |took| {
        format!("spoken in {took}")
    });
    format!("    sample: {file} ({} kB, {spoken})", bytes / 1024)
}

/// §6: a header and no audio plays silence while the player reports playing, so the log says how few bytes came.
pub fn sample_too_small_log(file: &str, bytes: u64) -> String {
    format!("!!! sample: {file} is {bytes} bytes \u{2014} no audio came back")
}

/// `hand_picked` 0 means the automatic wording, whose tail is the word count.
pub fn reference_build_log(seconds: f64, words: usize, hand_picked: usize, base: &str) -> String {
    let how = if hand_picked > 0 {
        format!("{hand_picked} hand-picked take(s)")
    } else {
        format!("{words} words")
    };
    format!(">>> voice reference built: {seconds:.1} s, {how} from {base}")
}

pub fn reference_convert_log(name: &str) -> String {
    format!("{name} is not mono PCM \u{2014} converting it with ffmpeg")
}

/// §6 (`"Add file…"`): never overwrites; an index from `-2` only when taken, since the file name is the voice id.
pub fn added_file_name(base_stem: &str, taken: &[String]) -> String {
    if !taken.iter().any(|t| t == base_stem) {
        return base_stem.to_string();
    }
    let mut n = 2;
    loop {
        let candidate = format!("{base_stem}-{n}");
        if !taken.iter().any(|t| t == &candidate) {
            return candidate;
        }
        n += 1;
    }
}

pub fn take_add_hint() -> &'static str {
    "drag across the wave first \u{2014} \u{ff0b} makes the selection a take"
}

pub fn take_remove_hint() -> &'static str {
    "drag across the takes you want gone \u{2014} \u{ff0d} removes those seconds"
}

pub fn nothing_picked() -> &'static str {
    "nothing is picked in those seconds"
}

pub fn no_takes_left() -> &'static str {
    "no takes left \u{2014} the seconds are chosen for you again on the next line spoken"
}

pub fn takes_played() -> &'static str {
    "takes played"
}

pub fn takes_stopped() -> &'static str {
    "stopped playing the takes"
}

pub fn playing_takes(take_count: usize, total_seconds: f64, from_seconds: f64) -> String {
    if take_count == 0 {
        return format!(
            "playing the recording from {} \u{2014} nothing is picked after it",
            mm_ss(from_seconds)
        );
    }
    format!(
        "playing {take_count} take(s), {:.1} s from {}",
        total_seconds,
        mm_ss(from_seconds)
    )
}

/// `what` is the takes or their recording; the total is judged against `wanted` ([`REFERENCE_WANTED_SECONDS`]).
pub fn commit_status(what: &str, picked: usize, seconds: f64, wanted: f64) -> String {
    format!(
        "{what} \u{2014} {picked} take(s), {seconds:.1} s of reference ({wanted:.0} s is plenty). \
         Re-cut on the next line spoken."
    )
}

fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        format!("{n} {word}")
    } else {
        format!("{n} {word}s")
    }
}
