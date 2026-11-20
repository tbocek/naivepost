//! 04 F1.11 (new, 2026-11-15): a word the aligner squeezed is timed again before an edge is placed beside it.
//!
//! The aligner sometimes gives a word a sliver of the time its letters need and stretches its neighbour over the rest
//! (09-rest 27:57: "401" over 1.20 s, "heißt" over 0.08 s, the boundary 0.34 s late, and the cut kept "hei" of the
//! dropped word). Where such a word stands at a cut edge, a speech recognizer that times its own words
//! (Parakeet-TDT, served by audio.cpp, 25 European languages) is asked about the few seconds around it, and where it
//! hears the word start replaces the aligner's (the word before it ends there). Its word ends are not taken: it gives
//! a word the silence after it, and often the next word's onset. A word it does not hear at all is left as the
//! aligner placed it and said in the log: such a word is most often one the transcript has and the speaker never said.
//!
//! Measured 2026-11-15 on 09-rest's 57 squeezed words: the start Parakeet gives agrees within 50 ms whether it hears
//! ±2 s or ±3 s (36 of 38; the aligner asked again moved by up to 0.7 s with the window), and 27:57 lands on the hand
//! cut (2239.65 against 2239.66).

use crate::edges::{self, AlignedWord};
use crate::layout::Tree;
use crate::project::Project;
use crate::word_list::Word;

/// The model family asked: any served model of it will do, whatever its id.
pub const FAMILY: &str = "parakeet_tdt";
/// The languages that family is made for (its catalogue entry); in any other the words stay as aligned.
pub const LANGUAGES: [&str; 25] = [
    "bg", "cs", "da", "de", "el", "en", "es", "et", "fi", "fr", "hr", "hu", "it", "lt", "lv", "mt",
    "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sv", "uk",
];
/// The word in the Timing check box that turns the check off.
pub const OFF: &str = "none";

pub fn is_off(configured: &str) -> bool {
    configured.trim().eq_ignore_ascii_case(OFF)
}

/// Which served model the Timing check box names: the id typed when it is served for `asr`; empty, the first model
/// of [`FAMILY`]; `none`, nothing. `Err` with the sentence to log when a typed id is not served.
pub fn chosen(
    configured: &str,
    models: &[crate::services::AudioModel],
) -> Result<Option<String>, String> {
    let wanted = configured.trim();
    if is_off(wanted) {
        return Ok(None);
    }
    if !wanted.is_empty() {
        return match models.iter().any(|m| m.id == wanted && m.task == "asr") {
            true => Ok(Some(wanted.to_string())),
            false => Err(format!(
                "{wanted} is not served for asr -- squeezed words stay as the aligner placed them"
            )),
        };
    }
    Ok(models
        .iter()
        .find(|m| m.family == FAMILY && m.task == "asr")
        .map(|m| m.id.clone()))
}

/// The Settings row's answer to Test (03 §5): what the box would use, said the way the other model rows say it.
pub fn timing_verdict(
    configured: &str,
    models: &[crate::services::AudioModel],
) -> Result<String, String> {
    match chosen(configured, models)? {
        _ if is_off(configured) => Ok("no timing check -- a squeezed word at a cut edge stays as the aligner placed it".to_string()),
        Some(id) => Ok(format!("{id} is served for asr -- it times a squeezed word again at a cut edge")),
        None => Ok("no Parakeet-TDT model is served -- squeezed words stay as the aligner placed them (none is a success)".to_string()),
    }
}

/// How much sound either side of the word is heard: enough for the recognizer to know the words around it.
pub const REACH_SECONDS: f64 = 2.0;

/// Is the word at `index` squeezed: four letters or more, and less than [`edges::SQUEEZED_SHARE`] of the time they
/// take at the speaker's own pace around it ([`edges::pace`])?
pub fn squeezed(words: &[AlignedWord], index: usize) -> bool {
    let word = &words[index];
    let letters = crate::word_list::bare(&word.word).chars().count();
    letters >= edges::SQUEEZED_MIN_LETTERS
        && edges::pace(words, word.s)
            .is_some_and(|pace| word.e - word.s < edges::SQUEEZED_SHARE * pace * letters as f64)
}

/// The squeezed words that stand at a cut edge: kept beside a removed word, or removed beside a kept one.
pub fn at_edges(words: &[AlignedWord], kept: &[bool]) -> Vec<usize> {
    (0..words.len())
        .filter(|&index| {
            let keep = kept.get(index).copied().unwrap_or(true);
            let differs = |other: Option<usize>| {
                other
                    .and_then(|at| kept.get(at))
                    .is_some_and(|&k| k != keep)
            };
            differs(index.checked_sub(1)) || differs(Some(index + 1))
        })
        .filter(|&index| squeezed(words, index))
        .collect()
}

/// Where the recognizer heard `word`, nearest `near`, on the session clock: its own start and end when it heard the
/// word alone; only the end (or only the start) when it glued the word to the transcript's word before (or after)
/// it ("json401" for "JSON 401"), the other side left `None`. A heard word that merely ends like it is another word
/// ("herausfinden" for the repeated "finden" after it), not the word glued on.
pub fn heard_at(
    word: &str,
    before: &str,
    after: &str,
    heard: &[(String, f64, f64)],
    near: f64,
) -> Option<(Option<f64>, Option<f64>)> {
    let target = crate::word_list::bare(word);
    let (before, after) = (
        crate::word_list::bare(before),
        crate::word_list::bare(after),
    );
    if target.is_empty() {
        return None;
    }
    heard
        .iter()
        .filter_map(|(text, s, e)| {
            let text = crate::word_list::bare(text);
            if text == target {
                Some((*s, (Some(*s), Some(*e))))
            } else if !after.is_empty() && text == format!("{target}{after}") {
                Some((*s, (Some(*s), None)))
            } else if !before.is_empty() && text == format!("{before}{target}") {
                Some((*e, (None, Some(*e))))
            } else {
                None
            }
        })
        .min_by(|a, b| (a.0 - near).abs().total_cmp(&(b.0 - near).abs()))
        .map(|(_, found)| found)
}

/// Put a word's new times in, and keep its neighbours in the same recording from overlapping it: a neighbour that
/// ran into the word now stops (or starts) where the word does. Times keep their order.
pub fn apply(
    times: &mut [(f64, f64)],
    sources: &[String],
    index: usize,
    start: Option<f64>,
    end: Option<f64>,
) {
    let same = |other: usize| sources.get(other) == sources.get(index);
    if let Some(start) = start {
        times[index].0 = start.min(times[index].1);
        if index > 0 && same(index - 1) && times[index - 1].1 > start {
            times[index - 1].1 = start.max(times[index - 1].0);
        }
    }
    if let Some(end) = end {
        times[index].1 = end.max(times[index].0);
        if index + 1 < times.len() && same(index + 1) && times[index + 1].0 < end {
            times[index + 1].0 = end.min(times[index + 1].1);
        }
    }
}

pub fn retimed_log(word: &str, was: (f64, f64), now: (f64, f64)) -> String {
    format!(
        ">>> text edit: \"{word}\" at {} timed again by the speech recognizer: it starts at {:.2} s (the aligner squeezed it into {:.2}-{:.2})",
        crate::tools::mm_ss(now.0),
        now.0,
        was.0,
        was.1
    )
}

pub fn not_heard_log(word: &str, at: f64) -> String {
    format!(
        ">>> text edit: \"{word}\" at {} is squeezed by the aligner and not heard by the speech recognizer -- most likely never said; left as aligned",
        crate::tools::mm_ss(at)
    )
}

pub fn no_model_log(count: usize) -> String {
    format!(
        ">>> text edit: {count} squeezed word(s) at a cut edge -- audio.cpp serves no Parakeet-TDT model to time them again"
    )
}

/// F1.11's re-timing, before the edges are placed: every squeezed word at a cut edge timed again where the recognizer
/// hears it. `times` and `aligned` change together; nothing changes when Settings' Timing check is `none` or names no
/// served model ([`chosen`]), when the session's language is not one of [`LANGUAGES`], or when a word's recording has
/// no 16 kHz sound.
pub fn retime(
    tree: &Tree,
    project: &Project,
    words: &[Word],
    times: &mut [(f64, f64)],
    aligned: &mut [AlignedWord],
    kept: &[bool],
    log: &mut dyn FnMut(String),
) {
    let found = at_edges(aligned, kept);
    if found.is_empty() {
        return;
    }
    let language = crate::roles::language_code(&project.policy.language.value);
    if !LANGUAGES.contains(&language.as_str()) {
        return;
    }
    let Some(paths) = crate::settings::from_environment() else {
        return;
    };
    let configured = crate::settings::read(&paths)
        .map(|conf| conf.timing_model)
        .unwrap_or_default();
    if is_off(&configured) {
        return;
    }
    let some_tree = Some(tree.clone());
    let models = crate::audio_task::catalog(&some_tree, &paths, "text edit").unwrap_or_default();
    let model = match chosen(&configured, &models) {
        Ok(Some(model)) => model,
        Ok(None) => {
            log(no_model_log(found.len()));
            return;
        }
        Err(why) => {
            log(format!(">>> text edit: {why}"));
            return;
        }
    };
    let lanes = crate::joins::project_lanes(tree, project);
    let sources: Vec<String> = words.iter().map(|word| word.source.clone()).collect();
    for index in found {
        let word = &words[index];
        let Some(lane) = lanes.iter().find(|lane| lane.key == word.source) else {
            continue;
        };
        let was = times[index];
        let heard = match hear(tree, &paths, &model, &language, lane, was) {
            Ok(heard) => heard,
            Err(why) => {
                log(format!(
                    ">>> text edit: could not time \"{}\" again -- {why}",
                    aligned[index].word
                ));
                continue;
            }
        };
        let neighbour = |at: Option<usize>| {
            at.and_then(|at| aligned.get(at))
                .map(|w| w.word.clone())
                .unwrap_or_default()
        };
        let (before, after) = (neighbour(index.checked_sub(1)), neighbour(Some(index + 1)));
        match heard_at(&aligned[index].word, &before, &after, &heard, was.0) {
            // Only where the word starts: the recognizer gives a word the silence after it, and often the onset of
            // the next (09-rest 4847: "REST" heard to 4847.94, over the pause and into the removed "Sie").
            Some((Some(start), _)) => {
                apply(times, &sources, index, Some(start), None);
                for at in [index.saturating_sub(1), index] {
                    if let (Some(word), Some(time)) = (aligned.get_mut(at), times.get(at)) {
                        (word.s, word.e) = *time;
                    }
                }
                if (times[index].0 - was.0).abs() >= 0.01 {
                    log(retimed_log(&aligned[index].word, was, times[index]));
                }
            }
            Some((None, _)) => {}
            None => log(not_heard_log(&aligned[index].word, was.0)),
        }
    }
}

/// Ask the recognizer about [`REACH_SECONDS`] either side of `was`, out of the recording's 16 kHz sound; its words on
/// the session clock.
fn hear(
    tree: &Tree,
    paths: &crate::settings::Paths,
    model: &str,
    language: &str,
    lane: &edges::Lane,
    was: (f64, f64),
) -> Result<Vec<(String, f64, f64)>, String> {
    let samples = crate::wave_build::read_wav_samples(&tree.voice16k_wav(&lane.key))?;
    let rate = 16_000.0;
    let from = ((was.0 - lane.off - REACH_SECONDS).max(0.0) * rate) as usize;
    let to = (((was.1 - lane.off + REACH_SECONDS) * rate) as usize).min(samples.len());
    if from >= to {
        return Err("the word is outside its recording's sound".to_string());
    }
    let some_tree = Some(tree.clone());
    let name = format!("retime-{}-{:.2}.wav", lane.key, was.0);
    let audio =
        crate::audio_task::upload_bytes(&some_tree, paths, &name, &wav_bytes(&samples[from..to]))?;
    let envelope =
        crate::audio_task::task_body(crate::audio_task::Task::Asr, model, &audio, language, None);
    let ask = crate::audio_task::Ask {
        step: "text edit",
        job: &name,
        task: "asr",
    };
    let body = crate::audio_task::dial(&some_tree, paths, ask, model, &envelope)?;
    let value: serde_json::Value =
        serde_json::from_str(&body).map_err(|_| "the recognizer answered no JSON".to_string())?;
    let offset = lane.off + from as f64 / rate;
    Ok(heard_words(&value, offset))
}

/// The recognizer's words with their times, from `start_sample`/`end_sample` (16 kHz) or `start`/`end` (seconds),
/// moved onto the session clock by `offset`.
pub fn heard_words(value: &serde_json::Value, offset: f64) -> Vec<(String, f64, f64)> {
    let list = value
        .get("words")
        .or_else(|| value.get("result").and_then(|r| r.get("words")))
        .and_then(|words| words.as_array())
        .cloned()
        .unwrap_or_default();
    list.iter()
        .filter_map(|word| {
            let text = word
                .get("word")
                .or_else(|| word.get("text"))?
                .as_str()?
                .to_string();
            let seconds = |samples: &str, secs: &str| {
                word.get(samples)
                    .and_then(serde_json::Value::as_f64)
                    .map(|n| n / 16_000.0)
                    .or_else(|| word.get(secs).and_then(serde_json::Value::as_f64))
            };
            Some((
                text,
                seconds("start_sample", "start")? + offset,
                seconds("end_sample", "end")? + offset,
            ))
        })
        .collect()
}

/// A 16-bit mono 16 kHz WAV of these samples.
fn wav_bytes(samples: &[i16]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&16_000u32.to_le_bytes());
    out.extend_from_slice(&32_000u32.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}
