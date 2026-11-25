//! Forced alignment (spec/04-prepare.md F1.5): which second each word was actually said in.
//! No process is spawned: silences arrive as arguments, cuts leave as ffmpeg arguments, answers via [`run`]'s closure.

use serde_json::{json, Value};

use crate::asr::{self, Silence};
use crate::layout::Tree;
use crate::requests::{self, Chunk, Word};
use crate::services::{AudioModel, ALIGN_PREFERENCE};
use crate::transcribe::SAMPLE_RATE;

pub const WINDOW: f64 = asr::CHUNK_QWEN;
/// S3: the longest window asked about whole (qwen3-aligner refused 118 s and more); a longer one is split.
pub const WINDOW_WHOLE: f64 = 100.0;
pub const MIN_PIECE: f64 = 15.0;
/// S2: how far a cut between windows may slide into a silence; small, since it moves a whole window's timing.
pub const CUT_SEEK: f64 = 4.0;
/// S3: quiet kept either side of a window's speech, since a word fades out below the silence threshold.
pub const PAD: f64 = 0.25;
pub const BARE_WARN: f64 = 10.0;
pub const BARE_SHARE: f64 = 0.08;
/// S4: a bare time larger than this is samples, not seconds.
pub const PLAIN_AS_SAMPLES: f64 = 120.0;

/// S1: the aligners to try, best first; a catalog entry is a claim, so the list is walked on failure.
/// A configured name the server declares for `align` is the whole list.
pub fn aligners(configured: &str, url: &str, models: &[AudioModel]) -> Result<Vec<String>, String> {
    let wanted = configured.trim();
    let declared = |id: &str| models.iter().any(|m| m.id == id && m.task == "align");
    if !wanted.is_empty() {
        return match declared(wanted) {
            true => Ok(vec![wanted.to_string()]),
            false => Err(not_served(url, wanted)),
        };
    }
    let mut ids: Vec<String> = models
        .iter()
        .filter(|m| m.task == "align")
        .map(|m| m.id.clone())
        .collect();
    // The preference first, then by name: plain sorting puts the weaker one first.
    ids.sort_by_key(|id| (id != ALIGN_PREFERENCE, id.clone()));
    Ok(ids)
}

pub fn not_served(url: &str, id: &str) -> String {
    format!(
        "!!! align: {url} does not serve {id:?} for alignment -- cut points come off the waveform"
    )
}

pub fn picked_log(chosen: &str, failed: &[String]) -> String {
    format!(
        ">>> align: {chosen} answers where {} does not -- using it for the rest of the run",
        failed.join(", ")
    )
}

/// S1: which aligner answered earlier in this run; `None` means every model is still worth trying.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Picker {
    pub chosen: Option<String>,
}

impl Picker {
    pub fn ask(&self, all: &[String]) -> Vec<String> {
        to_ask(&self.chosen, all)
    }

    pub fn chose(&mut self, model: &str, tried: &[String]) -> Option<String> {
        let index = tried.iter().position(|m| m == model).unwrap_or(0);
        self.chosen = Some(model.to_string());
        match index {
            0 => None,
            _ => Some(picked_log(model, &tried[..index])),
        }
    }
}

pub fn counts_agree(chunks: &[Chunk], words: &[Word]) -> bool {
    if chunks.is_empty() {
        return false;
    }
    let count = |text: &str| text.split_whitespace().count();
    // Totals first: a chunk whose times ran past the recording's end would make the last piece look short.
    let total = chunks
        .iter()
        .map(|chunk| count(&chunk.text) as u64)
        .sum::<u64>();
    total == words.len() as u64
        && chunks.iter().all(|chunk| {
            let inside = words
                .iter()
                // The last chunk owns the recording's end: a word said exactly at `duration` is in it.
                .filter(|word| {
                    let at = crate::transcribe::seconds(word.start_sample);
                    at >= chunk.s && (at < chunk.e || chunk.e == last_edge(chunks))
                })
                .count() as u64;
            count(&chunk.text) as u64 == inside
        })
}

fn last_edge(chunks: &[Chunk]) -> f64 {
    chunks.last().map(|chunk| chunk.e).unwrap_or_default()
}

pub fn pieces(
    chunks: &[Chunk],
    words: &[Word],
    duration: f64,
    silences: &[Silence],
    window: f64,
) -> Vec<(f64, f64)> {
    if counts_agree(chunks, words) {
        return chunks.iter().map(|chunk| (chunk.s, chunk.e)).collect();
    }
    let edges = asr::cut_points(duration, silences, window, CUT_SEEK);
    edges.windows(2).map(|pair| (pair[0], pair[1])).collect()
}

/// S2: the ASR's chunks with the text heard in each, when those texts joined are the transcript word for word;
/// a voiced-seconds share would hand a piece its neighbour's words.
pub fn own_pieces(chunks: &[Chunk], transcript: &str) -> Option<Vec<((f64, f64), String)>> {
    if chunks.is_empty() {
        return None;
    }
    let joined: Vec<&str> = chunks
        .iter()
        .flat_map(|c| c.text.split_whitespace())
        .collect();
    let said: Vec<&str> = transcript.split_whitespace().collect();
    if joined != said || chunks.windows(2).any(|pair| pair[1].s < pair[0].e - 1e-6) {
        return None;
    }
    Some(
        chunks
            .iter()
            .map(|c| {
                (
                    (c.s, c.e),
                    c.text.split_whitespace().collect::<Vec<_>>().join(" "),
                )
            })
            .collect(),
    )
}

/// S2: the transcript shared over the pieces by voiced seconds, cut at word boundaries, nothing lost or doubled.
pub fn share_text(pieces: &[(f64, f64)], text: &str, silences: &[Silence]) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if pieces.is_empty() || words.is_empty() {
        return pieces.iter().map(|_| String::new()).collect();
    }
    let voiced: Vec<f64> = pieces
        .iter()
        .map(|(from, to)| voiced(silences, *from, *to))
        .collect();
    let total: f64 = voiced.iter().sum();
    // Nothing has sound: fall back to wall-clock length rather than divide by zero.
    let weights: Vec<f64> = if total > 0.0 {
        voiced
    } else {
        pieces
            .iter()
            .map(|(from, to)| (to - from).max(0.0))
            .collect()
    };
    let weight_total: f64 = weights.iter().sum::<f64>().max(1.0);

    let mut out = Vec::with_capacity(pieces.len());
    let mut at = 0usize;
    for (index, weight) in weights.iter().enumerate() {
        // The last piece takes the remainder: separate rounding would strand words off the end.
        let take = if index + 1 == weights.len() {
            words.len() - at
        } else {
            ((words.len() as f64 * weight / weight_total).floor() as usize).min(words.len() - at)
        };
        out.push(words[at..at + take].join(" "));
        at += take;
    }
    out
}

pub fn voiced(silences: &[Silence], t0: f64, t1: f64) -> f64 {
    let mut at = t0;
    let mut total = 0.0;
    for silence in silences {
        if silence.end <= at || silence.start >= t1 {
            continue;
        }
        if silence.start > at {
            total += silence.start - at;
        }
        at = at.max(silence.end);
        if at >= t1 {
            return total;
        }
    }
    if t1 > at {
        total += t1 - at;
    }
    total
}

/// S3: the part of `span` with sound in it, padded, or `None` when all of it is quiet. Silences are subtracted
/// rather than tested against the edge: silencedetect measures a file's end a hair short.
pub fn trim(span: (f64, f64), silences: &[Silence]) -> Option<(f64, f64)> {
    let (t0, t1) = span;
    let mut parts: Vec<(f64, f64)> = Vec::new();
    let mut at = t0;
    for silence in silences {
        if silence.end <= t0 || silence.start >= t1 {
            continue;
        }
        if silence.start > at {
            parts.push((at, silence.start.min(t1)));
        }
        at = at.max(silence.end);
    }
    if at < t1 {
        parts.push((at, t1));
    }
    let (first, last) = (parts.first()?.0, parts.last()?.1);
    Some(((first - PAD).max(t0), (last + PAD).min(t1)))
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Span {
    pub from: f64,
    pub to: f64,
    pub text: String,
}

/// S3: cut at the quietest moment near the middle (within the middle three quarters), dividing the words by how
/// much talking falls each side.
pub fn split_at(span: &Span, silences: &[Silence]) -> (Span, Span) {
    let (mid, quarter) = ((span.from + span.to) / 2.0, (span.to - span.from) / 4.0);
    let mut cut = mid;
    let mut best = f64::INFINITY;
    for silence in silences {
        let at = (silence.start + silence.end) / 2.0;
        if at <= span.from || at >= span.to || (at - mid).abs() > quarter {
            continue;
        }
        let score = -(silence.end - silence.start) + (at - mid).abs() * 1e-6;
        if score < best {
            best = score;
            cut = at;
        }
    }
    let left_voiced = voiced(silences, span.from, cut);
    let right_voiced = voiced(silences, cut, span.to);
    let mut words: Vec<&str> = span.text.split_whitespace().collect();
    // No word to divide is still two pieces of audio; the text goes with neither.
    let take = if words.is_empty() {
        0
    } else {
        let share = left_voiced / (left_voiced + right_voiced).max(f64::EPSILON);
        match words.len() {
            // One word cannot be divided: it goes with the half that has more sound.
            1 => usize::from(share >= 0.5),
            n => ((n as f64 * share).round() as usize).clamp(1, n - 1),
        }
    };
    let right = words.split_off(take);
    (
        Span {
            from: span.from,
            to: cut,
            text: words.join(" "),
        },
        Span {
            from: cut,
            to: span.to,
            text: right.join(" "),
        },
    )
}

/// S3: the window after one halving; `log` is `None` when it is as small as it goes, which ends the retry loop.
#[derive(Debug, Clone, PartialEq)]
pub struct Halved {
    pub window: f64,
    pub log: Option<String>,
}

pub fn halve(base: &str, window: f64) -> Halved {
    if window <= MIN_PIECE {
        return Halved { window, log: None };
    }
    let next = (window / 2.0).floor().max(MIN_PIECE);
    Halved {
        window: next,
        log: Some(format!(
            ">>> [{base}] align: no room for that much audio -- trying {next:.0} s at a time"
        )),
    }
}

pub fn body(clip: &str, text: &str, language: &str) -> Value {
    json!({ "audio": clip, "text": text, "language": language })
}

/// S4: ffmpeg's arguments for one window; `-ss` before `-i` is exact on this pcm.
pub fn clip_plan(from: f64, to: f64) -> Vec<String> {
    vec![
        "-ss".to_string(),
        trim_seconds(from),
        "-t".to_string(),
        trim_seconds(to - from),
    ]
}

fn trim_seconds(secs: f64) -> String {
    if (secs - secs.round()).abs() < 1e-9 {
        format!("{}", secs.round() as i64)
    } else {
        format!("{secs:.3}")
    }
}

pub fn clip(from: f64) -> String {
    format!("w{:09}.wav", (from * 1000.0).round() as i64)
}

/// S4: the words of an answer, however the server spelled it, stored lower-cased ([`restore`] brings the written
/// form back). No words at all is an error naming what came back.
pub fn parse_words(body: &Value) -> Result<Vec<Word>, String> {
    let lists = ["words", "alignment", "segments"]
        .iter()
        .map(|key| body.get(*key))
        .chain(
            ["words", "alignment"]
                .iter()
                .map(|key| body.pointer(&format!("/result/{key}"))),
        );
    for list in lists.flatten() {
        let entries = match list.as_array() {
            Some(entries) if !entries.is_empty() => entries,
            _ => continue,
        };
        let mut out = Vec::new();
        for entry in entries {
            let text = ["word", "text", "label"]
                .iter()
                .filter_map(|key| entry.get(*key).and_then(Value::as_str))
                .find(|s| !s.trim().is_empty())
                .unwrap_or_default()
                .trim()
                .to_lowercase();
            if text.is_empty() {
                continue;
            }
            let (Some(start), Some(end)) = (time(entry, "start"), time(entry, "end")) else {
                continue;
            };
            out.push(Word {
                word: text,
                start_sample: to_sample(start),
                end_sample: to_sample(end),
            });
        }
        if !out.is_empty() {
            return Ok(out);
        }
    }
    Err("no words in the answer".to_string())
}

/// S4: one time (`kind` is "start" or "end"); the bare key goes last because its unit is a guess.
fn time(entry: &Value, kind: &str) -> Option<f64> {
    let get = |suffix: &str| {
        entry
            .get(format!("{kind}_{suffix}"))
            .and_then(Value::as_f64)
    };
    if let Some(secs) = get("sample").map(|s| s / SAMPLE_RATE as f64) {
        return Some(secs);
    }
    if let Some(secs) = get("ms").map(|ms| ms / 1000.0) {
        return Some(secs);
    }
    if let Some(secs) = get("time") {
        return Some(secs);
    }
    let plain = entry.get(kind).and_then(Value::as_f64)?;
    match plain > PLAIN_AS_SAMPLES {
        true => Some(plain / SAMPLE_RATE as f64),
        false => Some(plain),
    }
}

fn to_sample(secs: f64) -> u64 {
    (secs * SAMPLE_RATE as f64).round().max(0.0) as u64
}

pub fn head(body: &str) -> String {
    let flat = body.split_whitespace().collect::<Vec<_>>().join(" ");
    match flat.len() > 300 {
        true => format!("{}...", &flat[..300]),
        false => flat,
    }
}

pub fn unreadable_log(err: &str, body: &str) -> String {
    format!("!!! align: {err} -- the answer began: {}", head(body))
}

/// S4: put the transcript's case and punctuation back on lower-cased words; times never change.
pub fn restore(words: &[Word], transcript: &str) -> Vec<Word> {
    let written: Vec<&str> = transcript.split_whitespace().collect();
    let matches = |written: &str, spoken: &str| {
        written
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
            == spoken
    };
    let mut out = Vec::with_capacity(words.len());
    for (index, word) in words.iter().enumerate() {
        // By position where counts allow: keeps a repeated word's punctuation on the right occurrence.
        let dressed: Option<&str> = written
            .get(index)
            .copied()
            .filter(|written| matches(written, &word.word))
            .or_else(|| written.iter().copied().find(|w| matches(w, &word.word)));
        out.push(Word {
            word: dressed.unwrap_or(&word.word).to_string(),
            start_sample: word.start_sample,
            end_sample: word.end_sample,
        });
    }
    out
}

/// S6: the talking seconds no word covers; words count a hair longer than they are ([`PAD`]).
pub fn bare_voiced(words: &[Word], duration: f64, silences: &[Silence]) -> f64 {
    let mut covered: Vec<(f64, f64)> = words
        .iter()
        .map(|word| {
            (
                crate::transcribe::seconds(word.start_sample) - PAD,
                crate::transcribe::seconds(word.end_sample) + PAD,
            )
        })
        .collect();
    covered.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut bare = 0.0;
    // Edges count too: an aligner that placed everything in one second must not measure clean.
    let mut at = 0.0;
    for (start, end) in covered {
        if start > at {
            bare += voiced(silences, at, start.min(duration));
        }
        at = at.max(end);
    }
    if at < duration {
        bare += voiced(silences, at, duration);
    }
    bare
}

pub fn bare_warns(bare: f64, spoken: f64) -> bool {
    spoken > 0.0 && bare >= BARE_WARN && bare >= BARE_SHARE * spoken
}

pub fn bare_warning(bare: f64, spoken: f64) -> String {
    format!(
        "!!! align: {bare:.0} s of the {spoken:.0} s spoken has no word over it -- the times are wrong, and the cut will drop that footage"
    )
}

pub fn refused_log(model: &str, err: &str) -> String {
    format!("!!! align: {model}: {err}")
}

pub fn to_ask(chosen: &Option<String>, all: &[String]) -> Vec<String> {
    match chosen {
        Some(chosen) => vec![chosen.clone()],
        None => all.to_vec(),
    }
}

#[derive(Debug, Clone, Default)]
pub struct Placed {
    pub from: f64,
    pub words: Vec<Word>,
}

/// One pass's result; `skipped` is S1's "alignment skipped for the run".
#[derive(Debug, Clone, Default)]
pub struct Outcome {
    pub logs: Vec<String>,
    pub steps: Vec<String>,
    pub words: Vec<Word>,
    pub skipped: bool,
    pub model: String,
}

/// S1-S6 for one source. `ask(model, clip, text)` answers with the server's body, once per window per try;
/// empty `aligners` is S1's skip, which the caller logs.
pub fn run<F>(
    tree: &Tree,
    source: &str,
    duration: f64,
    language: &str,
    silences: &[Silence],
    chunks: &[Chunk],
    words: &[Word],
    transcript: &str,
    aligners: &[String],
    ask: F,
) -> Result<Outcome, String>
where
    F: FnMut(&str, &str, &str) -> Result<Value, String>,
{
    let mut out = Outcome::default();
    if aligners.is_empty() {
        out.skipped = true;
        return Ok(out);
    }

    let (spans, texts) = match own_pieces(chunks, transcript) {
        Some(own) => own.into_iter().unzip(),
        None => {
            let spans = pieces(chunks, words, duration, silences, WINDOW);
            let texts = share_text(&spans, transcript, silences);
            (spans, texts)
        }
    };
    let mut job = Aligning {
        tree,
        picker: Picker::default(),
        all: aligners,
        source,
        language,
        silences,
        ask,
        out,
    };
    let mut placed: Vec<Placed> = Vec::new();

    for (index, (from, to)) in spans.iter().enumerate() {
        job.out.steps.push(progress(index, spans.len()));
        let text = texts.get(index).cloned().unwrap_or_default();
        if text.trim().is_empty() {
            continue;
        }
        placed.extend(job.windows(*from, *to, &text)?);
    }
    let Aligning {
        picker, mut out, ..
    } = job;

    // S5: written once, after the last window: a half-written file would read as the aligner's times (F1.3).
    let all: Vec<Word> = placed
        .iter()
        .flat_map(|piece| piece.words.clone())
        .collect();
    requests::write_aligned(tree, source, &requests::AlignedDoc { words: all.clone() })?;
    // The scratch goes once its answer is on disk; a failed window returned earlier, so its plan survives.
    let _ = std::fs::remove_dir_all(tree.align_scratch(source));

    out.model = picker.chosen.unwrap_or_default();
    out.words = restore(&all, transcript);
    let spoken = voiced(silences, 0.0, duration);
    if !all.is_empty() {
        let bare = bare_voiced(&all, duration, silences);
        if bare_warns(bare, spoken) {
            out.logs.push(bare_warning(bare, spoken));
        }
    }
    Ok(out)
}

pub fn progress(index: usize, total: usize) -> String {
    format!("aligning speech {}/{}", index + 1, total)
}

struct Aligning<'a, F> {
    tree: &'a Tree,
    picker: Picker,
    all: &'a [String],
    source: &'a str,
    language: &'a str,
    silences: &'a [Silence],
    ask: F,
    out: Outcome,
}

impl<F> Aligning<'_, F>
where
    F: FnMut(&str, &str, &str) -> Result<Value, String>,
{
    /// S3: trim to sound, split while over the limit, and on out-of-memory halve the limit, never under [`MIN_PIECE`].
    fn windows(&mut self, from: f64, to: f64, text: &str) -> Result<Vec<Placed>, String> {
        let mut queue = vec![Span {
            from,
            to,
            text: text.to_string(),
        }];
        let mut limit = WINDOW_WHOLE;
        let mut done = Vec::new();

        while let Some(span) = queue.pop() {
            let window = match trim((span.from, span.to), self.silences) {
                Some(window) => window,
                // No sound: no server asked. Words a split shared here were said in the next piece, so they go there.
                None => {
                    carry(&mut queue, &span.text);
                    continue;
                }
            };
            if window.1 - window.0 > limit && window.1 - window.0 > MIN_PIECE {
                let (left, right) = split_at(&span, self.silences);
                queue.push(right);
                queue.push(left);
                continue;
            }
            let asked = window.1 - window.0;
            match self.ask_span(&window, &span.text) {
                Ok(mut words) => {
                    // S3: words timed past the clip's end were not heard there; after a split they go to the next one.
                    let end = to_sample(window.1);
                    let tokens: Vec<&str> = span.text.split_whitespace().collect();
                    let over = words
                        .iter()
                        .rev()
                        .take_while(|w| w.start_sample >= end)
                        .count();
                    if over > 0 && !queue.is_empty() && words.len() == tokens.len() {
                        carry(&mut queue, &tokens[tokens.len() - over..].join(" "));
                        words.truncate(words.len() - over);
                    }
                    done.push(Placed {
                        from: span.from,
                        words: within_clip(words, end),
                    })
                }
                Err(err) if asr::retryable(&err) || too_long(&err) => {
                    // The ceiling is on the clip: a piece is only too big while the audio sent exceeds it.
                    if asked > limit || asked <= MIN_PIECE {
                        return Err(err);
                    }
                    let Halved { window: next, log } = halve(self.source, limit);
                    match log {
                        Some(log) => {
                            self.out.logs.push(log);
                            limit = next;
                            queue.push(span);
                        }
                        None => return Err(err),
                    }
                }
                Err(err) => return Err(err),
            }
        }
        done.sort_by(|a, b| {
            a.from
                .partial_cmp(&b.from)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        Ok(done)
    }

    fn ask_span(&mut self, window: &(f64, f64), text: &str) -> Result<Vec<Word>, String> {
        let clip = clip(window.0);
        let plan = clip_plan(window.0, window.1);
        // S4: the aligner knows no sound for digits, so it is asked with them as words and the answer folded back.
        let (spoken, tokens) = crate::spoken_numbers::spell(text, self.language);
        let text = spoken.as_str();
        let mut last = String::from("no aligner served");
        let candidates = self.picker.ask(self.all);
        for model in &candidates {
            make_scratch(
                self.tree,
                self.source,
                &clip,
                &plan,
                &body(&clip, text, self.language),
            )?;
            let mut answer = (self.ask)(model, &clip, text);
            // A server that fell over on this window is asked once more: the same request answers on a second try.
            if let Err(err) = &answer {
                if transient(err) {
                    self.out.logs.push(transient_log(self.source, model, err));
                    answer = (self.ask)(model, &clip, text);
                }
            }
            match answer {
                Ok(answer) => {
                    let words = match parse_words(&answer) {
                        Ok(words) => words,
                        Err(err) => {
                            self.out
                                .logs
                                .push(unreadable_log(&err, &answer.to_string()));
                            last = err;
                            continue;
                        }
                    };
                    let offset = to_sample(window.0);
                    let words = crate::spoken_numbers::merge(words, &tokens)
                        .into_iter()
                        .map(|word| Word {
                            word: word.word,
                            start_sample: word.start_sample + offset,
                            end_sample: word.end_sample + offset,
                        })
                        .collect();
                    if let Some(log) = self.picker.chose(model, &candidates) {
                        self.out.logs.push(log);
                    }
                    return Ok(words);
                }
                Err(err) => {
                    self.out.logs.push(refused_log(model, &err));
                    last = err;
                }
            }
        }
        Err(last)
    }
}

fn carry(queue: &mut [Span], text: &str) {
    if text.trim().is_empty() {
        return;
    }
    if let Some(next) = queue.last_mut() {
        next.text = format!("{text} {}", next.text).trim().to_string();
    }
}

/// S4: words still past the clip's end are cut to it and kept: no sound was heard for them, and none is lost.
pub fn within_clip(words: Vec<Word>, end_sample: u64) -> Vec<Word> {
    words
        .into_iter()
        .map(|word| Word {
            start_sample: word.start_sample.min(end_sample),
            end_sample: word.end_sample.min(end_sample),
            ..word
        })
        .collect()
}

/// S4: an HTTP 500 worth one more ask: not out of memory ([`asr::retryable`]) and not an unserved model.
pub fn transient(err: &str) -> bool {
    !asr::retryable(err)
        && !too_long(err)
        && (err.contains("answered 500") || err.contains("server_error"))
}

pub fn too_long(err: &str) -> bool {
    err.contains("max_source_positions")
}

pub fn transient_log(source: &str, model: &str, err: &str) -> String {
    format!(
        ">>> [{source}] align: {model} failed on a window ({}) -- asking once more",
        head(err)
    )
}

fn make_scratch(
    tree: &Tree,
    source: &str,
    file: &str,
    plan: &[String],
    body: &Value,
) -> Result<(), String> {
    let dir = tree.align_scratch(source);
    std::fs::create_dir_all(&dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    let text = format!("{}\n{}\n", plan.join(" "), body);
    std::fs::write(dir.join(format!("{file}.plan")), text)
        .map_err(|err| format!("{}: {err}", dir.join(file).display()))
}
