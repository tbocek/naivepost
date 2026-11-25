//! §07-narrate#1-screen: what the Narrate page shows and what a press would do, with no gtk.

use crate::cut::Seg;
use crate::narration::Entry;
use crate::{cut_hear, preview, tools};

/// The full-width ＋ (U+FF0B) draws as a missing-glyph box outside CJK fonts, so the named icon.
pub const ADD_LINE_ICON: &str = "list-add";

/// `-symbolic` on purpose: the bare `list-remove` resolves to nothing in the shipped Adwaita theme.
pub const TAKE_REMOVE_ICON: &str = "list-remove-symbolic";

pub const BACK_SECONDS: f64 = 3.0;

pub const AUDITION_LEAD_SECONDS: f64 = 3.0;

pub const TAKE_LABEL_MIN_PX: f64 = 34.0;

/// P.eng.takeMinSeconds: shorter is a breath, not a voice to clone.
pub const TAKE_MIN_SECONDS: f64 = 0.4;

pub const PITCH_MIN_SEMITONES: f64 = -6.0;

pub const PITCH_MAX_SEMITONES: f64 = 6.0;

pub const PITCH_STEP: f64 = 0.5;

pub const PITCH_APPLY_MS: u64 = 400;

/// Clamped rather than refused: a stored value outside the limits still means "shift it that way".
pub fn clamp_pitch(semitones: f64) -> f64 {
    semitones.clamp(PITCH_MIN_SEMITONES, PITCH_MAX_SEMITONES)
}

pub fn pitch_readout(semitones: f64) -> String {
    format!("{:.1}", clamp_pitch(semitones))
}

pub const BAND_RULER_PX: f64 = 12.0;

pub const BAND_LANE_PX: f64 = 56.0;

pub const BAND_MAX_PPS: f64 = 200.0;

/// Under this a press-release is a click on the red bar.
pub const CLICK_SLOP_PX: f64 = 3.0;

pub const TICK_MS: u64 = crate::preview::TICK_MS;

/// One seek per gesture, as every seek reloads the cut's file.
pub const SEEK_DEBOUNCE_MS: u64 = 120;

pub fn take_label(seconds: f64) -> String {
    format!("{:.1}s", seconds)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TakePress {
    SetBar,
    Select { from: f64, to: f64 },
}

/// Left to right whichever way the pointer went; `start` is the view's offset in px, not seconds.
pub fn take_press(pressed_x: f64, released_x: f64, start: f64) -> TakePress {
    let travel = (released_x - pressed_x).abs();
    if travel <= CLICK_SLOP_PX {
        return TakePress::SetBar;
    }
    let (near, far) = if released_x > pressed_x {
        (pressed_x, released_x)
    } else {
        (released_x, pressed_x)
    };
    TakePress::Select {
        from: crate::narrate_band::x_to_second(near, start, 1.0),
        to: crate::narrate_band::x_to_second(far, start, 1.0),
    }
}

pub fn can_make_take(selection: (f64, f64)) -> bool {
    selection.1 - selection.0 >= TAKE_MIN_SECONDS
}

pub fn take_too_short(seconds: f64) -> String {
    format!(
        "that is {seconds:.1} s \u{2014} a take has to be at least {:.1} s",
        TAKE_MIN_SECONDS
    )
}

/// Sorted, takes under [`TAKE_MIN_SECONDS`] dropped, touching or overlapping takes merged.
fn clean(mut takes: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    takes.retain(|(from, to)| to - from >= TAKE_MIN_SECONDS);
    takes.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut merged: Vec<(f64, f64)> = Vec::with_capacity(takes.len());
    for (from, to) in takes {
        match merged.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => merged.push((from, to)),
        }
    }
    merged
}

pub fn add_takes(existing: &[(f64, f64)], span: (f64, f64)) -> Vec<(f64, f64)> {
    let mut takes = existing.to_vec();
    if can_make_take(span) {
        takes.push(span);
    }
    clean(takes)
}

pub fn remove_takes(existing: &[(f64, f64)], span: (f64, f64)) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::with_capacity(existing.len() * 2);
    for (from, to) in existing {
        if *to <= span.0 || *from >= span.1 {
            out.push((*from, *to));
            continue;
        }
        if span.0 > *from {
            out.push((*from, span.0));
        }
        if span.1 < *to {
            out.push((span.1, *to));
        }
    }
    clean(out)
}

pub fn band_status(takes: &[(f64, f64)]) -> &'static str {
    if takes.is_empty() {
        "With no takes the seconds are chosen for you."
    } else {
        ""
    }
}

pub const CAPTIONS: &str = "captions";

#[derive(Debug, Clone, PartialEq)]
pub struct VoiceOption {
    pub id: String,
    pub label: String,
}

/// §1: `No audio — captions only`, Narrator 1 always and 2..4 when Prepare tagged one, then the voices folder's wavs.
pub fn voice_options(narrators: usize, files: &[&str]) -> Vec<VoiceOption> {
    let mut options = vec![VoiceOption {
        id: CAPTIONS.to_string(),
        label: "No audio \u{2014} captions only".to_string(),
    }];
    for slot in 1..=narrators {
        options.push(VoiceOption {
            // Slot 1 is `own` (frozen): the id every take of the project's own voice is keyed without.
            id: if slot == 1 {
                crate::narrate_data::OWN_VOICE.to_string()
            } else {
                format!("narrator{slot}")
            },
            label: format!("Narrator {slot} \u{2014} everything they say in the cut"),
        });
    }
    options.extend(files.iter().map(|name| VoiceOption {
        id: (*name).to_string(),
        label: (*name).to_string(),
    }));
    options
}

pub fn sample_tip() -> String {
    "Who speaks the narration. Every line is spoken by cloning the selected recording; switching voices keeps \
     what you already synthesized"
        .to_string()
}

pub fn no_lines_note() -> &'static str {
    "no narration lines yet \u{2014} \u{ff0b} puts one at the playhead"
}

pub fn pitch_tip() -> String {
    "Shift the reference recording before it is cloned \u{2014} a different speaker, not the same one transposed"
        .to_string()
}

pub fn add_file_tip() -> String {
    "Copy one recording into the voices folder and use it".to_string()
}

pub const DEFAULT_SAMPLE: &str =
    "This is the voice the narration will be spoken in. It should stay clear and \
                                  easy to follow for a couple of minutes.";

pub fn clock_line(session: f64, cut_at: f64, length: f64) -> String {
    format!(
        "{} \u{b7} {}/{}",
        tools::mm_ss(session),
        tools::mm_ss(cut_at),
        tools::mm_ss(length)
    )
}

/// §1: write-only, the time field owns the number, so `@N` is dropped though [`parse_box`] reads it.
pub fn write_box(entry: &Entry) -> String {
    let tag = if !entry.pos.is_empty() {
        entry.pos.clone()
    } else {
        entry.emotion.clone()
    };
    if entry.text.is_empty() {
        return String::new();
    }
    if tag.is_empty() {
        return entry.text.clone();
    }
    format!("[{tag}] {}", entry.text)
}

/// §1/§5: an `@N` tag moves the line, never into the clip's last second. Answers the placement inside the clip and
/// whether the tag's second could not be kept; `at` is kept on a refused move.
pub fn tag_moves_line(clip_s: f64, clip_e: f64, requested: f64, at: f64) -> (f64, bool) {
    let last = (clip_e - 1.0).max(clip_s);
    if !(clip_s..=last).contains(&requested) {
        return (at, true);
    }
    (requested - clip_s, false)
}

pub fn row_tooltip() -> String {
    format!(
        "[emotion] words \u{2014} the emotion is sent to the voice as the delivery and never spoken; the field on \
         the left is when the line starts. A plain tag is read by a judge (\"angry\", \"surprised, happy\"); add \
         weights to skip it and set the mix exactly (\"[angry=1]\", \"[happy=0.8, surprised=0.4]\"). The eight it \
         mixes: {}. A tag may end in @N, the second the line starts; [top|center|bottom] words is a caption the \
         viewer reads and the voice never speaks.",
        EMOTIONS.join(", ")
    )
}

pub const EMOTIONS: [&str; 8] = [
    "happy",
    "angry",
    "sad",
    "afraid",
    "disgusted",
    "melancholic",
    "surprised",
    "calm",
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RowStatus {
    Silent,
    Caption,
    Estimated(f64),
    Known(f64),
}

/// §1: `speech` is the take's own length when `wav_exists`, else the page's estimate (§F4.3); a caption answers first.
pub fn status(entry: &Entry, wav_exists: bool, speech: f64) -> RowStatus {
    let end = entry.s + entry.at + speech.max(0.0);
    if entry.text.is_empty() {
        return RowStatus::Silent;
    }
    if !entry.pos.is_empty() {
        return RowStatus::Caption;
    }
    if wav_exists {
        RowStatus::Known(end)
    } else {
        RowStatus::Estimated(end)
    }
}

pub fn status_line(status: RowStatus) -> String {
    match status {
        RowStatus::Silent => "(no line \u{2014} this clip plays on its own audio)".to_string(),
        RowStatus::Caption => "(caption \u{2014} the viewer reads it; never spoken)".to_string(),
        RowStatus::Known(end) => format!("\u{2013} {}", preview::clock(Some(end))),
        RowStatus::Estimated(end) => format!("\u{2013} {} (~)", preview::clock(Some(end))),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fit {
    Fits,
    Tight {
        speech: f64,
        before: f64,
        next_line: bool,
    },
    Overruns {
        past: f64,
        sped_up: bool,
    },
}

pub fn fit_warning(fit: Fit) -> Option<String> {
    match fit {
        Fit::Fits => None,
        Fit::Tight {
            speech,
            before,
            next_line,
        } => {
            let edge = if next_line {
                "the next line"
            } else {
                "the clip ends"
            };
            Some(format!(
                "\u{26a0} ~{speech:.0} s of speech, {before:.0} s before {edge}"
            ))
        }
        Fit::Overruns { past, sped_up } => {
            let remedy = if sped_up {
                "moved earlier and sped up"
            } else {
                "moved earlier"
            };
            Some(format!(
                "\u{26a0} this clip's lines run {past:.0} s past it \u{2014} the render will have them {remedy}"
            ))
        }
    }
}

pub fn row_is_red(fit: Fit) -> bool {
    fit_warning(fit).is_some()
}

/// §F4.3: an estimate's rate is clamped so a wild measurement cannot make a line look free or endless.
pub const CHAR_RATE_MIN: f64 = 8.0;
pub const CHAR_RATE_MAX: f64 = 28.0;

pub fn char_rate_clamped(rate: f64) -> f64 {
    if !rate.is_finite() || rate <= 0.0 {
        return SPEECH_CHARS_PER_SECOND;
    }
    rate.clamp(CHAR_RATE_MIN, CHAR_RATE_MAX)
}

/// §F4.3: characters over the take's seconds, clamped; `None` with nothing to measure (no take, caption, no audio).
pub fn measured_char_rate(chars: usize, wav_seconds: f64) -> Option<f64> {
    if chars == 0 || !wav_seconds.is_finite() || wav_seconds <= 0.0 {
        return None;
    }
    Some(char_rate_clamped(chars as f64 / wav_seconds))
}

/// §F4.3, page only: a line with no take is estimated so the row can warn; the render gives it length 0.0.
pub fn page_speech_seconds(chars: usize, rate: f64) -> f64 {
    chars as f64 / char_rate_clamped(rate)
}

/// F4.3 for the row: the same ladder the render runs ([`crate::produce_render::fit`]), so a row cannot promise a
/// remedy the render would not apply; the rung that fired is read off the ladder's log.
pub fn mirror_fit(clip_len: f64, lines: &[(usize, f64, f64)]) -> Fit {
    if lines.is_empty() {
        return Fit::Fits;
    }
    let (placed, logs) = crate::produce_render::fit(lines, clip_len);
    let sped_up = logs.iter().any(|line| line.contains("sped up"));
    let slid = logs
        .iter()
        .any(|line| line.contains("moved") && line.contains("earlier"));
    if sped_up || slid {
        return Fit::Overruns {
            past: overrun_after(placed.iter(), clip_len).max(0.0),
            sped_up,
        };
    }
    drop(placed);
    let speech: f64 = lines.iter().map(|(_, _, speak)| speak).sum();
    // Packed starts, as the render measures; `at + speech` would disagree about where the last word finishes.
    let packed = crate::produce_render::packed(lines);
    let end = crate::produce_render::run_end(&packed);
    let slack = clip_len - (end + SPEECH_TAIL_SECONDS);
    if slack < 0.0 {
        // Tight for one of two reasons §1 words differently: the clip ends first, or a line was pushed off its place.
        let pushed = packed
            .iter()
            .zip(lines.iter())
            .any(|(landed, (_, at, _))| landed.at > *at + 1e-9);
        return Fit::Tight {
            speech,
            before: clip_len - end,
            next_line: pushed,
        };
    }
    Fit::Fits
}

/// F4.3 through the speeds: `seg` split where its speed effects change the rate, as the render splits it, each
/// piece's lines fitted at its rate. The worst answer stands: an overrun anywhere, else the first tight piece.
pub fn fit_through_speeds(
    seg: &crate::cut::Seg,
    fx: &[crate::cut::Fx],
    lines: &[(usize, f64, f64)],
) -> Fit {
    let pieces = crate::cut_speed_split::sped_segs(std::slice::from_ref(seg), fx);
    if pieces.len() <= 1
        && pieces
            .first()
            .is_none_or(|piece| piece.rate <= 0.0 || piece.rate == 1.0)
    {
        return mirror_fit(crate::narrate_pass::on_screen(seg).max(0.0), lines);
    }
    let mut worst = Fit::Fits;
    for (index, piece) in pieces.iter().enumerate() {
        let last = index + 1 == pieces.len();
        let mine: Vec<(usize, f64, f64)> = lines
            .iter()
            .filter(|(_, at, _)| {
                let second = seg.s + at;
                piece.s <= second && (second < piece.e || last)
            })
            .map(|(entry, at, speech)| {
                (
                    *entry,
                    crate::narration::output_seconds(seg.s + at - piece.s, piece.rate),
                    *speech,
                )
            })
            .collect();
        if mine.is_empty() {
            continue;
        }
        match mirror_fit(crate::narrate_pass::on_screen(piece).max(0.0), &mine) {
            over @ Fit::Overruns { .. } => return over,
            Fit::Fits => {}
            tight => {
                if worst == Fit::Fits {
                    worst = tight;
                }
            }
        }
    }
    worst
}

fn overrun_after<'a>(
    placed: impl Iterator<Item = &'a crate::produce_render::Placed>,
    clip_len: f64,
) -> f64 {
    placed
        .map(|line| line.at + line.speech / line.tempo.max(1.0))
        .fold(0.0_f64, f64::max)
        + SPEECH_TAIL_SECONDS
        - clip_len
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Audition {
    Pause,
    OwnAudio { silent: bool },
    Caption { bare: bool },
    Busy,
    Speak { from: f64 },
}

/// §1: where a row's ▶ may start its lead-in: the clip's own start, or the line before it in the same clip if that
/// speaks later, so the preview never begins in another clip or over another line.
pub fn audition_floor(entries: &[crate::narration::Entry], entry: &crate::narration::Entry) -> f64 {
    entries
        .iter()
        .filter(|other| other.s == entry.s)
        .map(|other| other.s + other.at)
        .filter(|other| *other < entry.s + entry.at)
        .fold(entry.s, f64::max)
}

pub fn audition(
    row_live: bool,
    blank: bool,
    caption: bool,
    busy: bool,
    line_no: usize,
    prev_speaks_at: f64,
    at: f64,
) -> (Audition, Option<String>) {
    if row_live {
        return (Audition::Pause, None);
    }
    // §1's order puts a synthesis in flight ahead of the other refusals.
    if busy {
        return (
            Audition::Busy,
            Some(format!(
                "still speaking line {line_no} for the first time \u{2014} \u{23f9} gives up on it"
            )),
        );
    }
    if blank {
        return (
            Audition::OwnAudio { silent: false },
            Some(format!(
                "clip {line_no} has no line \u{2014} playing it on its own audio"
            )),
        );
    }
    if caption {
        return (
            Audition::Caption { bare: false },
            Some(format!(
                "line {line_no} is a caption \u{2014} read, never spoken; playing its moment"
            )),
        );
    }
    (
        Audition::Speak {
            from: (at - AUDITION_LEAD_SECONDS).max(prev_speaks_at),
        },
        None,
    )
}

/// With no recording covering the clip there is no game sound either, so the sentence extends (inventory C.4).
pub fn audition_without_recording(case: Audition, line_no: usize) -> (Audition, Option<String>) {
    match case {
        Audition::OwnAudio { .. } => (
            Audition::OwnAudio { silent: true },
            Some(format!(
                "clip {line_no} has no line \u{2014} playing it on its own audio \u{2026}and no recording covers it"
            )),
        ),
        Audition::Caption { .. } => (
            Audition::Caption { bare: true },
            Some(format!(
                "line {line_no} is a caption \u{2014} read, never spoken; playing its moment \u{2026}and no \
                 recording covers its clip"
            )),
        ),
        other => (other, None),
    }
}

pub fn spoken_alone(entry_no: usize) -> String {
    format!("entry {entry_no} \u{2014} no recording covers this clip, so the line plays on its own")
}

pub const ADD_NEAR_SECONDS: f64 = 1.0;

pub const SPEECH_CHARS_PER_SECOND: f64 = 15.0;

/// §C.2: the silence after the last word, so "speaking until mm:ss" names the end, not the last consonant.
pub const SPEECH_TAIL_SECONDS: f64 = 0.2;

fn same_clip(clip: &Seg, entry: &Entry) -> bool {
    clip.s == entry.s && clip.e == entry.e
}

fn clip_at(clips: &[Seg], at: f64) -> Option<&Seg> {
    clips.iter().find(|seg| seg.s <= at && at < seg.e)
}

fn estimated_speech(entry: &Entry) -> f64 {
    if entry.text.is_empty() || !entry.pos.is_empty() {
        return 0.0;
    }
    entry.text.chars().count() as f64 / SPEECH_CHARS_PER_SECOND + SPEECH_TAIL_SECONDS
}

fn speech_end(entry: &Entry) -> f64 {
    entry.s + entry.at + estimated_speech(entry)
}

fn speaking_at<'a>(clip: &Seg, entries: &'a [Entry], at: f64) -> Option<&'a Entry> {
    entries.iter().find(|entry| {
        same_clip(clip, entry)
            && !entry.text.is_empty()
            && entry.pos.is_empty()
            && at >= entry.s + entry.at
            && at < line_end(entries, entry)
    })
}

/// Its own spoken length, cut short by the next line's start (windows never overlap, §5).
fn line_end(entries: &[Entry], entry: &Entry) -> f64 {
    let started = entry.s + entry.at;
    let mut end = speech_end(entry);
    // The minimum over the later lines, since a hand-edited file need not be sorted.
    for other in entries.iter().filter(|other| {
        other.s == entry.s
            && other.e == entry.e
            && other.s + other.at > started
            && !other.text.is_empty()
    }) {
        end = end.min(other.s + other.at);
    }
    end
}

/// §1's transport ＋: refused with nothing to narrate, a line already here, or one still speaking (F4.7's order).
pub fn add_at_playhead(at: f64, segs: &[Seg], entries: &[Entry]) -> Result<f64, String> {
    let Some(clip) = clip_at(segs, at) else {
        return Err(
            "the playhead is between clips \u{2014} the cut has nothing to narrate here"
                .to_string(),
        );
    };
    if let Some(start) = near_line_start(at, entries) {
        return Err(format!(
            "a line already starts here \u{2014} edit it, or move the playhead (it is at {})",
            preview::clock(Some(start))
        ));
    }
    // F4.7 asks this of every line on the clip, not only the last; the refusal names the second to add after.
    let speaking = speaking_at(clip, entries, at);
    if let Some(speaking) = speaking {
        return Err(format!(
            "a line is speaking here until {} \u{2014} add after it",
            preview::clock(Some(line_end(entries, speaking)))
        ));
    }
    Ok(at.clamp(clip.s, (clip.e - 1.0).max(clip.s)))
}

pub fn near_line_start(at: f64, entries: &[Entry]) -> Option<f64> {
    entries
        .iter()
        .enumerate()
        .filter(|(index, entry)| {
            crate::narrate_edit::silent_marker_on(entry.s, entries) != Some(*index)
        })
        .find(|(_, entry)| (entry.s + entry.at - at).abs() < ADD_NEAR_SECONDS)
        .map(|(_, entry)| entry.s + entry.at)
}

pub fn remove_line(clip_has_other_line: bool, clip_s: f64) -> String {
    if clip_has_other_line {
        return "line removed".to_string();
    }
    format!(
        "line removed \u{2014} the clip at {} plays its own audio",
        cut_hear::scene_clock(clip_s)
    )
}

pub fn re_roll_refusal(clip_no: usize, has_line: bool) -> Option<String> {
    (!has_line).then(|| format!("clip {clip_no} has no line to re-roll"))
}

pub fn time_field(shown: f64) -> String {
    preview::clock(Some(shown))
}

pub fn time_refused(requested: f64, clip_s: f64, clip_e: f64, at: f64) -> String {
    format!(
        "{} is outside the cut \u{2014} this line stays in its clip ({}\u{2013}{}), at {}",
        tools::mm_ss(requested),
        tools::mm_ss(clip_s),
        tools::mm_ss(clip_e),
        preview::clock(Some(at))
    )
}

/// §1 Inputs row; unwritten = no entry and not deliberately silent, off the cut = on video the cut no longer has.
pub fn inputs_readout(
    clips: usize,
    length: f64,
    unwritten: usize,
    off_cut: usize,
    has_timeline: bool,
    has_cut: bool,
) -> String {
    if !has_cut {
        return "no cut yet \u{2014} build one on the Cut step".to_string();
    }
    let mut line = format!("{} clip(s) \u{b7} {}", clips, tools::mm_ss(length));
    if unwritten > 0 || off_cut > 0 {
        line.push_str(&format!(
            " \u{b7} \u{26a0} {unwritten} clip(s) unwritten, {off_cut} line(s) off the cut"
        ));
    }
    if !has_timeline {
        line.push_str(" \u{b7} no timeline");
    }
    line
}

pub fn outputs_readout() -> &'static str {
    "narrate/ \u{2014} narration.json, the voice reference and the synthesis cache"
}

/// §1 **8** ▶: the takes from `at` on, the one it stands inside trimmed to begin there; with none after it, the
/// recording from `at` to its end (`false`: not takes). Nothing when `at` is at or past the end.
pub fn take_queue(takes: &[(f64, f64)], at: f64, duration: f64) -> (Vec<(f64, f64)>, bool) {
    let queued: Vec<(f64, f64)> = takes
        .iter()
        .filter(|(_, end)| *end > at)
        .map(|(start, end)| (start.max(at), *end))
        .collect();
    if !queued.is_empty() {
        return (queued, true);
    }
    if at < 0.0 || at >= duration {
        return (Vec::new(), false);
    }
    (vec![(at, duration)], false)
}
