//! F1.7 Describe's request leg (§02-services §2): gathers [`crate::describe`]'s inputs, asks the vision job per chunk
//! of frames, applies the answer's tool calls and writes the rows.

use crate::describe::{self, Speech, Stamp};
use crate::describe_scale;
use crate::exchanges::{Message, Part};
use crate::layout::Tree;
use crate::llm_request;
use crate::roles::Job;
use crate::services::{self, Server};
use crate::settings::{self, Paths};
use crate::textfmt::FrameEvent;
use crate::tool_reads;

use crate::tools::describe::{Batch, MissingReason};
use crate::tools::Tool;

pub const STEP: &str = describe::STEP;

/// One row per footage source with frames; a dial (`program: VISION_TASK`), not a spawn.
pub fn stage(project: &crate::project::Project) -> crate::run_stages::Stage {
    let tasks = project
        .sources
        .iter()
        // The row's place among all the project's rows, as the frames stage numbers it: the clock helpers read it so.
        .enumerate()
        // A clip from elsewhere is not the session's picture: it is not described.
        .filter(|(_, source)| source.footage && !source.clip)
        .map(|(index, source)| {
            crate::run_stages::Task::run_it(
                &format!(
                    "describing {}",
                    crate::audio_task::source_lane(&source.path)
                ),
                crate::run_stages::VISION_TASK,
                vec![source.path.clone(), index.to_string()],
            )
        })
        .collect();
    crate::run_stages::Stage {
        track: crate::runqueue::TRACK_DESCRIBE,
        name: "describe",
        phase: 2,
        of: 2,
        kind: "chunk",
        tasks,
    }
}

pub fn planned_requests(task: &crate::run_stages::Task) -> usize {
    let Some(source) = task.args.first() else {
        return 0;
    };
    match Tree::new(crate::startup::open_dir()) {
        Ok(tree) => describe::planned_requests(&tree, &crate::audio_task::source_lane(source)),
        Err(_) => 0,
    }
}

/// `reached` gets chunks answered and chunks in all, at the start and after every answer (§03-shell §2).
pub fn stage_chunk_reached(
    tree: &Tree,
    paths: &Paths,
    conf: &settings::Conf,
    lane: &str,
    source_index: Option<usize>,
    log: &mut impl FnMut(&str),
    reached: &mut dyn FnMut(usize, usize),
) -> Result<usize, String> {
    let frames_on_disk = describe::frames_on_disk(&tree.frames_dir(lane));
    // S0: an every-frame extraction stops this source before paying for frames; local, not fatal.
    if describe::is_every_frame(&frames_on_disk, describe::GRID) {
        log(&describe::every_frame_refusal(lane));
        return Ok(0);
    }
    let project = crate::project::load(tree.dir()).ok();
    let freq = crate::text_gate::HEARTBEAT_S;
    let index = source_index.unwrap_or(0);
    for (audio, offset) in describe_scale::alongside(project.as_ref(), index) {
        log(&describe::hearing_log(lane, &audio, offset));
    }
    let start = describe_scale::clock_start(project.as_ref(), index);
    describe_scale::ensure(tree, conf, lane, start, &frames_on_disk, log)
        .map_err(|why| format!("{lane}: {why}"))?;
    let picked = describe::picked_for(tree, lane, &frames_on_disk);
    if picked.is_empty() {
        log(&format!(
            ">>> [{lane}] no frames to describe -- the frames folder is empty"
        ));
        return Ok(0);
    }
    let mut answered = 0usize;
    let mut from_cache = 0usize;
    // §02 §1: one request at a time per server.
    let at_once = crate::llm_liveness::in_flight(true, 1);
    // `events.tsv` (the resume marker) and `state.txt` go down in chunk order: workers only ask, answers apply here.
    let context = user_context(tree);
    let plan = describe::chunk_plan(&picked, describe::FRAMES_PER_REQ);
    reached(0, plan.len());
    for round in plan.chunks(at_once.max(1)) {
        let dialled = std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(round.len());
            for start in round {
                let batch = &picked[*start..picked.len().min(*start + describe::FRAMES_PER_REQ)];
                let start_second = picked[*start];
                // Up to the next picked frame, which with the stretching heartbeat is further than one beat away.
                let end = picked
                    .get(*start + describe::FRAMES_PER_REQ)
                    .copied()
                    .unwrap_or(batch.last().copied().unwrap_or(start_second) + freq);
                let batch = batch.to_vec();
                let context = context.clone();
                let page = crate::exchange_leg::row_page_to_share();
                handles.push(scope.spawn(move || {
                    let _page = crate::exchange_leg::share_row_page(page);
                    // Workers buffer their lines (`log` lives on this thread); they are printed in chunk order.
                    let mut said: Vec<String> = Vec::new();
                    let answer = run_chunk(
                        tree,
                        paths,
                        conf,
                        lane,
                        &batch,
                        end,
                        end - batch.last().copied().unwrap_or(start_second),
                        &context,
                        &mut |line| said.push(line.to_string()),
                    );
                    (said, answer)
                }));
            }
            // A dead worker is one chunk's failure; `scope` joins all before the files are written.
            handles
                .into_iter()
                .map(|handle| {
                    handle.join().unwrap_or_else(|_| {
                        (
                            Vec::new(),
                            Err(format!("{lane}: describe: a chunk worker died")),
                        )
                    })
                })
                .collect::<Vec<_>>()
        });
        for (said, answer) in dialled {
            for line in said {
                log(&line);
            }
            let outcome = answer?;
            answered += 1;
            if outcome.cached {
                from_cache += 1;
            }
            reached(answered, plan.len());
        }
    }
    // S7: a recording that went well says nothing; the status line and the bar say where the stage is.
    let _ = from_cache;
    Ok(answered)
}

pub fn run_task(
    task: &crate::run_stages::Task,
    log: &mut impl FnMut(&str),
    reached: &mut dyn FnMut(usize, usize),
) -> Result<(), String> {
    let paths = settings::from_environment()
        .ok_or("nowhere to keep the settings -- neither XDG_CONFIG_HOME nor HOME is set")?;
    let session = crate::startup::open_dir();
    let tree = Tree::new(&session).map_err(|_| {
        format!(
            "{}: not a project folder to describe into",
            session.display()
        )
    })?;
    let source = task
        .args
        .first()
        .cloned()
        .ok_or("the describe row names no source")?;
    let lane = crate::audio_task::source_lane(&source);
    let index: usize = task
        .args
        .get(1)
        .and_then(|text| text.parse().ok())
        .unwrap_or(0);
    let conf = settings::read(&paths).unwrap_or_default();
    stage_chunk_reached(&tree, &paths, &conf, &lane, Some(index), log, reached)?;
    Ok(())
}

/// §F1.7 S3, from `naivepost.json`; absent means no context, never an invented one.
pub(crate) fn user_context(tree: &Tree) -> String {
    crate::project::load(tree.dir())
        .map(|project| project.context)
        .unwrap_or_default()
}

/// `started` is empty on purpose: the door stamps the read time.
fn cache_row(model: &str) -> crate::requests::Request {
    crate::requests::Request {
        started: String::new(),
        run: String::new(),
        step: STEP.to_string(),
        job: "describe".to_string(),
        service: crate::requests::Service::Llm,
        model: model.to_string(),
        kind: "POST".to_string(),
        ..Default::default()
    }
}

/// §6 keys the slot on the model id, so request digest plus model.
struct StoredChunk<'a> {
    key: &'a str,
    model: &'a str,
}

/// Files §10's `cache` row itself ([`describe::cached_reply`] bypasses `llm_cache::read`) before the answer applies.
fn replayed_chunk(
    tree: &Tree,
    stored: &StoredChunk<'_>,
    lane: &str,
    batch: &[f64],
    interval: f64,
    history: &[String],
) -> Option<Result<ChunkAnswer, String>> {
    let cached = describe::cached_reply(tree, stored.key)?;
    crate::request_timing::record_cached(tree, cache_row(stored.model));
    Some(
        apply_and_write(tree, lane, batch, interval, history, &cached)
            .map(|_| ChunkAnswer { cached: true }),
    )
}

/// §F1.7 S2: a chunk whose start row is logged costs no request; `None` when it is still to ask. Only a stored-text
/// read is §10's cache hit.
fn resume_answer(
    tree: &Tree,
    lane: &str,
    rows: &[describe::EventRow],
    batch: &[f64],
    interval: f64,
    history: &[String],
    stored: &StoredChunk<'_>,
) -> Option<Result<ChunkAnswer, String>> {
    if !describe::starts_already_logged(rows, batch, describe::FRAMES_PER_REQ).contains(&0) {
        return None;
    }
    Some(
        match replayed_chunk(tree, stored, lane, batch, interval, history) {
            Some(answered) => answered,
            None => Ok(ChunkAnswer { cached: true }),
        },
    )
}

pub struct ChunkAnswer {
    pub cached: bool,
}

/// Retried up to [`attempts`] times while `finish` reports unanswered frames; the refusal goes into the next message.
#[allow(clippy::too_many_arguments)]
fn run_chunk(
    tree: &Tree,
    paths: &Paths,
    conf: &settings::Conf,
    lane: &str,
    batch: &[f64],
    batch_end: f64,
    interval: f64,
    user_context: &str,
    log: &mut impl FnMut(&str),
) -> Result<ChunkAnswer, String> {
    let changes = describe::read_changes(tree, lane);
    let start = *batch.first().ok_or("an empty batch describes nothing")?;
    let end = batch_end;
    let rows = describe::read_events(tree, lane);
    let history = describe::seed_history(&rows);
    let state = describe::seed_state(describe::read_state(tree, lane).as_deref());
    let speech = speech_in(tree, lane, start, end);
    let mut stamps: Vec<Stamp> = Vec::new();
    let mut previous: Option<f64> = None;
    for at in batch {
        // `previous` walks the batch: with none, `is_new_scene` would mark every frame NEW SCENE.
        stamps.push(Stamp {
            at: *at,
            new_scene: describe::is_new_scene(*at, previous, &changes),
        });
        previous = Some(*at);
    }
    let message = describe::message(user_context, &state, start, end, &history, &speech, &stamps);
    let images = match read_images(tree, lane, batch) {
        Ok(images) => images,
        // An unscaled frame is the ingest step's debt, not a describe failure to retry.
        Err(reason) => return Err(format!("{lane}: {reason}")),
    };
    let key = describe::cache_key(
        &system_message(paths, user_context),
        &message,
        &images,
        &conf.model,
    );
    let stored = StoredChunk {
        key: &key,
        model: &conf.model,
    };
    if let Some(answer) = resume_answer(tree, lane, &rows, batch, interval, &history, &stored) {
        // Silent for both no-wire shapes (F1.7 S7); §10's `cache` row is filed only where stored text was read back.
        return answer;
    }
    let mut refusal: Option<String> = None;
    // A reply that only reads (get_frames, …) is a question, not a failed answer: its answer goes back in the next
    // message and no attempt is spent, up to READ_ROUNDS times.
    let mut attempt = 0;
    let mut reads = 0;
    // Recorded calls survive the round: the next message names the frames still open, and a reply that closes at
    // least one spends no attempt.
    let mut kept: Vec<(String, serde_json::Value)> = Vec::new();
    let mut kept_answers: Vec<(String, String)> = Vec::new();
    // Progress is a frame described that was not before, the cold batch's first frame included.
    let mut covered_before = 0usize;
    while attempt < crate::fix_transcripts::attempts() {
        if let Some(cached) = describe::cached_reply(tree, &key) {
            crate::request_timing::record_cached(tree, cache_row(&conf.model));
            apply_and_write(tree, lane, batch, interval, &history, &cached)?;
            return Ok(ChunkAnswer { cached: true });
        }
        let text = match ask(
            tree,
            paths,
            &conf.model.clone(),
            &message,
            &images,
            refusal.take(),
            user_context,
        ) {
            Ok(body) => body,
            Err(reason) => {
                // A wire failure is not a refusal: asking a missing server again spends an attempt on nothing.
                return Err(format!("{lane}: describe: {reason}"));
            }
        };
        let reply = match llm_request::reply_from(&text.0, &text.1) {
            Ok(reply) => reply,
            Err(reason) => {
                refusal = Some(reason);
                attempt += 1;
                continue;
            }
        };
        let calls = describe::counted_from_one(tool_calls_of(&reply), batch.len());
        // §3.2's shape is tool calls; prose, or calls that record nothing (a bare `finish`), go to the prose floor.
        let records = calls
            .iter()
            .any(|(name, _)| name == "record_event" || name == "set_state");
        if reply.tool_calls.is_empty() || (!records && !reply.content.trim().is_empty()) {
            apply_and_write(tree, lane, batch, interval, &history, &reply.content)?;
            describe::store_reply(tree, &key, &reply.content)?;
            return Ok(ChunkAnswer { cached: false });
        }
        let calls: Vec<(String, serde_json::Value)> = describe::prose_calls(&reply.content, batch)
            .into_iter()
            .chain(calls)
            .collect();
        // Written into the call list before storing, so a cached chunk replays the same reads.
        let mut answered: Vec<(String, String)> = Vec::new();
        for (name, args) in &calls {
            // §3.2's Reads: tools the job's own surface does not answer; unanswered, the retry would blame the model.
            if let Some(answer) = read_answer(tree, lane, user_context, &rows, batch, name, args) {
                log(&format!(">>> {name} answered: {answer}"));
                answered.push((name.clone(), answer));
            }
        }
        kept.extend(calls);
        kept_answers.extend(answered.iter().cloned());
        let mut held = batch_of(batch, interval, &history);
        for (name, args) in &kept {
            describe::apply_tool(&mut held, name, args);
        }
        // `finish` naming the cold batch's first frame is no failure: §04 §6 force-writes `Calm; same view.` there.
        let open: Vec<usize> = held
            .finish()
            .iter()
            .filter(|gap| gap.reason != MissingReason::FirstFrameWithNoHistory)
            .map(|gap| gap.frame)
            .collect();
        if !open.is_empty() {
            let recorded: Vec<(usize, String)> = held
                .events_sorted()
                .iter()
                .map(|event| (event.frame, event.text.clone()))
                .collect();
            let stand_in = held
                .finish()
                .iter()
                .any(|gap| gap.reason == MissingReason::FirstFrameWithNoHistory);
            if !records && !answered.is_empty() && reads < READ_ROUNDS {
                reads += 1;
                // After a partial answer say what is kept too, or the model starts again at FRAME 1.
                refusal = Some(if recorded.is_empty() {
                    read_back(&answered)
                } else {
                    format!(
                        "{}
{}",
                        read_back(&answered),
                        still_open(&open, batch.len(), &recorded, stand_in)
                    )
                });
                continue;
            }
            refusal = Some(still_open(&open, batch.len(), &recorded, stand_in));
            let covered = recorded
                .iter()
                .map(|(frame, _)| *frame)
                .collect::<std::collections::BTreeSet<_>>()
                .len();
            if covered <= covered_before {
                attempt += 1;
            }
            covered_before = covered;
            continue;
        }
        let (calls, answered) = (&kept, &kept_answers);
        let text = serde_json::to_string(&with_results(calls, answered))
            .map_err(|why| format!("tool answer: {why}"))?;
        write_batch(tree, lane, batch, interval, &history, &held)?;
        describe::store_reply(tree, &key, &text)?;
        return Ok(ChunkAnswer { cached: false });
    }
    // Out of attempts: written with what was recorded, the rest stands in, said once, and Prepare goes on. Nothing is
    // cached, so describing again asks again.
    let mut held = batch_of(batch, interval, &history);
    for (name, args) in &kept {
        describe::apply_tool(&mut held, name, args);
    }
    let missing = held
        .finish()
        .iter()
        .filter(|gap| gap.reason != MissingReason::FirstFrameWithNoHistory)
        .count();
    write_batch(tree, lane, batch, interval, &history, &held)?;
    log(&stood_in_log(lane, missing, batch.len(), start));
    Ok(ChunkAnswer { cached: false })
}

pub fn stood_in_log(lane: &str, missing: usize, of: usize, start: f64) -> String {
    format!(
        "!!! [{lane}] describe: {missing} of the {of} frames of the chunk at {start:.1}s got no EVENT in {} attempts -- \
         written as \"same\", Prepare goes on",
        crate::fix_transcripts::attempts()
    )
}

pub const READ_ROUNDS: u32 = 3;

/// The recorded lines word for word (the model sees no earlier reply of its own) and the open frames by number.
/// `stand_in`: the recording's FRAME 1 has no EVENT yet; it is written [`Batch::SAME_WITHOUT_HISTORY`] and said so.
pub fn still_open(
    open: &[usize],
    of: usize,
    recorded: &[(usize, String)],
    stand_in: bool,
) -> String {
    let numbers: Vec<String> = open.iter().map(|frame| format!("FRAME {frame}")).collect();
    let mut out = String::from("these events are recorded and kept, do not record them again:\n");
    for (frame, text) in recorded {
        out.push_str(&format!("FRAME {frame}: {text}\n"));
    }
    if recorded.is_empty() {
        out = String::new();
    }
    out.push_str(&format!(
        "{} of the {of} frames of this batch have no EVENT yet: {}. Call describe_frames with an event for each of these by its number (\"same\" where nothing changed from the frame before), and the state. Every frame is a picture in this message.",
        open.len(),
        numbers.join(", ")
    ));
    if stand_in {
        out.push_str(&format!(
            " FRAME 1, the recording's first picture, stands as \"{}\" without an EVENT, and may have one too.",
            Batch::SAME_WITHOUT_HISTORY
        ));
    }
    out
}

pub fn read_back(answered: &[(String, String)]) -> String {
    let mut out = String::from("you asked to read, and nothing was recorded yet. The answers:\n");
    for (name, answer) in answered {
        out.push_str(&format!("{name} answered: {answer}\n"));
    }
    out.push_str(
        "The frames themselves are the pictures in this message. Now call describe_frames with an event for each FRAME by its number, and the state.",
    );
    out
}

/// §8: the house rules cut to this job's sections, the `describe` wording, and the User Context precedence rule.
pub fn system_message(paths: &Paths, context: &str) -> String {
    crate::prompt_assembly::system_message(
        &wording(paths, "system"),
        "describe",
        &wording(paths, "describe"),
        context,
        false,
        false,
    )
}

/// The shipped file, or the settings copy of it (§04-prepare#6).
pub(crate) fn wording(paths: &Paths, key: &str) -> String {
    let fallback = crate::prompts::shipped_text(key).unwrap_or_default();
    settings::prompt_text(paths, key, &fallback).unwrap_or(fallback)
}

fn ask(
    tree: &Tree,
    paths: &Paths,
    model: &str,
    message: &str,
    images: &[Vec<u8>],
    refusal: Option<String>,
    context: &str,
) -> Result<(String, String), String> {
    let user = match refusal {
        Some(note) => format!("{message}\nThe previous answer was refused: {note}"),
        None => message.to_string(),
    };
    let mut parts = vec![Part::Text(user)];
    for image in images {
        parts.push(Part::Image(llm_request::data_url(image, "image/jpeg")));
    }
    let messages = vec![
        Message {
            role: "system".to_string(),
            parts: vec![Part::Text(system_message(paths, context))],
        },
        Message {
            role: "user".to_string(),
            parts,
        },
    ];
    let offered: Vec<Tool> = crate::tools::offered(Job::Describe);
    // §4: thinking off, read from [`crate::prompts::mode_of`] so it cannot drift from the catalogue. The call is
    // asked for outright: left to the model beside a wording that shows lines, 11 of 42 batches came back short.
    let build = |tools: Option<&[Tool]>| {
        let mut body = llm_request::body(
            STEP,
            model,
            &messages,
            crate::prompts::mode_of(STEP),
            tools,
            true,
        )?;
        if tools.is_some() {
            body["tool_choice"] = serde_json::json!("required");
        }
        Ok(body.to_string())
    };
    build(Some(&offered))?;
    let endpoint = services::llm_endpoint(&settings::read(paths).unwrap_or_default());
    let base = crate::server_leg::base_row(Server::Llm, model, "POST", "", STEP, "describe");
    let cancelled = crate::cancel_leg::cancel_check_now();
    // §2 S5: a server that refused the `tools` field is asked without it, and the prose floor reads the answer.
    let reply = crate::llm_tool_refusal_leg::dial_honouring_refusal(
        STEP,
        &endpoint.url,
        Some(&offered),
        &build,
        &|body: &str| {
            crate::llm_retry_leg::chat(
                STEP,
                tree,
                &base,
                &endpoint,
                body,
                &cancelled,
                &crate::ui::window::log_line,
            )
        },
        &crate::ui::window::log_line,
    )?;
    Ok((reply.content_type, reply.body))
}

/// A missing copy is a hard error: sending three of four pictures would misdate every later event.
fn read_images(tree: &Tree, lane: &str, batch: &[f64]) -> Result<Vec<Vec<u8>>, String> {
    let dir = tree.llm_frames_dir(lane);
    let base = crate::describe_scale::name_base(tree, lane);
    batch
        .iter()
        .map(|at| {
            let name = describe::scaled_name(base, *at);
            let path = dir.join(&name);
            std::fs::read(&path).map_err(|_| {
                format!(
                    "{}: no scaled frame {name} to describe -- the scaling step did not write it",
                    dir.display()
                )
            })
        })
        .collect()
}

/// The words heard over this lane's picture, with times: `words.aligned.json` when the ASR gave none, and for a
/// video hearing another row's sound ([`crate::sync_sound::same_as`]) the carrier's words.
pub fn timed_words(tree: &Tree, lane: &str) -> Vec<crate::requests::Word> {
    let heard = crate::sync_sound::same_as(tree, lane).unwrap_or_else(|| lane.to_string());
    let aligned = crate::requests::read_aligned(tree, &heard)
        .ok()
        .flatten()
        .map(|doc| doc.words)
        .unwrap_or_default();
    if !aligned.is_empty() {
        return aligned;
    }
    crate::requests::read_words(tree, &heard)
        .ok()
        .flatten()
        .map(|doc| doc.words)
        .unwrap_or_default()
}

/// A word at `t` in `other` is heard at `t + shift` over `lane`'s frames ([`describe_scale::lane_clock`]).
fn clock_shift(project: Option<&crate::project::Project>, lane: &str, other: &str) -> f64 {
    if other == lane {
        return 0.0;
    }
    describe_scale::lane_clock(project, other) - describe_scale::lane_clock(project, lane)
}

fn speech_in(tree: &Tree, lane: &str, from: f64, to: f64) -> Speech {
    let words = timed_words(tree, lane);
    let rate = crate::transcribe::SAMPLE_RATE as f64;
    // A video hearing another row's sound hears it on that row's clock.
    let heard = crate::sync_sound::same_as(tree, lane).unwrap_or_else(|| lane.to_string());
    let project = crate::project::load(tree.dir()).ok();
    let shift = clock_shift(project.as_ref(), lane, &heard);
    let lines: Vec<crate::tools::describe::Spoken> = words
        .iter()
        .map(|word| crate::tools::describe::Spoken {
            source: lane.to_string(),
            start: word.start_sample as f64 / rate + shift,
            end: word.end_sample as f64 / rate + shift,
            text: word.word.clone(),
        })
        .collect();
    let window = crate::tools::describe::CTX_WINDOW_SECONDS;
    // Only a window calculator: `speech_around` is §3.2's rule for which words a span hears.
    let batch = Batch::new(from, (to - from).max(0.01), 2);
    let text_of = |line: &crate::tools::describe::Spoken| line.text.clone();
    let during: Vec<String> = batch
        .speech_around(from, to, &lines)
        .into_iter()
        .map(text_of)
        .collect();
    let before: Vec<String> = batch
        .speech_around(from - window, from, &lines)
        .into_iter()
        .rev()
        .take(crate::tools::describe::CTX_SEGS)
        .rev()
        .map(text_of)
        .collect();
    let after: Vec<String> = batch
        .speech_around(to, to + window, &lines)
        .into_iter()
        .take(crate::tools::describe::CTX_SEGS)
        .map(text_of)
        .collect();
    Speech {
        before,
        during,
        after,
    }
}

/// The chunk's frames at their real seconds: [`Batch::new`] spaces frames evenly, so the interval is rebuilt to
/// land `start + i * interval` on each.
fn batch_of(batch: &[f64], interval: f64, history: &[String]) -> Batch {
    let start = batch.first().copied().unwrap_or(0.0);
    let count = batch.len().max(1);
    // Over the whole batch: a one-frame final chunk spans `to` - `from`, not zero.
    let spread = batch.last().copied().unwrap_or(start) - start;
    let step = if count > 1 {
        spread / (count - 1) as f64
    } else {
        interval
    };
    let held = Batch::new(start, step, count);
    if history.is_empty() {
        held
    } else {
        held.with_history()
    }
}

/// The chat protocol has nowhere for per-call tool results, so a multi-call answer is re-asked with the refusal
/// rather than fed back as a round (§3); the stored pair replays through the same `apply_tool`.
/// The reply's calls, a `describe_frames` call spelled as the `record_event` a frame and the `set_state` it
/// holds: the shape the batch applies and a cached chunk replays.
fn tool_calls_of(reply: &llm_request::Reply) -> Vec<(String, serde_json::Value)> {
    let whole = Tool::DescribeFrames.name();
    let mut calls = Vec::new();
    for call in &reply.tool_calls {
        let args: serde_json::Value =
            serde_json::from_str(&call.args).unwrap_or_else(|_| serde_json::json!({}));
        if call.name != whole {
            calls.push((call.name.clone(), args));
            continue;
        }
        for event in llm_request::list_argument(&args, "events") {
            calls.push(("record_event".to_string(), event));
        }
        if let Some(state) = args.get("state").filter(|state| state.is_string()) {
            calls.push((
                "set_state".to_string(),
                serde_json::json!({ "text": state }),
            ));
        }
    }
    calls
}

/// §3.2's four reads, with this chunk's rows and frame seconds; `None` when the call belongs to `apply_tool`.
pub fn read_answer(
    tree: &Tree,
    lane: &str,
    user_context: &str,
    rows: &[describe::EventRow],
    batch: &[f64],
    name: &str,
    args: &serde_json::Value,
) -> Option<String> {
    if name == "speech_around" {
        return Some(speech_answer(tree, lane, args));
    }
    // `EventRow` has no end; a read takes the next row's start as the end.
    let events: Vec<FrameEvent> = rows
        .iter()
        .enumerate()
        .map(|(index, row)| FrameEvent {
            start: row.at,
            end: rows.get(index + 1).map(|next| next.at).unwrap_or(row.at),
            text: row.text.clone(),
        })
        .collect();
    let asked = crate::exchanges::ToolCall {
        name: name.to_string(),
        args: args.to_string(),
        result: String::new(),
    };
    let ctx = tool_reads::Context {
        user_context,
        job: Job::Describe,
        policy: &[],
        lines: &[],
        events: &events,
        frames: batch,
    };
    tool_reads::dispatch(&ctx, &asked)
}

/// `apply_and_write` reads only `0`/`1`, so the `result` field costs a replay nothing.
fn with_results(
    calls: &[(String, serde_json::Value)],
    answered: &[(String, String)],
) -> Vec<serde_json::Value> {
    calls
        .iter()
        .map(|(name, args)| {
            let answer = answered
                .iter()
                .find(|(asked, _)| asked == name)
                .map(|(_, answer)| answer.clone());
            serde_json::json!({ "0": name, "1": args, "result": answer })
        })
        .collect()
}

/// §3.2: every line spoken in that stretch from every recording; describe runs before `session.tsv` is merged.
fn speech_answer(tree: &Tree, lane: &str, args: &serde_json::Value) -> String {
    let number = |key: &str| -> Option<f64> {
        match args.get(key)? {
            serde_json::Value::Number(n) => n.as_f64(),
            serde_json::Value::String(text) => text.trim().parse().ok(),
            _ => None,
        }
    };
    let (Some(from), Some(to)) = (number("from"), number("to")) else {
        return crate::tools::error("speech_around needs \"from\" and \"to\" session seconds");
    };
    let (from, to) = if from <= to { (from, to) } else { (to, from) };
    let rate = crate::transcribe::SAMPLE_RATE as f64;
    let project = crate::project::load(tree.dir()).unwrap_or_default();
    let mut hits: Vec<(f64, f64, String, String)> = Vec::new();
    for source in &project.sources {
        let other = crate::audio_task::source_lane(&source.path);
        // A row that hears another's sound has no words of its own: its carrier answers for them, once.
        if crate::sync_sound::same_as(tree, &other).is_some() {
            continue;
        }
        let shift = clock_shift(Some(&project), lane, &other);
        for word in timed_words(tree, &other) {
            let (start, end) = (
                word.start_sample as f64 / rate + shift,
                word.end_sample as f64 / rate + shift,
            );
            if start < to && end > from {
                hits.push((start, end, other.clone(), word.word.clone()));
            }
        }
    }
    hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
    let rows: Vec<String> = hits
        .iter()
        .map(|(start, end, source, text)| {
            format!(
                "{}\t{source}\t{text}",
                crate::fix_transcripts::stamp_span(*start, *end)
            )
        })
        .collect();
    if rows.is_empty() {
        // "Nobody spoke there" said out loud: an empty list cannot tell that from "no words file yet".
        crate::ui::window::log_line(&format!(
            ">>> {lane}: speech_around found nothing between {from:.1}s and {to:.1}s"
        ));
    }
    crate::tools::ok(&serde_json::json!({"from": from, "to": to, "lines": rows}))
}

/// Returns the frames still missing (0 when the answer was complete).
fn apply_and_write(
    tree: &Tree,
    lane: &str,
    batch: &[f64],
    interval: f64,
    history: &[String],
    reply: &str,
) -> Result<usize, String> {
    let calls: Vec<(String, serde_json::Value)> =
        match serde_json::from_str::<Vec<serde_json::Value>>(reply) {
            Ok(stored) => stored.iter().filter_map(stored_call).collect(),
            Err(_) => describe::prose_calls(reply, batch),
        };
    let mut held = batch_of(batch, interval, history);
    for (name, args) in &calls {
        describe::apply_tool(&mut held, name, args);
    }
    write_batch(tree, lane, batch, interval, history, &held)
}

/// `{"0": name, "1": args, "result": …}` as [`with_results`] files it, or a bare `[name, args]` pair.
fn stored_call(entry: &serde_json::Value) -> Option<(String, serde_json::Value)> {
    let (name, args) = match entry {
        serde_json::Value::Array(pair) => (pair.first()?, pair.get(1)?),
        serde_json::Value::Object(_) => (entry.get("0")?, entry.get("1")?),
        _ => return None,
    };
    Some((name.as_str()?.to_string(), args.clone()))
}

/// §F1.7 S6, after every chunk; an unmentioned frame reaches the file as `same`.
fn write_batch(
    tree: &Tree,
    lane: &str,
    batch: &[f64],
    interval: f64,
    history: &[String],
    held: &Batch,
) -> Result<usize, String> {
    let rows = describe::events_rows(
        batch,
        held.events(),
        !history.is_empty(),
        batch.last().copied().unwrap_or(0.0) + interval,
    );
    let missing = batch.len().saturating_sub(rows.len());
    if missing > 0 {
        // An incomplete answer leaves both files alone: a half-written `events.tsv` would read as a resumed chunk.
        return Ok(missing);
    }
    // The state goes with the rows: a cleared state is itself an answer (§S6). A failed write stops the stage.
    describe::write_chunk(tree, lane, &rows, held.state())
        .map_err(|why| format!("[{lane}] describe: could not write this chunk's rows -- {why}"))?;
    Ok(0)
}
