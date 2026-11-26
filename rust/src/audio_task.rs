//! The audio.cpp task door: the one place `POST /v1/tasks/run` is dialed.

use std::path::Path;

use serde_json::Value;

use crate::bodies::{self, ServerPath};
use crate::layout::Tree;
use crate::requests::{Turn, Word, WordsDoc};
use crate::server_leg;
use crate::services::{self, Kind, Need, Server};
use crate::transcribe::SAMPLE_RATE;

#[derive(Debug, Clone, Copy)]
pub struct Ask<'a> {
    pub step: &'a str,
    pub job: &'a str,
    pub task: &'a str,
}

fn answer(body: &Value) -> Value {
    if body.get("ok").and_then(Value::as_bool) == Some(false) {
        return body.clone();
    }
    body.get("result").cloned().unwrap_or_else(|| body.clone())
}

/// Speech to text's answer: the chunk's text, and its word times if the server sent them.
pub fn asr_answer(body: &Value) -> Result<WordsDoc, String> {
    let reply = answer(body);
    let text = ["text", "transcript"]
        .iter()
        .filter_map(|key| reply.get(*key).and_then(Value::as_str))
        .next();
    let words = match reply.get("words").or_else(|| reply.get("alignment")) {
        Some(_) => crate::align::parse_words(&reply)?,
        None => Vec::new(),
    };
    match text {
        Some(text) => Ok(WordsDoc {
            text: text.to_string(),
            words,
        }),
        None if !words.is_empty() => Ok(WordsDoc {
            text: joined(&words),
            words,
        }),
        None => Err(format!(
            "the audio.cpp server answered {body} -- no text and no word times to read it as"
        )),
    }
}

/// The text an ASR's word times spell, for a server that sends only times and tokens.
fn joined(words: &[Word]) -> String {
    words
        .iter()
        .map(|word| word.word.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn diar_answer(body: &Value) -> Result<Vec<Turn>, String> {
    let reply = answer(body);
    let Some(list) = ["speaker_turns", "turns", "speakers", "diarization"]
        .iter()
        .filter_map(|key| reply.get(*key).and_then(Value::as_array))
        .next()
    else {
        if reply.get("timing").is_some() {
            return Ok(Vec::new());
        }
        return Err(format!(
            "the audio.cpp server answered {body} -- no speaker turns in it"
        ));
    };
    let mut turns = Vec::new();
    for entry in list {
        if let Some(turn) = turn(entry) {
            turns.push(turn);
        }
    }
    turns.sort_by_key(|turn| turn.start_sample);
    Ok(turns)
}

fn turn(entry: &Value) -> Option<Turn> {
    let start = sample(entry, &["start_sample", "start", "from"])?;
    let end = sample(entry, &["end_sample", "end", "to"])?;
    let speaker = entry
        .get("speaker_id")
        .or_else(|| entry.get("speaker"))
        .map(|value| match value {
            Value::Number(number) => number.as_u64().unwrap_or_default() as u32,
            Value::String(name) => {
                let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
                name[name.len() - digits..]
                    .parse::<u32>()
                    .unwrap_or_else(|_| {
                        name.bytes().fold(0u32, |hash, byte| {
                            hash.wrapping_mul(31).wrapping_add(byte as u32)
                        })
                    })
            }
            _ => 0,
        })
        .unwrap_or(0);
    (end > start).then_some(Turn {
        start_sample: start,
        end_sample: end,
        speaker_id: speaker,
    })
}

/// A time in samples, whichever unit the entry carried; a bare number too small to be samples at 16 kHz is seconds.
fn sample(entry: &Value, keys: &[&str]) -> Option<u64> {
    let rate = crate::transcribe::SAMPLE_RATE as f64;
    for key in keys {
        let Some(raw) = entry.get(*key).and_then(Value::as_f64) else {
            continue;
        };
        let seconds = if key.ends_with("_sample") {
            raw / rate
        } else if key.ends_with("_ms") {
            raw / 1000.0
        } else if raw < crate::align::PLAIN_AS_SAMPLES {
            raw
        } else {
            raw / rate
        };
        return Some((seconds * rate) as u64);
    }
    None
}

/// The envelope with the audio path in it: `{"model","request":{"audio",…}}`.
pub fn task_body(
    kind: Task,
    model: &str,
    audio: &ServerPath,
    language: &str,
    text: Option<&str>,
) -> Value {
    match kind {
        Task::Asr => bodies::asr_body(model, audio, language),
        Task::Diarize => bodies::diar_body(model, audio),
        Task::Align => bodies::align_body(model, audio, text.unwrap_or_default(), language),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    Asr,
    Diarize,
    Align,
}

impl Task {
    pub fn task(self) -> &'static str {
        match self {
            Self::Asr => "asr",
            Self::Diarize => "diarize",
            Self::Align => "align",
        }
    }

    pub fn step(self) -> &'static str {
        match self {
            Self::Asr => "Prepare",
            Self::Diarize => "Prepare",
            Self::Align => "Prepare",
        }
    }
}

pub fn dial(
    tree: &Option<Tree>,
    paths: &crate::settings::Paths,
    ask: Ask<'_>,
    model: &str,
    envelope: &Value,
) -> Result<String, String> {
    let endpoint = services::endpoint_for(paths, Server::Audio, |name| std::env::var(name).ok());
    let envelope = envelope.to_string();
    let cancelled = crate::cancel_leg::cancel_check_now();
    // §1: one request at a time per server, taken before the socket so the wait lands in the row's wait column.
    let (slot, waited) = match crate::slot_gate::hold(&endpoint.url, ask.step, &cancelled) {
        Ok(got) => got,
        Err(crate::slot_gate::Wait::Cancelled) => {
            return Err(format!(
                "{}: cancelled while waiting for a {model} slot",
                ask.step
            ))
        }
    };
    // The guard lives until `call_dialed` has read the reply; dropping it is the release (§4).
    let _slot_hold = slot;
    let base = server_leg::base_row(
        Server::Audio,
        model,
        Kind::RunTask.method(),
        "",
        ask.step,
        ask.job,
    );
    // Milliseconds beside the request, not on `base`: `call_dialed` drops timing fields it did not measure.
    let waited_ms = (waited * 1000.0).round() as i64;
    let reply = match tree {
        Some(tree) => {
            server_leg::call_dialed(
                tree,
                &base,
                &server_leg::Dial {
                    server: Server::Audio,
                    endpoint: &endpoint,
                    kind: Kind::RunTask,
                    job: None,
                    body: Some(envelope.as_bytes()),
                    filename: None,
                    cancelled: &cancelled,
                    liveness: None,
                    waited_ms,
                    delta: None,
                    budget: None,
                    attempt: 1,
                },
            )
            .1
        }
        None => server_leg::send(
            Server::Audio,
            &endpoint,
            Kind::RunTask,
            None,
            Some(&envelope),
            &cancelled,
        ),
    }?;
    // Released before the answer is read through: §4's hold covers the call only.
    drop(_slot_hold);
    if reply.ok() {
        return Ok(reply.body);
    }
    if says_missing(&reply.status, &reply.body, model) {
        let catalogue = catalog(tree, paths, ask.step)?;
        return Err(services::missing_model(
            &endpoint.url,
            &catalogue,
            model,
            Need {
                task: ask.task,
                step: ask.step,
            },
        ));
    }
    Err(format!(
        "the audio.cpp server at {} answered {status} asking {model:?} to {task}: {why}",
        endpoint.url,
        status = reply.status,
        task = ask.task,
        why = trim(&reply.body)
    ))
}

fn says_missing(status: &u16, body: &str, model: &str) -> bool {
    if *status == 404 {
        return true;
    }
    let lower = body.to_lowercase();
    !model.trim().is_empty()
        && lower.contains(&model.to_lowercase())
        && [
            "not found",
            "unknown model",
            "not loaded",
            "not served",
            "no such model",
        ]
        .iter()
        .any(|phrase| lower.contains(phrase))
}

/// How long one model list serves a run's recordings ([`catalog_for_run`]). P.eng.catalogReuseSeconds
pub const CATALOG_REUSE: std::time::Duration = std::time::Duration::from_secs(300);

type HeldCatalogs = std::sync::Mutex<
    std::collections::HashMap<String, (std::time::Instant, Vec<services::AudioModel>)>,
>;

fn held_catalogs() -> &'static HeldCatalogs {
    static HELD: std::sync::OnceLock<HeldCatalogs> = std::sync::OnceLock::new();
    HELD.get_or_init(Default::default)
}

/// [`catalog`], reusing a list the same server gave within [`CATALOG_REUSE`]; a failure is not kept.
pub fn catalog_for_run(
    tree: &Option<Tree>,
    paths: &crate::settings::Paths,
    step: &str,
) -> Result<Vec<services::AudioModel>, String> {
    let url = services::endpoint_for(paths, Server::Audio, |name| std::env::var(name).ok()).url;
    if let Some((asked, models)) = held_catalogs()
        .lock()
        .ok()
        .and_then(|held| held.get(&url).cloned())
    {
        if asked.elapsed() < CATALOG_REUSE {
            return Ok(models);
        }
    }
    let models = catalog(tree, paths, step)?;
    if let Ok(mut held) = held_catalogs().lock() {
        held.insert(url, (std::time::Instant::now(), models.clone()));
    }
    Ok(models)
}

/// Whether `line` went unsaid within [`CATALOG_REUSE`]: a refusal every recording repeats is said once a stretch.
pub fn first_saying(line: &str) -> bool {
    static SAID: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>,
    > = std::sync::OnceLock::new();
    let Ok(mut said) = SAID.get_or_init(Default::default).lock() else {
        return true;
    };
    match said.get(line) {
        Some(at) if at.elapsed() < CATALOG_REUSE => false,
        _ => {
            said.insert(line.to_string(), std::time::Instant::now());
            true
        }
    }
}

pub fn catalog(
    tree: &Option<Tree>,
    paths: &crate::settings::Paths,
    step: &str,
) -> Result<Vec<services::AudioModel>, String> {
    let endpoint = services::endpoint_for(paths, Server::Audio, |name| std::env::var(name).ok());
    let cancelled = crate::cancel_leg::cancel_check_now();
    let base = server_leg::base_row(Server::Audio, "", Kind::ListModels.method(), "", step, "");
    let reply = match tree {
        Some(tree) => {
            server_leg::call(
                tree,
                &base,
                Server::Audio,
                &endpoint,
                Kind::ListModels,
                None,
                None,
                &cancelled,
            )
            .1
        }
        None => server_leg::send(
            Server::Audio,
            &endpoint,
            Kind::ListModels,
            None,
            None,
            &cancelled,
        ),
    }?;
    if !reply.ok() {
        return Err(format!(
            "the audio.cpp server at {} answered {status} to its model list",
            endpoint.url,
            status = reply.status
        ));
    }
    Ok(services::parse_models(&reply.body))
}

/// The `ask` [`crate::asr::run`] wants: one chunk's file name in, its text and word times out.
pub fn asr_ask<'a>(
    tree: &'a Option<Tree>,
    paths: &'a crate::settings::Paths,
    source: &'a str,
    model: &'a str,
    language: &'a str,
) -> impl FnMut(&str) -> Result<crate::asr::Answer, String> + 'a {
    move |file: &str| {
        let (plan, _) = read_scratch(tree, source, file)?;
        // Cut into `asr/` beside its `.plan` note, so a failed chunk keeps the note that explains it (§F1.4 S2).
        let out = scratch_folder(tree, |tree| tree.asr_scratch(source)).join(file);
        if let Some(dir) = out.parent() {
            std::fs::create_dir_all(dir).map_err(|why| format!("{}: {why}", dir.display()))?;
        }
        // The input is the decoded pcm the stage wrote first (§F1.3 S1); `cut_plan` gives only the seek.
        let input = tree
            .as_ref()
            .map(|tree| tree.voice16k_wav(source))
            .unwrap_or_else(|| std::path::PathBuf::from(source));
        cut_from(paths, &input, &plan, &out)?;
        let bytes = std::fs::read(&out).map_err(|why| format!("{}: {why}", out.display()))?;
        let audio = upload_bytes(tree, paths, file, &bytes)?;
        let envelope = task_body(Task::Asr, model, &audio, language, None);
        let body = dial(
            tree,
            paths,
            Ask {
                step: Task::Asr.step(),
                job: file,
                task: Task::Asr.task(),
            },
            model,
            &envelope,
        )?;
        let parsed: Value = parse_json(&body)?;
        let doc = asr_answer(&parsed)?;
        Ok(crate::asr::Answer {
            text: doc.text,
            words: doc.words,
        })
    }
}

/// The `ask` [`crate::align::run`] wants: model, clip and text in, the aligner's word list out.
pub fn align_ask<'a>(
    tree: &'a Option<Tree>,
    paths: &'a crate::settings::Paths,
    source: &'a str,
    language: &'a str,
) -> impl FnMut(&str, &str, &str) -> Result<Value, String> + 'a {
    move |model: &str, clip: &str, text: &str| {
        let plan = align_plan(tree, source, clip)?;
        let out = match tree {
            Some(tree) => tree.align_scratch(source).join(clip),
            None => scratch_dir().join(clip),
        };
        if let Some(dir) = out.parent() {
            std::fs::create_dir_all(dir).map_err(|why| format!("{}: {why}", dir.display()))?;
        }
        let input = tree
            .as_ref()
            .map(|tree| tree.voice16k_wav(source))
            .unwrap_or_else(|| std::path::PathBuf::from(source));
        cut_from(paths, &input, &plan, &out)?;
        let bytes = std::fs::read(&out).map_err(|why| format!("{}: {why}", out.display()))?;
        let audio = upload_bytes(tree, paths, clip, &bytes)?;
        let envelope = task_body(Task::Align, model, &audio, language, Some(text));
        let body = dial(
            tree,
            paths,
            Ask {
                step: Task::Align.step(),
                job: clip,
                task: Task::Align.task(),
            },
            model,
            &envelope,
        )?;
        parse_json(&body)
    }
}

fn align_plan(tree: &Option<Tree>, source: &str, clip: &str) -> Result<Vec<String>, String> {
    let dir = match tree {
        Some(tree) => tree.align_scratch(source),
        None => scratch_dir(),
    };
    let path = dir.join(format!("{clip}.plan"));
    let text =
        std::fs::read_to_string(&path).map_err(|why| format!("{}: {why}", path.display()))?;
    let plan: Vec<String> = text
        .lines()
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    if plan.is_empty() {
        return Err(format!(
            "{}: no cut arguments in the scratch note",
            path.display()
        ));
    }
    Ok(plan)
}

pub fn diar_scan<'a>(
    tree: &'a Option<Tree>,
    paths: &'a crate::settings::Paths,
    source: &'a str,
    model: &'a str,
    duration: f64,
    said: &'a std::cell::RefCell<Vec<String>>,
) -> impl FnOnce() -> Result<Vec<Turn>, String> + 'a {
    move || {
        let rung = crate::diar_scan::run(
            duration,
            model,
            source,
            |windows: &[(f64, f64)]| {
                let one = diar_window_ask(tree, paths, source, model);
                windows
                    .iter()
                    .map(|span| with_room(tree, source, said, || one(span.0, span.1)))
                    .collect()
            },
            |(from, to), anchor: &crate::diarize::Anchor| {
                with_room(tree, source, said, || {
                    placement_ask(tree, paths, source, model, from, to, anchor)
                })
            },
            |line| said.borrow_mut().push(line.to_string()),
        )?;
        Ok(rung.turns)
    }
}

/// One ask that may meet a server out of memory (earlier steps' models still loaded): unload them, ask once more.
fn with_room<T>(
    tree: &Option<Tree>,
    source: &str,
    said: &std::cell::RefCell<Vec<String>>,
    mut ask: impl FnMut() -> Result<T, String>,
) -> Result<T, String> {
    match ask() {
        Err(why) if crate::asr::retryable(&why) => {
            said.borrow_mut().push(format!(
                ">>> [{source}] diarization: the audio server had no room -- unloading its models and asking again"
            ));
            unload_now(tree);
            ask()
        }
        answer => answer,
    }
}

/// Unload every audio model and wait, so the next ask finds the memory free; best effort.
fn unload_now(tree: &Option<Tree>) {
    let conf = crate::settings::from_environment()
        .and_then(|paths| crate::settings::read(&paths).ok())
        .unwrap_or_default();
    let endpoint = services::audio_endpoint(&conf, |key| std::env::var(key).ok());
    let _ = crate::settings_probe::get(
        tree,
        Server::Audio,
        &endpoint,
        Kind::UnloadAll,
        "unload",
        None,
    );
}

pub fn placement_ask(
    tree: &Option<Tree>,
    paths: &crate::settings::Paths,
    source: &str,
    model: &str,
    from: f64,
    to: f64,
    anchor: &crate::diarize::Anchor,
) -> Result<Vec<Turn>, String> {
    let mut pieces: Vec<(f64, f64)> = anchor
        .slots
        .iter()
        .map(|slot| (slot.from, slot.to))
        .collect();
    pieces.push((from, to));
    let chunk = format!("p{:04}.wav", (from * 10.0) as i64);
    diar_file_ask(tree, paths, source, model, &chunk, &joined_plan(&pieces))
}

/// ffmpeg's arguments for one file of `pieces` of the input, each trimmed, restarted at zero, and concatenated.
fn joined_plan(pieces: &[(f64, f64)]) -> Vec<String> {
    let labels: String = (0..pieces.len()).map(|i| format!("[s{i}]")).collect();
    let mut graph = format!("[0:a]asplit={}{labels}", pieces.len());
    for (i, (from, to)) in pieces.iter().enumerate() {
        graph.push_str(&format!(
            ";[s{i}]atrim=start={from}:end={to},asetpts=PTS-STARTPTS[p{i}]"
        ));
    }
    let parts: String = (0..pieces.len()).map(|i| format!("[p{i}]")).collect();
    graph.push_str(&format!(";{parts}concat=n={}:v=0:a=1[out]", pieces.len()));
    vec![
        "-filter_complex".into(),
        graph,
        "-map".into(),
        "[out]".into(),
    ]
}

pub fn diar_window_ask<'a>(
    tree: &'a Option<Tree>,
    paths: &'a crate::settings::Paths,
    source: &'a str,
    model: &'a str,
) -> impl Fn(f64, f64) -> Result<Vec<Turn>, String> + 'a {
    move |from: f64, to: f64| {
        let chunk = format!("d{:04}.wav", (from * 10.0) as i64);
        let turns = diar_file_ask(
            tree,
            paths,
            source,
            model,
            &chunk,
            &crate::asr::cut_plan(from, to),
        )?;
        // A window's turns are on its own clock; they move onto the recording's before anyone looks.
        Ok(turns
            .into_iter()
            .map(|turn| Turn {
                start_sample: turn.start_sample + (from * SAMPLE_RATE as f64) as u64,
                end_sample: turn.end_sample + (from * SAMPLE_RATE as f64) as u64,
                speaker_id: turn.speaker_id,
            })
            .collect())
    }
}

/// One diarization request: `chunk` cut with `plan`, uploaded, asked about; the turns are on the cut's own clock.
fn diar_file_ask(
    tree: &Option<Tree>,
    paths: &crate::settings::Paths,
    source: &str,
    model: &str,
    chunk: &str,
    plan: &[String],
) -> Result<Vec<Turn>, String> {
    let note = serde_json::json!({ "audio": chunk, "language": "" });
    // Windows live in `diar/`: `asr::run` clears `asr/` on success, so one left there would outlive every cleanup.
    let dir = match tree {
        Some(tree) => tree.diar_scratch(source),
        None => scratch_dir(),
    };
    write_scratch_at(&dir, chunk, plan, &note)?;
    let out = dir.join(chunk);
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|why| format!("{}: {why}", parent.display()))?;
    }
    let input = tree
        .as_ref()
        .map(|tree| tree.voice16k_wav(source))
        .unwrap_or_else(|| std::path::PathBuf::from(source));
    cut_from(paths, &input, plan, &out)?;
    let bytes = std::fs::read(&out).map_err(|why| format!("{}: {why}", out.display()))?;
    let audio = upload_bytes(tree, paths, chunk, &bytes)?;
    let envelope = task_body(Task::Diarize, model, &audio, "", None);
    let body = dial(
        tree,
        paths,
        Ask {
            step: Task::Diarize.step(),
            job: chunk,
            task: Task::Diarize.task(),
        },
        model,
        &envelope,
    )?;
    diar_answer(&parse_json(&body)?)
}

/// A recording's quiet stretches, measured on the first ask and kept for the second; never when nothing asks.
pub struct QuietStretches {
    program: String,
    wav: std::path::PathBuf,
    measured: std::cell::OnceCell<Vec<crate::asr::Silence>>,
}

impl QuietStretches {
    pub fn new(program: String, wav: std::path::PathBuf) -> Self {
        QuietStretches {
            program,
            wav,
            measured: std::cell::OnceCell::new(),
        }
    }

    pub fn get(&self) -> &[crate::asr::Silence] {
        self.measured.get_or_init(|| {
            crate::separate_media::spans(&self.program, &self.wav).unwrap_or_default()
        })
    }
}

#[allow(clippy::too_many_arguments)]
pub fn transcribe_asr<'a, L>(
    tree: &'a Option<Tree>,
    paths: &'a crate::settings::Paths,
    source: &'a str,
    model: &'a str,
    language: &'a str,
    duration: f64,
    silences: &'a QuietStretches,
    log: &'a mut L,
) -> impl FnOnce() -> Result<WordsDoc, String> + 'a
where
    L: FnMut(&str),
{
    move || {
        let outcome = crate::asr::run(
            tree.as_ref()
                .expect("a session folder to write the chunks into"),
            source,
            duration,
            model,
            language,
            silences.get(),
            asr_ask(tree, paths, source, model, language),
        )?;
        for line in &outcome.logs {
            log(line);
        }
        // §F1.4 S3: every chunk's progress line reaches the sink, or the bar looks stuck.
        for line in &outcome.steps {
            log(line);
        }
        Ok(WordsDoc {
            text: outcome.text,
            words: outcome.words,
        })
    }
}

pub fn separation_body(model: &str, audio: &ServerPath, chunk: &str) -> Value {
    serde_json::json!({
        "model": model,
        "request": { "audio": audio.as_str(), "chunk": chunk },
    })
}

const VOICE_KEYS: [&str; 2] = ["voice", "vocals"];
const REST_KEYS: [&str; 4] = ["rest", "accompaniment", "nonvoice", "instrumental"];

#[derive(Debug)]
pub struct ChunkStems {
    pub voice: Option<usize>,
    pub voices: Vec<ServerPath>,
    pub rests: Vec<ServerPath>,
}

pub fn chunk_stems(body: &Value) -> Result<ChunkStems, String> {
    let reply = answer(body);
    let mut voices: Vec<ServerPath> = Vec::new();
    let mut rests: Vec<ServerPath> = Vec::new();
    let mut voice_index: Option<usize> = None;
    // An explicit failure first, so the server's own sentence reaches the log.
    if reply.get("ok").and_then(Value::as_bool) == Some(false) {
        let why = reply
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("no reason given");
        return Err(format!(
            "the audio.cpp server refused the separation: {why}"
        ));
    }
    let mut named: Vec<(String, ServerPath)> = Vec::new();
    if let Some(list) = reply.get("stems").and_then(Value::as_array) {
        for entry in list {
            let name = ["name", "stem", "track"]
                .iter()
                .filter_map(|key| entry.get(*key).and_then(Value::as_str))
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            let path = ["path", "audio", "file", "url"]
                .iter()
                .filter_map(|key| entry.get(*key).and_then(Value::as_str))
                .next()
                .and_then(ServerPath::from_upload);
            if let Some(path) = path {
                named.push((name, path));
            }
        }
    } else {
        if let Some(map) = reply.as_object() {
            for (key, value) in map {
                if VOICE_KEYS.contains(&key.as_str()) {
                    push_paths(value, &mut voices);
                    continue;
                }
                if REST_KEYS.contains(&key.as_str()) {
                    push_paths(value, &mut rests);
                    continue;
                }
                if let Some(path) = value.as_str().and_then(ServerPath::from_upload) {
                    named.push((key.to_ascii_lowercase(), path));
                }
            }
        }
    }
    for (name, path) in named {
        let speech = name.contains("voice") || name.contains("vocal");
        if speech {
            if voice_index.is_none() {
                voice_index = Some(voices.len());
            }
            voices.push(path);
        } else {
            rests.push(path);
        }
    }
    if voice_index.is_none() {
        voice_index = voices.first().map(|_| 0);
    }
    if voices.is_empty() && rests.is_empty() {
        let looks_silent = reply.get("voice").is_some()
            || reply.get("silence").and_then(Value::as_bool) == Some(true);
        if !looks_silent {
            return Err(format!(
                "the audio.cpp server answered {body} -- no stem paths in it"
            ));
        }
        return Ok(ChunkStems {
            voice: None,
            voices,
            rests,
        });
    }
    Ok(ChunkStems {
        voice: voice_index,
        voices,
        rests,
    })
}

fn push_paths(value: &Value, into: &mut Vec<ServerPath>) {
    match value {
        Value::String(text) => {
            if let Some(path) = ServerPath::from_upload(text) {
                into.push(path);
            }
        }
        Value::Array(items) => {
            for item in items {
                push_paths(item, into);
            }
        }
        _ => {}
    }
}

/// Upload one file and read back the server path through the same door: the timed row and §1's bearer rule.
pub fn upload_bytes(
    tree: &Option<Tree>,
    paths: &crate::settings::Paths,
    name: &str,
    bytes: &[u8],
) -> Result<ServerPath, String> {
    let endpoint = services::endpoint_for(paths, Server::Audio, |env| std::env::var(env).ok());
    let cancelled = crate::cancel_leg::cancel_check_now();
    let payload = bytes;
    let base = server_leg::base_row(Server::Audio, "", Kind::Upload.method(), "", "upload", name);
    let reply = match tree {
        Some(tree) => {
            server_leg::call_dialed(
                tree,
                &base,
                &server_leg::Dial {
                    server: Server::Audio,
                    endpoint: &endpoint,
                    kind: Kind::Upload,
                    job: None,
                    body: Some(payload),
                    filename: Some(name),
                    cancelled: &cancelled,
                    liveness: None,
                    waited_ms: 0,
                    delta: None,
                    budget: None,
                    attempt: 1,
                },
            )
            .1
        }
        None => server_leg::send_named(
            Server::Audio,
            &endpoint,
            Kind::Upload,
            None,
            Some(payload),
            Some(name),
            &cancelled,
        ),
    }?;
    if let Some(refusal) = services::upload_refused(reply.status, &reply.body) {
        return Err(refusal);
    }
    if !reply.ok() {
        return Err(format!(
            "uploading {name} to {} answered {}: {}",
            endpoint.url,
            reply.status,
            trim(&reply.body)
        ));
    }
    let parsed = parse_json(&reply.body)?;
    let path = services::upload_path(&parsed)?;
    ServerPath::from_upload(&path)
        .ok_or_else(|| format!("the upload named {path:?}, which is not a server path"))
}

fn scratch_dir() -> std::path::PathBuf {
    std::env::current_dir().unwrap_or_default().join("scratch")
}

fn write_scratch_at(
    dir: &Path,
    file: &str,
    plan: &[String],
    body: &serde_json::Value,
) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|why| format!("{}: {why}", dir.display()))?;
    let text = format!("{}\n{}\n", plan.join(" "), body);
    std::fs::write(dir.join(format!("{file}.plan")), text)
        .map_err(|why| format!("{}: {why}", dir.join(file).display()))
}

fn read_scratch(
    tree: &Option<Tree>,
    source: &str,
    file: &str,
) -> Result<(Vec<String>, String), String> {
    let dir = match tree {
        Some(tree) => tree.asr_scratch(source),
        None => scratch_dir(),
    };
    let path = dir.join(format!("{file}.plan"));
    let text =
        std::fs::read_to_string(&path).map_err(|why| format!("{}: {why}", path.display()))?;
    let mut lines = text.lines();
    let plan: Vec<String> = lines
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    if plan.is_empty() {
        return Err(format!(
            "{}: no cut arguments in the scratch note",
            path.display()
        ));
    }
    Ok((plan, lines.next().unwrap_or_default().to_string()))
}

fn scratch_folder(
    tree: &Option<Tree>,
    fallback: impl FnOnce(&Tree) -> std::path::PathBuf,
) -> std::path::PathBuf {
    match tree {
        Some(tree) => fallback(tree),
        None => scratch_dir(),
    }
}

fn cut_from(
    paths: &crate::settings::Paths,
    input: &Path,
    plan: &[String],
    out: &Path,
) -> Result<(), String> {
    let mut args = vec!["-i".to_string(), input.to_string_lossy().into_owned()];
    args.extend(plan.iter().cloned());
    args.push("-y".to_string());
    args.push(out.to_string_lossy().into_owned());
    let shown: Vec<&str> = args.iter().map(String::as_str).collect();
    // The ffmpeg Settings names; an empty box means the plain name off PATH.
    let program = ffmpeg_program(paths);
    crate::subprocess::run(&program, &shown, |_| ())?;
    out.exists()
        .then_some(())
        .ok_or_else(|| format!("{program} produced no chunk file at {}", out.display()))
}

/// The configured ffmpeg or the bare name, read per request so a re-typed box takes effect at once.
pub fn ffmpeg_program(paths: &crate::settings::Paths) -> String {
    let configured = crate::settings::read(paths).unwrap_or_default().ffmpeg;
    let trimmed = configured.trim();
    if trimmed.is_empty() {
        return crate::run_stages::FFMPEG.to_string();
    }
    trimmed.to_string()
}

pub fn transcribe_source(
    tree: &Tree,
    paths: &crate::settings::Paths,
    source: &str,
    duration: f64,
    language: &str,
    log: &mut impl FnMut(&str),
) -> Result<crate::transcribe::Passage, String> {
    let conf = crate::settings::read(paths).unwrap_or_default();
    let asr_model = services::asr_model(&conf).to_string();
    let diar_model = services::diar_model(&conf).to_string();
    let endpoint = services::endpoint_for(paths, Server::Audio, |name| std::env::var(name).ok());
    let models = catalog_for_run(&Some(tree.clone()), paths, "align")?;
    let aligners = match crate::align::aligners(&conf.align_model, &endpoint.url, &models) {
        Ok(ids) => ids,
        Err(refusal) => {
            if first_saying(&refusal) {
                log(&refusal);
            }
            Vec::new()
        }
    };
    // align's and the diarizer's lines join `Passage.logs` at the end, so they keep the order they ran in.
    let align_lines: std::rc::Rc<std::cell::RefCell<Vec<String>>> = Default::default();
    let diar_lines: std::rc::Rc<std::cell::RefCell<Vec<String>>> = Default::default();
    // §F1.4 S2/§F1.5 S2: one measure of quiet moves both the ASR's cuts and the aligner's windows, taken if one runs.
    let silences = QuietStretches::new(
        crate::separate_media::program(&conf.ffmpeg),
        tree.voice16k_wav(source),
    );
    let held = Some(tree.clone());
    let silences_ref = &silences;
    let held_ref = &held;
    let align = |doc: &crate::requests::WordsDoc| match aligners.first() {
        None => crate::transcribe::Align::None,
        Some(_) => {
            let chunks = crate::requests::read_chunks(tree, source).unwrap_or_default();
            match crate::align::run(
                tree,
                source,
                duration,
                language,
                silences_ref.get(),
                &chunks,
                &doc.words,
                &doc.text,
                &aligners,
                align_ask(held_ref, paths, source, language),
            ) {
                Ok(outcome) => {
                    let mut held_lines = align_lines.borrow_mut();
                    held_lines.extend(outcome.logs.iter().cloned());
                    held_lines.extend(outcome.steps.iter().cloned());
                    crate::transcribe::Align::Done
                }
                Err(why) => crate::transcribe::Align::Failed(why),
            }
        }
    };
    let mut passage = crate::transcribe::run(
        tree,
        source,
        duration,
        &asr_model,
        align,
        transcribe_asr(
            &held, paths, source, &asr_model, language, duration, &silences, log,
        ),
        diar_scan(&held, paths, source, &diar_model, duration, &diar_lines),
    )?;
    passage.logs.extend(align_lines.borrow().iter().cloned());
    passage.logs.extend(diar_lines.borrow().iter().cloned());
    Ok(passage)
}

/// The lane a source's work is filed under: its file name up to the LAST dot (`.hidden` is a whole name).
pub fn source_lane(path: &str) -> String {
    let base = path.rsplit('/').next().unwrap_or(path);
    match base.rfind('.') {
        Some(at) if at > 0 => base[..at].to_string(),
        _ => base.to_string(),
    }
}

fn parse_json(body: &str) -> Result<Value, String> {
    serde_json::from_str(body).map_err(|_| {
        format!(
            "the audio.cpp server answered something that is not JSON: {}",
            trim(body)
        )
    })
}

fn trim(body: &str) -> String {
    let flat = body.trim().replace('\n', " ");
    if flat.len() > 200 {
        format!("{}…", &flat[..200])
    } else {
        flat
    }
}
