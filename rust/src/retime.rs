//! 04 F1.11: a word the aligner squeezed at a cut edge is timed again by a recognizer that times its own words
//! (Parakeet-TDT); only the start it hears is taken, since it gives a word the silence after it.

use crate::edges::{self, AlignedWord};
use crate::layout::Tree;
use crate::project::Project;
use crate::word_list::Word;

/// Any served model of it will do, whatever its id.
pub const FAMILY: &str = "parakeet_tdt";
/// In any other language the words stay as aligned.
pub const LANGUAGES: [&str; 25] = [
    "bg", "cs", "da", "de", "el", "en", "es", "et", "fi", "fr", "hr", "hu", "it", "lt", "lv", "mt",
    "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sv", "uk",
];
pub const OFF: &str = "none";

pub fn is_off(configured: &str) -> bool {
    configured.trim().eq_ignore_ascii_case(OFF)
}

/// The id typed when served for `asr`; empty, the first model of [`FAMILY`]; `none`, nothing. `Err` when not served.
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

/// The Settings row's answer to Test (03 §5), said the way the other model rows say it.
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

/// Enough for the recognizer to know the words around it.
pub const REACH_SECONDS: f64 = 2.0;

/// Written with a dot, slash or digit inside it: said as several words ("unterricht punkt ost punkt ch", "x vier null
/// zwei"), so the aligner's one span for it ends long before its sound does.
pub fn said_in_parts(written: &str) -> bool {
    let inner = written.trim_matches(|c: char| !c.is_alphanumeric());
    inner.contains(['.', '/']) || inner.chars().any(|c| c.is_ascii_digit())
}

/// Four letters or more, and under [`edges::SQUEEZED_SHARE`] of their time at the speaker's pace ([`edges::pace`]).
pub fn squeezed(words: &[AlignedWord], index: usize) -> bool {
    let word = &words[index];
    let letters = crate::word_list::bare(&word.word).chars().count();
    letters >= edges::SQUEEZED_MIN_LETTERS
        && edges::pace(words, word.s)
            .is_some_and(|pace| word.e - word.s < edges::SQUEEZED_SHARE * pace * letters as f64)
}

/// Kept beside a removed word, or removed beside a kept one.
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

/// `P.eng.retimeLateSeconds`: a removed word after a kept one heard starting this much later than aligned was put by
/// the aligner inside the kept word's sound (12-admin 0:58: "unterricht.ost.ch" said as "…punkt ost punkt ch",
/// "dort" aligned 0.88 s early); over 131 such edges of five projects every other one was within 0.32 s.
pub const LATE_SECONDS: f64 = 0.4;

/// `P.eng.retimeMovedFarSeconds`: a squeezed word heard this much earlier than aligned takes the recognizer's end too: the aligner put the whole
/// word in the wrong place, not just squeezed it (11-cloud 13:17, "möchte" heard at 792.9, aligned at 797.21).
pub const MOVED_FAR_SECONDS: f64 = 1.0;

/// The first removed word after a kept one in the same recording: where the kept speech stops.
pub fn after_kept(kept: &[bool], sources: &[String]) -> Vec<usize> {
    (1..kept.len())
        .filter(|&index| {
            kept[index - 1] && !kept[index] && sources.get(index - 1) == sources.get(index)
        })
        .collect()
}

/// Heard starting more than [`LATE_SECONDS`] after its aligned start: the kept word before runs up to `start`, and the
/// removed words from `index` on start no earlier. The last index moved, `None` when nothing moves.
pub fn heard_later(
    times: &mut [(f64, f64)],
    sources: &[String],
    index: usize,
    start: f64,
) -> Option<usize> {
    if index == 0
        || start - times[index].0 <= LATE_SECONDS
        || sources.get(index - 1) != sources.get(index)
    {
        return None;
    }
    times[index - 1].1 = start;
    let mut last = index;
    for at in index..times.len() {
        if sources.get(at) != sources.get(index) || times[at].0 >= start {
            break;
        }
        times[at] = (start, times[at].1.max(start));
        last = at;
    }
    Some(last)
}

pub fn late_log(word: &str, was: f64, now: f64) -> String {
    format!(
        ">>> text edit: \"{word}\" at {} is heard {:.2} s later than aligned -- the word before it now runs up to {now:.2} s",
        crate::tools::mm_ss(now),
        now - was
    )
}

/// On the session clock: start and end when heard alone; one side `None` when glued to a neighbour ("json401").
/// A heard word that merely ends like it is another word, not the word glued on.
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

/// A neighbour that ran into the word now stops (or starts) where the word does; times keep their order.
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

/// F1.11, before the edges are placed; nothing changes when Timing is `none` or names no served model ([`chosen`]),
/// the language is not one of [`LANGUAGES`], or a word's recording has no 16 kHz sound.
pub fn retime(
    tree: &Tree,
    project: &Project,
    words: &[Word],
    times: &mut [(f64, f64)],
    aligned: &mut [AlignedWord],
    kept: &[bool],
    log: &mut dyn FnMut(String),
) {
    let sources: Vec<String> = words.iter().map(|word| word.source.clone()).collect();
    let squeezed_found = at_edges(aligned, kept);
    let stops = after_kept(kept, &sources);
    let mut found: Vec<usize> = squeezed_found.iter().chain(&stops).copied().collect();
    found.sort_unstable();
    found.dedup();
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
            if !squeezed_found.is_empty() {
                log(no_model_log(squeezed_found.len()));
            }
            return;
        }
        Err(why) => {
            log(format!(">>> text edit: {why}"));
            return;
        }
    };
    let lanes = crate::joins::project_lanes(tree, project);
    let held = edges::load(tree, &lanes);
    let sound_at = edges::finder(&held);
    for index in found {
        let squeezed = squeezed_found.contains(&index);
        let word = &words[index];
        let Some(lane) = lanes.iter().find(|lane| lane.key == word.source) else {
            continue;
        };
        let was = times[index];
        // A squeezed word may lie anywhere after the word before it: 11-cloud 13:17, "möchte" aligned 4.3 s late.
        let back = index
            .checked_sub(1)
            .filter(|before| sources.get(*before) == sources.get(index))
            .map_or(was.0, |before| times[before].1.min(was.0));
        let heard = match hear(
            tree,
            &paths,
            &model,
            &language,
            lane,
            (back.min(was.0), was.1),
        ) {
            Ok(heard) => heard,
            Err(why) => {
                if squeezed {
                    log(format!(
                        ">>> text edit: could not time \"{}\" again -- {why}",
                        aligned[index].word
                    ));
                }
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
            // Only where the word starts: the recognizer gives a word the silence after it, often the next onset too.
            Some((Some(start), _)) => {
                // The kept word runs on toward the late start only while its own sound does: a trough between
                // them ends it, and what follows (an "ähm", the dropped word itself) goes with the removed words.
                // Not after a word written short and said in parts (an address, a version, a number): its own
                // sound runs on past its aligned end, pauses and all (12-admin 0:58, "unterricht.ost.ch" said as
                // "…punkt ost punkt ch").
                let start = index
                    .checked_sub(1)
                    .filter(|kept| !said_in_parts(&words[*kept].written))
                    .and_then(|kept| aligned.get(kept))
                    .zip(sound_at(times[index].0))
                    .map_or(start, |(kept, sound)| {
                        sound.end_after(kept, start).min(start)
                    });
                let late = stops
                    .contains(&index)
                    .then(|| heard_later(times, &sources, index, start))
                    .flatten();
                let last = match late {
                    Some(last) => {
                        log(late_log(&aligned[index].word, was.0, start));
                        last
                    }
                    None if squeezed => {
                        // Heard well before where it was aligned, its aligned end is no better than its start.
                        let end = heard_at(&aligned[index].word, &before, &after, &heard, was.0)
                            .and_then(|(_, end)| end)
                            .filter(|_| was.0 - start > MOVED_FAR_SECONDS)
                            .map(|end| end.min(was.1))
                            // The recognizer's end holds the silence after the word: the word's own sound ends it.
                            .map(|end| {
                                sound_at(start).map_or(end, |sound| sound.sound_ends_by(start, end))
                            });
                        apply(times, &sources, index, Some(start), end);
                        if (times[index].0 - was.0).abs() >= 0.01 {
                            log(retimed_log(&aligned[index].word, was, times[index]));
                        }
                        index
                    }
                    None => continue,
                };
                for at in index.saturating_sub(1)..=last {
                    if let (Some(word), Some(time)) = (aligned.get_mut(at), times.get(at)) {
                        (word.s, word.e) = *time;
                    }
                }
            }
            Some((None, _)) => {}
            None if squeezed => log(not_heard_log(&aligned[index].word, was.0)),
            None => {}
        }
    }
}

/// [`REACH_SECONDS`] either side of `was`, out of the recording's 16 kHz sound; words on the session clock.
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

/// From `start_sample`/`end_sample` (16 kHz) or `start`/`end` (seconds), moved by `offset`.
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

/// 16-bit mono 16 kHz.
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
