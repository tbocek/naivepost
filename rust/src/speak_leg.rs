//! F4.4's wire: the three audio.cpp calls one spoken line needs; every rule is [`crate::narrate_tts`]'s.
//! Settings are re-read on every call (§02-services §1); a down server is an `Err` naming the address tried.

use crate::bodies::ServerPath;
use crate::layout::Tree;
use crate::narrate_tts::{self, Outcome};
use crate::requests::Request as TimedRow;
use crate::server_leg::{self, Dial};
use crate::services::{self, Endpoint, Kind, Server};
use crate::settings::{self, Conf};
use crate::voice_ref;

pub const STEP: &str = "speak";

pub const JOB: &str = "narrate";

fn current_conf() -> Conf {
    settings::from_environment()
        .and_then(|paths| settings::read(&paths).ok())
        .unwrap_or_default()
}

fn endpoint(conf: &Conf) -> Endpoint {
    services::audio_endpoint(conf, |name| std::env::var(name).ok())
}

/// Timed and recorded in `requests.tsv`; ⏹ ends the wait (§02-services §1).
fn ask(
    tree: &Tree,
    base: &TimedRow,
    endpoint: &Endpoint,
    kind: Kind,
    filename: Option<&str>,
    body: Option<&[u8]>,
) -> Result<server_leg::Sent, String> {
    let cancelled = crate::cancel_leg::cancel_check_now();
    server_leg::call_dialed(
        tree,
        base,
        &Dial {
            server: Server::Audio,
            endpoint,
            kind,
            job: None,
            body,
            filename,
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

/// S2: `/health`, then `/v1/models`, asked live (health alone passes a server with only step-1 models).
pub fn health(tree: &Tree) -> Result<Vec<services::AudioModel>, String> {
    let conf = current_conf();
    let endpoint = endpoint(&conf);
    ask(
        tree,
        &row("health", ""),
        &endpoint,
        Kind::Health,
        None,
        None,
    )?;
    let models = ask(
        tree,
        &row("models", ""),
        &endpoint,
        Kind::ListModels,
        None,
        None,
    )?;
    Ok(services::parse_models(&models.body))
}

/// S3, every line (a server path dies with a restart): bytes, not a path, since audio.cpp sees only its container.
pub fn upload_reference(tree: &Tree) -> Result<ServerPath, String> {
    let conf = current_conf();
    let endpoint = endpoint(&conf);
    let reference = tree.voice_ref_wav();
    let bytes =
        std::fs::read(&reference).map_err(|why| format!("{}: {why}", reference.display()))?;
    let name = reference
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "voice_ref.wav".to_string());
    let reply = ask(
        tree,
        &row("upload", "voice_ref.wav"),
        &endpoint,
        Kind::Upload,
        Some(&name),
        Some(&bytes),
    )?;
    if let Some(refusal) = services::upload_refused(reply.status, &reply.body) {
        return Err(refusal);
    }
    if reply.status != 200 {
        return Err(format!(
            "uploading {name} to {} answered {}: {}",
            endpoint.url,
            reply.status,
            trim(&reply.body)
        ));
    }
    let parsed: serde_json::Value = serde_json::from_str(&reply.body).map_err(|_| {
        format!(
            "audio.cpp took {name} but answered something that is not JSON: {}",
            trim(&reply.body)
        )
    })?;
    let path = services::upload_path(&parsed)?;
    ServerPath::from_upload(&path)
        .ok_or_else(|| format!("the upload named {path:?}, which is not a server path"))
}

/// Dialled by hand, not through `server_leg::send`: a wav is binary and `Sent.body` is a `String`.
pub fn speech_call(
    tree: &Tree,
    endpoint: &Endpoint,
    body: &serde_json::Value,
) -> Result<(u16, Vec<u8>), String> {
    if crate::cancel_leg::cancelled() {
        return Err("speech: cancelled before sending".to_string());
    }
    let url = format!(
        "{}{}",
        endpoint.url.trim_end_matches('/'),
        Kind::Speech.path(None)
    );
    // ⏹ reaches the synthesis on the wire (F0.3 S3), so audio.cpp does not keep speaking for nobody.
    let agent = server_leg::agent_letting_go(std::sync::Arc::new(crate::cancel_leg::cancelled));
    let builder = agent
        .post(&url)
        .config()
        .timeout_connect(Some(server_leg::CONNECT_TIMEOUT))
        // `Kind::Speech` has no ceiling (a long line is long work, §1); only the connect is bounded.
        .timeout_global(services::timeout_for(Kind::Speech))
        .http_status_as_error(false)
        .build();
    let builder = match services::authorization(&endpoint.key) {
        Some(bearer) => builder.header("Authorization", bearer),
        None => builder,
    };
    let payload = body.to_string();
    let model = body
        .get("model")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string();
    // Take the server before the socket opens (§02 §1), or syntheses queue inside audio.cpp unseen.
    let (slot, waited) =
        match crate::slot_gate::hold(&endpoint.url, "speech", &|| crate::cancel_leg::cancelled()) {
            Ok(got) => got,
            // ⏹ while waiting for the server: nothing went out, so a refusal, not a server failure.
            Err(crate::slot_gate::Wait::Cancelled) => {
                return Err("speech: cancelled before sending".to_string())
            }
        };
    let base = row("speech", &model);
    let attempt = crate::request_timing::next_attempt(None);
    let started_ms = epoch_ms();
    let mut timer =
        crate::request_timing::Timer::queued((waited * 1000.0).round() as i64, started_ms);
    // One writer for the row however the dial ended: §09 §10 files even a request that died.
    let landed =
        |timer: &crate::request_timing::Timer, outcome: crate::requests::Outcome, got: i64| {
            let mut row = base.clone();
            row.sent_bytes = Some(payload.len() as i64);
            row.received_bytes = Some(got);
            crate::request_timing::stamp_run(&mut row);
            let _ = crate::requests::record(
                tree,
                &crate::request_timing::finish_row(&row, timer, outcome, attempt),
            );
        };
    let response = match builder.send(payload.clone()) {
        Ok(response) => response,
        Err(why) => {
            timer.finished(epoch_ms());
            drop(slot);
            if crate::cancel_leg::cancelled() {
                landed(&timer, crate::requests::Outcome::Cancelled, 0);
                return Err(server_leg::stopped_on_the_wire("speech"));
            }
            landed(&timer, crate::requests::Outcome::Error(why.to_string()), 0);
            return Err(format!("audio.cpp ({url}) is not answering: {why}"));
        }
    };
    let status = response.status().as_u16();
    let mut reader = response.into_body().into_reader();
    let mut bytes = Vec::new();
    match std::io::Read::read_to_end(&mut reader, &mut bytes) {
        Ok(_) => timer.first_byte(started_ms),
        Err(_) if crate::cancel_leg::cancelled() => {
            timer.finished(epoch_ms());
            drop(slot);
            landed(
                &timer,
                crate::requests::Outcome::Cancelled,
                bytes.len() as i64,
            );
            return Err(server_leg::stopped_on_the_wire("speech"));
        }
        Err(why) => {
            timer.finished(epoch_ms());
            drop(slot);
            landed(
                &timer,
                crate::requests::Outcome::Error(format!("mid-reply: {why}")),
                bytes.len() as i64,
            );
            return Err(format!("audio.cpp died mid-reply at {url}: {why}"));
        }
    }
    timer.finished(epoch_ms());
    // The hold covers the call only, so the slot goes back before the bytes are read (§4).
    drop(slot);
    let outcome = if (200..300).contains(&status) {
        crate::requests::Outcome::Ok
    } else {
        crate::requests::Outcome::Error(format!("{status}"))
    };
    landed(&timer, outcome, bytes.len() as i64);
    if crate::cancel_leg::cancelled() {
        return Err("speech: cancelled mid-reply".to_string());
    }
    Ok((status, bytes))
}

/// F4.4 for one line over the real wire; every rule is [`narrate_tts::speak_line`]'s.
pub fn speak(
    tree: &Tree,
    text: &str,
    emotion: &str,
    seed: u32,
    key: &str,
    project_language: &str,
) -> Outcome {
    hold_tree(tree);
    // S1 before any dial: with no reference a health check would be two requests for an unspeakable line.
    if let Some(problem) = narrate_tts::reference_problem(tree) {
        // F4.6 S1: a missing reference is built here first; only a failed build refuses.
        match build_missing_reference(tree) {
            Ok(built) => {
                for line in &built.said {
                    crate::ui::window::log_line(line);
                }
                crate::ui::window::log_line(&voice_ref::built_log(&built, &source_file_name(tree)));
            }
            Err(why) => {
                crate::ui::window::log_line(&why);
                return Outcome::Refused(problem);
            }
        }
    }
    let conf = current_conf();
    let model = services::tts_model(&conf).to_string();
    let dial = endpoint(&conf);
    let models = match health(tree) {
        Ok(models) => models,
        Err(why) => return Outcome::Refused(why),
    };
    narrate_tts::speak_line(
        tree,
        text,
        emotion,
        seed,
        key,
        project_language,
        true,
        &models,
        &model,
        upload_reference,
        move |body| speech_call(tree, &dial, body),
    )
}

const MIN_REFERENCE_SECONDS: f64 = 0.1;

pub fn build_missing_reference(tree: &Tree) -> Result<voice_ref::Built, String> {
    // A press that changes the takes, the voice or the pitch while ffmpeg runs makes this build stale.
    loop {
        let turn = crate::narrate_data::reference_turn();
        let built = cut_reference(tree);
        if crate::narrate_data::reference_turn() == turn {
            if built.is_err() {
                crate::narrate_data::drop_reference(tree, false);
            }
            return built;
        }
        crate::narrate_data::drop_reference(tree, false);
    }
}

fn cut_reference(tree: &Tree) -> Result<voice_ref::Built, String> {
    let source = voice_source(tree)?;
    let lane = source_lane(&source);
    let turns = speaker_turns(tree, &lane);
    let words = transcript_words(tree, &lane);
    let conf = current_conf();
    let ffmpeg = ffmpeg_program(&conf);
    if voice_ref::voice_slot(tree).is_none() && !voice_ref::has_picked_takes(tree, &source) {
        let built = voice_ref::build(
            tree,
            &source,
            &ffmpeg,
            crate::narrate_data::read_pitch(tree),
        )?;
        return Ok(built);
    }
    let built = voice_ref::recut_for_voice(
        tree,
        &ffmpeg,
        &source,
        &turns,
        |from, until| words_in(&words, from, until),
        |from, until| word_span(&words, from, until),
    )?;
    // ffmpeg answers success for seconds past a recording's end, leaving a file with no sound.
    if voice_ref::wav_seconds(&built.served).is_some_and(|seconds| seconds < MIN_REFERENCE_SECONDS)
    {
        return Err(format!(
            "{source} has no sound in the seconds picked for this voice"
        ));
    }
    Ok(built)
}

/// Earliest line start to latest line end fully inside the window; `None` when no words fall there.
pub fn word_span(lines: &[(f64, f64, usize)], from: f64, until: f64) -> Option<(f64, f64)> {
    let mut span: Option<(f64, f64)> = None;
    for (start, end, _) in lines.iter().filter(|(s, e, _)| *s >= from && *e <= until) {
        let (first, last) = span.get_or_insert((*start, *end));
        *first = first.min(*start);
        *last = last.max(*end);
    }
    span
}

fn source_file_name(tree: &Tree) -> String {
    voice_source(tree)
        .ok()
        .map(|path| {
            std::path::Path::new(&path)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or(path)
        })
        .unwrap_or_else(|| "the tagged recording".to_string())
}

fn voice_source(tree: &Tree) -> Result<String, String> {
    let Some(slot) = voice_ref::voice_slot(tree) else {
        let voice = crate::narrate_data::read_voice(tree);
        let folder = crate::ui::narrate_voices::voices_folder();
        let file = folder.join(&voice);
        return if file.is_file() {
            Ok(file.display().to_string())
        } else {
            Err(format!(
                "voice {voice} is no longer in {} \u{2014} pick another",
                folder.display()
            ))
        };
    };
    let project =
        crate::project::load(tree.dir()).map_err(|_| voice_ref::nothing_tagged(slot as usize))?;
    let written = crate::sources::narrator_of(&project, slot)
        .ok_or_else(|| voice_ref::nothing_tagged(slot as usize))?;
    let root = std::env::current_dir().unwrap_or_default();
    Ok(crate::layout::resolve(&root, tree.dir(), written)
        .display()
        .to_string())
}

fn source_lane(source: &str) -> String {
    std::path::Path::new(source)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| source.to_string())
}

/// `turns.json` stores samples of the 16 kHz mono file (§6); no file is no turns.
fn speaker_turns(tree: &Tree, lane: &str) -> Vec<(f64, f64, u32)> {
    const PREPARED_RATE: f64 = 16_000.0;
    let Ok(turns) = crate::requests::read_turns(tree, lane) else {
        return Vec::new();
    };
    turns
        .iter()
        .map(|turn| {
            (
                turn.start_sample as f64 / PREPARED_RATE,
                turn.end_sample as f64 / PREPARED_RATE,
                turn.speaker_id,
            )
        })
        .collect()
}

fn transcript_words(tree: &Tree, lane: &str) -> Vec<(f64, f64, usize)> {
    for path in [
        tree.transcript_fixed_tsv(lane),
        tree.transcript_tsv(lane),
        tree.commentary_fixed_tsv(lane),
    ] {
        if let Ok(lines) = crate::textfmt::read_lines(&path) {
            return lines
                .iter()
                .map(|line| (line.start, line.end, line.text.split_whitespace().count()))
                .collect();
        }
    }
    Vec::new()
}

fn words_in(lines: &[(f64, f64, usize)], from: f64, until: f64) -> usize {
    lines
        .iter()
        .filter(|(start, end, _)| *start >= from && *end <= until)
        .map(|(_, _, count)| *count)
        .sum()
}

fn ffmpeg_program(conf: &settings::Conf) -> String {
    if conf.ffmpeg.trim().is_empty() {
        "ffmpeg".to_string()
    } else {
        conf.ffmpeg.clone()
    }
}

thread_local! {
    static SPEAK_TREE: std::cell::RefCell<Option<Tree>> = const { std::cell::RefCell::new(None) };
}

pub fn hold_tree(tree: &Tree) {
    SPEAK_TREE.with(|cell| *cell.borrow_mut() = Some(tree.clone()));
}

fn row(kind: &str, model: &str) -> TimedRow {
    server_leg::base_row(Server::Audio, model, kind, "", STEP, JOB)
}

fn trim(body: &str) -> String {
    let one = body.trim();
    if one.chars().count() > 200 {
        let cut: String = one.chars().take(200).collect();
        format!("{cut}…")
    } else {
        one.to_string()
    }
}

fn epoch_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_millis() as i64)
        .unwrap_or_default()
}
