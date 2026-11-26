//! F5.4 S3: the translation walk; rules live in `produce_subtitles`, the model is an injected [`Ask`].
//! Text, spans and placement come from the original cue.

use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::produce_subtitles as subs;

/// `Err` means no call happened; the track ships as the original text with a warning (§F5.4 S3).
pub type Ask = dyn Fn(&str, &[usize]) -> Result<BTreeMap<usize, String>, String>;

#[derive(Debug, Clone, PartialEq)]
pub struct Tracked {
    pub language: String,
    pub cues: Vec<subs::Cue>,
    pub missing: Vec<usize>,
    pub warning: Option<String>,
    pub cached: bool,
}

thread_local! {
    static SPAWN: RefCell<Option<SpawnSlot>> = const { RefCell::new(None) };
}

/// `Arc` and `Send + Sync` because the run is walked on a worker (§03-shell §1).
pub type SpawnSlot =
    std::sync::Arc<dyn Fn(&crate::produce_exec::Command) -> Result<(), String> + Send + Sync>;

pub fn set_spawn_for_test(spawn: SpawnSlot) {
    SPAWN.with(|cell| cell.replace(Some(spawn)));
}

pub fn spawn_for_test() -> Option<SpawnSlot> {
    SPAWN.with(|cell| cell.borrow().clone())
}

pub fn track(
    cues: &[subs::Cue],
    session_language: &str,
    ticked: &[String],
    ask: &Ask,
    mut log: impl FnMut(&str),
) -> Vec<Tracked> {
    // §09 §2 S8: the first ask no answer reached ends the asking for every language after it too.
    let mut gone = false;
    subs::track_languages(session_language, ticked)
        .iter()
        .map(|language| one_track(cues, language, ask, &mut log, &mut gone))
        .collect()
}

pub fn no_answer_log(language: &str, reason: &str) -> String {
    format!("!!! translate: {language}: {reason} -- the lines not yet translated keep their original text, asked on the next run")
}

fn batch_request(part: &[(usize, String)], language: &str) -> String {
    format!(
        "{}\n{}",
        subs::message(part.len(), &crate::roles::language_name(language)),
        subs::numbered(part)
    )
}

/// Every first ask [`one_track`] will make, so [`crate::produce_translate_ask::warm`] can answer them side by side.
pub fn first_asks(
    cues: &[subs::Cue],
    session_language: &str,
    ticked: &[String],
) -> Vec<(String, Vec<usize>)> {
    let original: Vec<(usize, String)> = (1..=cues.len())
        .map(|number| (number, subs::sent_text(&cues[number - 1])))
        .collect();
    let mut asks = Vec::new();
    for language in subs::track_languages(session_language, ticked) {
        for range in subs::batches(cues.len()) {
            let part = &original[range.0..range.1];
            asks.push((
                batch_request(part, &language),
                part.iter().map(|(number, _)| *number).collect(),
            ));
        }
    }
    asks
}

fn one_track(
    cues: &[subs::Cue],
    language: &str,
    ask: &Ask,
    log: &mut impl FnMut(&str),
    gone: &mut bool,
) -> Tracked {
    let said = crate::roles::language_name(language);
    // 1-based; `sent_text` strips the placement tag so `{\an8}` never travels as a word (§3.10).
    let original: Vec<(usize, String)> = (1..=cues.len())
        .map(|number| (number, subs::sent_text(&cues[number - 1])))
        .collect();

    let mut got: BTreeMap<usize, String> = BTreeMap::new();
    let mut complete = true;
    for range in subs::batches(cues.len()) {
        let part: Vec<(usize, String)> = original[range.0..range.1].to_vec();
        let numbers: Vec<usize> = part.iter().map(|(number, _)| *number).collect();
        let mut batch = subs::Batch::new(range);
        if *gone {
            got.extend(batch.answers().clone());
            complete = false;
            continue;
        }
        let request = batch_request(&part, language);
        match ask(&request, &numbers) {
            Ok(answers) => {
                for (number, text) in answers {
                    let _ = batch.translate_line(number, &text);
                }
            }
            // No answer reached it: said once with its reason, not re-asked as "missing lines".
            Err(reason) => {
                log(&no_answer_log(&said, &reason));
                *gone = true;
                got.extend(batch.answers().clone());
                complete = false;
                continue;
            }
        }
        if !batch.complete() {
            let again: Vec<usize> = batch.missing();
            log(&subs::came_back_missing(&said, &again));
            if let Ok(answers) = ask(&batch.ask_again_text(&part), &again) {
                for (number, text) in answers {
                    let _ = batch.translate_line(number, &text);
                }
            }
        }
        got.extend(batch.answers().clone());
        complete &= batch.complete();
    }

    let merged = subs::merge(&said, &original, &got);
    // §6: the walk cannot tell a reply from `cache/llm`, so every complete track says the cache sentence.
    if subs::cached(got.len() == original.len()) {
        log(&subs::from_cache_log(&said));
    }
    let translated = cues
        .iter()
        .enumerate()
        .map(|(index, cue)| {
            let body = merged.lines.get(index).map(String::as_str).unwrap_or("");
            let (text, _) = subs::keep_placement(cue, body);
            let text = subs::keep_breaks(&text).to_string();
            subs::Cue {
                s: cue.s,
                e: cue.e,
                text,
                pos: cue.pos.clone(),
            }
        })
        .collect();

    Tracked {
        language: language.to_string(),
        cues: translated,
        missing: merged.still_missing,
        warning: merged.warning,
        cached: subs::cached(complete),
    }
}
