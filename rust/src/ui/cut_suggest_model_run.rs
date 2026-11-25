//! §F2.14 S2b, the live leg: the model mode's cut call, asked from the Cut page's ▶.

use crate::cut_effect_decisions::Candidate;
use crate::cut_suggest;
use crate::cut_suggest_words_run;
use crate::exchanges::{Message, Part, ToolCall};
use crate::layout::Tree;
use crate::llm_request;
use crate::project::Project;
use crate::services::{self, Server};
use crate::settings::{self, Paths};
use crate::suggest;
use crate::timeline;
use crate::tool_loop;
use crate::tools::{self, cutpass, Tool};

/// The step name §8's own lines say (">>> suggest: …"), not the prompt key `cut` (§09 §2).
pub const STEP: &str = "suggest";
pub const PROMPT_KEY: &str = "cut";
/// The bound is `P.eng.llmAttempts`, asked through [`roles::cut_attempts_exhausted`].
pub const FIRST_ATTEMPT: u32 = 1;
pub fn filmed_spans(inputs: &cut_suggest_words_run::Inputs) -> Vec<(f64, f64)> {
    let spoken: Vec<(f64, f64)> = inputs
        .runs
        .iter()
        .map(|run| run.span)
        .chain(inputs.filmed.iter().copied())
        .collect();
    let recordings: Vec<timeline::Recording> = spoken
        .iter()
        .map(|(start, end)| timeline::Recording {
            base: String::new(),
            start: *start,
            end: *end,
        })
        .collect();
    timeline::filmed_runs(&recordings)
}

/// The cut is taken only from a `finish_cut` call.
pub const NOT_FINISHED: &str =
    "finish_cut was never called -- place the segments with add_segment, then call \
     finish_cut, or answer with SEGMENTS";
fn read_answer(plan: &cutpass::Plan, call: &ToolCall) -> Option<String> {
    match call.name.as_str() {
        // The transcript is already in the brief; §3: a problem comes back as a sentence the model can act on.
        "get_lines" | "get_events" => Some(crate::tools::error(&format!(
            "{} is not answered for this job: the lines and events this cut was asked about are already \
             in the brief above",
            call.name
        ))),
        "get_frames" | "get_context" => {
            let frames = frames_of_footage(plan.footage_end());
            let ctx = crate::tool_reads::Context {
                user_context: plan.context(),
                job: crate::roles::Job::ModelCut,
                policy: &[("targetLengthSeconds", plan.target().to_string())],
                lines: &[],
                events: &[],
                frames: &frames,
            };
            crate::tool_reads::dispatch(&ctx, call)
        }
        _ => None,
    }
}

/// Few enough that a read cannot blow the request cap every chat call is checked against (`llm_budget`).
const FRAMES_ANSWER_MAX: usize = 200;

fn frames_of_footage(footage_end: f64) -> Vec<f64> {
    let interval = crate::prepare::MODEL_FRAME_STEP;
    let mut at = 0.0;
    let mut out = Vec::new();
    while at < footage_end && out.len() < FRAMES_ANSWER_MAX {
        out.push(at);
        at += interval;
    }
    out
}

pub fn correction_from(check: &[String], past_end: Option<u32>) -> String {
    format!(
        "That is not a valid cut: {}. Add, drop or move segments and call finish_cut again.",
        crate::ui::cut_suggest_watch::faults(check, past_end)
    )
}

pub fn unreadable(why: &str) -> String {
    format!("{STEP}: {why}")
}

#[derive(Debug, Clone, PartialEq)]
pub struct Landed {
    pub said: String,
    pub log: Vec<String>,
    pub wrote: bool,
    pub segs: Vec<(f64, f64)>,
    pub applied: suggest::Applied,
}

impl Landed {
    fn refused(reason: &str) -> Self {
        Landed {
            said: reason.to_string(),
            log: Vec::new(),
            wrote: false,
            segs: Vec::new(),
            applied: suggest::Applied::default(),
        }
    }

    fn landed_log(log: &[String]) -> String {
        log.first()
            .map(|line| line.trim_start_matches(">>> ").to_string())
            .unwrap_or_default()
    }
}

/// One reading of the session, so §S2a and §S2b cut on the same seconds.
pub fn walk_of(inputs: &cut_suggest_words_run::Inputs) -> suggest::Walk {
    let talked: Vec<(f64, f64)> = inputs.runs.iter().map(suggest::trim_run_to_words).collect();
    let mut snap_points: Vec<(f64, Candidate)> = Vec::new();
    for (start, end) in &talked {
        snap_points.push((*start, Candidate::WordEdge));
        snap_points.push((*end, Candidate::WordEdge));
    }
    for (from, to) in &inputs.silences {
        snap_points.push(((from + to) / 2.0, Candidate::SilenceMidpoint));
    }
    // A picture change is a place to cut only inside a silence, never over talk.
    for at in &inputs.pictures {
        if inputs
            .silences
            .iter()
            .any(|(from, to)| from < at && at < to)
        {
            snap_points.push((*at, Candidate::VisualCut));
        }
    }
    suggest::Walk {
        talked,
        silences: inputs.silences.clone(),
        snap_points,
        marks: inputs.marks.clone(),
        words: inputs
            .runs
            .iter()
            .flat_map(|run| run.words.iter().copied())
            .collect(),
    }
}

/// The last second any kept run reaches; `Plan` answers a segment past it with §3.6's "past the end" fault.
pub fn footage_end(inputs: &cut_suggest_words_run::Inputs) -> f64 {
    filmed_spans(inputs)
        .iter()
        .map(|span| span.1)
        .fold(0.0_f64, f64::max)
}

pub fn gaps_of(inputs: &cut_suggest_words_run::Inputs, end: f64) -> Vec<(f64, f64)> {
    let mut filmed: Vec<(f64, f64)> = filmed_spans(inputs);
    filmed.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut holes: Vec<(f64, f64)> = Vec::new();
    let mut cursor = 0.0;
    for (from, to) in filmed {
        if from > cursor {
            holes.push((cursor, from));
        }
        cursor = cursor.max(to);
    }
    if end > cursor {
        holes.push((cursor, end));
    }
    holes
}

pub fn user_turn_named(
    user_context: &str,
    session_len: f64,
    target: f64,
    session_txt: &str,
    rows: &[String],
) -> String {
    crate::prompt_assembly::user_message(
        user_context,
        "cut",
        &suggest::message_over(
            session_len,
            target,
            suggest::DEAD_AIR_MAX_SECONDS,
            session_txt,
            rows,
        ),
    )
}

pub fn system_message(user_context: &str, paths: Option<&Paths>) -> Option<String> {
    let job = wording(paths, PROMPT_KEY)?;
    let system = wording(paths, "system")?;
    Some(crate::prompt_assembly::system_message(
        &system,
        PROMPT_KEY,
        &job,
        user_context,
        false,
        false,
    ))
}

fn wording(paths: Option<&Paths>, key: &str) -> Option<String> {
    let fallback = crate::prompts::shipped_text(key)?;
    match paths {
        Some(paths) => settings::prompt_text(paths, key, &fallback).ok(),
        None => Some(fallback),
    }
}

pub fn answer_call(plan: &mut cutpass::Plan, call: &ToolCall) -> String {
    if let Some(answer) = read_answer(plan, call) {
        return answer;
    }
    let args: serde_json::Value =
        serde_json::from_str(&call.args).unwrap_or_else(|_| serde_json::json!({}));
    let seconds = |name: &str| -> Option<f64> { args.get(name).and_then(|v| v.as_f64()) };
    match call.name.as_str() {
        "add_segment" => {
            let (Some(start), Some(end)) = (seconds("start"), seconds("end")) else {
                return tools::error(&missing("add_segment", &args, &["start", "end"]));
            };
            plan.add_segment(start, end, why_of(&args))
        }
        "remove_segment" => match seconds("start") {
            Some(start) => plan.remove_segment(start),
            None => tools::error(&missing("remove_segment", &args, &["start"])),
        },
        "set_speed" => {
            let (Some(start), Some(rate)) = (seconds("start"), seconds("rate")) else {
                return tools::error(&missing("set_speed", &args, &["start", "rate"]));
            };
            plan.set_speed(start, rate)
        }
        "cut_status" => plan.status_json(),
        "finish_cut" => plan.finish_cut(),
        other => tools::error(&format!("no such tool: {other}")),
    }
}

fn why_of(args: &serde_json::Value) -> &str {
    args.get("why")
        .and_then(|v| v.as_str())
        .filter(|why| !why.trim().is_empty())
        .unwrap_or("no reason given")
}

fn missing(tool: &str, args: &serde_json::Value, want: &[&str]) -> String {
    let absent: Vec<&str> = want
        .iter()
        .copied()
        .filter(|name| args.get(*name).and_then(|v| v.as_f64()).is_none())
        .collect();
    format!("{tool} needs {} as seconds", absent.join(" and "))
}

pub fn new_plan(
    inputs: &cut_suggest_words_run::Inputs,
    walk: &suggest::Walk,
    end: f64,
    target: f64,
) -> cutpass::Plan {
    cutpass::Plan::new(end, target)
        .with_gaps(gaps_of(inputs, end), inputs.marks.clone())
        .with_silences(walk.silences.clone())
        .with_snap_points(walk.snap_points.iter().map(|(point, _)| *point).collect())
}

pub fn placed(plan: &cutpass::Plan) -> Vec<(f64, f64)> {
    plan.segments().iter().map(|s| (s.start, s.end)).collect()
}

pub fn acceptable(plan: &cutpass::Plan, target: f64) -> bool {
    suggest::whole_cut_problems(&placed(plan), target).is_empty()
}

pub fn past_end_claim(problems: &[String], footage_end: f64) -> Option<u32> {
    let marker = " is past the end of the footage, which runs to ";
    for said in problems {
        let (claim, _) = said.split_once(marker)?;
        let digits: String = claim.chars().filter(|c| c.is_ascii_digit()).collect();
        let claimed: u32 = digits.parse().ok()?;
        if f64::from(claimed) > footage_end {
            return Some(claimed);
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub fn opening(
    system: &str,
    user: &str,
    complaint: Option<&str>,
    note: Option<&str>,
) -> Vec<Message> {
    let mut messages = vec![
        Message {
            role: "system".to_string(),
            parts: vec![Part::Text(system.to_string())],
        },
        Message {
            role: "user".to_string(),
            parts: vec![Part::Text(user.to_string())],
        },
    ];
    if let Some(note) = note {
        messages.push(Message {
            role: "user".to_string(),
            parts: vec![Part::Text(note.to_string())],
        });
    }
    if let Some(complaint) = complaint {
        messages.push(Message {
            role: "user".to_string(),
            parts: vec![Part::Text(complaint.to_string())],
        });
    }
    messages
}

/// `failed`: an ask that got no answer at all (§09 §2 S8), which ends the cut instead of correcting the model.
pub struct Attempt {
    pub finished: bool,
    pub ok: bool,
    pub logs: Vec<String>,
    pub failed: Option<String>,
}

#[allow(clippy::too_many_arguments)] // as `attempt_with_tools`
pub fn attempt_asking<F>(
    system: &str,
    user: &str,
    complaint: Option<&str>,
    note: Option<&str>,
    plan: &mut cutpass::Plan,
    target: f64,
    offered: &[Tool],
    ask: &mut F,
) -> Attempt
where
    F: FnMut(&[Message], &[Tool]) -> Result<tool_loop::Turn, String>,
{
    let messages = opening(system, user, complaint, note);
    // SEGMENTS in the reply is the job's own answer (`prompts/cut.md`): it ends the run with no nudge to call
    // `finish_cut`, and is placed through the same `add_segment` the tools use.
    let mut answered: Option<Vec<(f64, f64)>> = None;
    let mut chunks: Vec<String> = Vec::new();
    let run = tool_loop::run(
        STEP,
        messages,
        offered,
        |conversation, offered| {
            progress_after(0);
            let mut turn = ask(conversation, offered)?;
            // A list too long for one reply comes in chunks: what was written in full is kept and the rest asked
            // for in the same conversation (asked again "with fewer items", it would answer a shorter cut).
            let mut asked: Vec<Message> = conversation.to_vec();
            let mut kept: Vec<(f64, f64)> = Vec::new();
            for chunk in 1..=crate::roles::TOOL_ROUNDS {
                let Some((segments, closed)) = segments_list(&turn.content) else {
                    break;
                };
                let after = kept.last().map_or(f64::NEG_INFINITY, |seg| seg.1);
                let before = kept.len();
                kept.extend(segments.into_iter().filter(|seg| seg.0 >= after));
                if closed || kept.len() == before || chunk == crate::roles::TOOL_ROUNDS {
                    break;
                }
                let end = kept.last().map_or(0.0, |seg| seg.1);
                chunks.push(chunk_log(kept.len(), end));
                asked.push(tool_loop::assistant_turn(&turn));
                asked.push(Message {
                    role: "user".to_string(),
                    parts: vec![Part::Text(rest_of_the_list(kept.len(), end))],
                });
                progress_after(kept.len());
                turn = ask(&asked, offered)?;
            }
            if !kept.is_empty() {
                turn.finish = true;
                answered = Some(kept);
            }
            Ok(turn)
        },
        |call| answer_call(plan, call),
    );
    // The answer's segments are placed only when the tools placed none; one over a join is placed as its filmed pieces.
    if let (Some(segments), true) = (answered, plan.segments().is_empty()) {
        for (start, end) in segments {
            for (from, to) in plan.filmed_pieces(start, end) {
                let _ = plan.add_segment(from, to, "from the answer's SEGMENTS");
            }
        }
    }
    let mut logs = run.logs;
    logs.extend(chunks);
    Attempt {
        finished: matches!(run.outcome, tool_loop::Outcome::Finished { .. }),
        ok: acceptable(plan, target),
        failed: match run.outcome {
            tool_loop::Outcome::Failed(why) => Some(why),
            _ => None,
        },
        logs,
    }
}

pub fn chunk_log(kept: usize, end: f64) -> String {
    format!(
        ">>> {STEP}: the answer ran out of room after {kept} segments (to {}) -- asked for the rest",
        tools::mm_ss(end)
    )
}

pub fn rest_of_the_list(kept: usize, end: f64) -> String {
    format!(
        "Your SEGMENTS answer stopped at the output limit. The first {kept} segments, up to {end} s, are kept. \
         Answer with SEGMENTS holding only the segments after {end} s, the rest of the cut."
    )
}

/// The segments written out in full, and whether the list closed. `None` when the text holds no list.
pub fn segments_list(content: &str) -> Option<(Vec<(f64, f64)>, bool)> {
    let key = "\"segments\"";
    content
        .match_indices(key)
        .find_map(|(at, _)| list_after(&content[at + key.len()..]))
}

fn list_after(text: &str) -> Option<(Vec<(f64, f64)>, bool)> {
    let mut rest = text
        .trim_start()
        .strip_prefix(':')?
        .trim_start()
        .strip_prefix('[')?;
    let mut segments = Vec::new();
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        if rest.starts_with(']') {
            return Some((segments, true));
        }
        let mut items = serde_json::Deserializer::from_str(rest).into_iter::<serde_json::Value>();
        match items.next() {
            Some(Ok(item)) => {
                segments.extend(segment_of(&item));
                rest = &rest[items.byte_offset()..];
            }
            None => return Some((segments, false)),
            Some(Err(why)) if why.is_eof() => return Some((segments, false)),
            Some(Err(_)) => return None,
        }
    }
}

fn segment_of(item: &serde_json::Value) -> Option<(f64, f64)> {
    let number = |key: &str| {
        item.get(key).and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_str().and_then(|text| text.trim().parse().ok()))
        })
    };
    Some((number("start")?, number("end")?))
}

pub const STOPPED: &str = "stopped \u{2014} the cut stands as it was";

pub fn run_model<F>(
    tree: &Tree,
    project: &Project,
    cut: &crate::cut::Cut,
    target: f64,
    paths: Option<&Paths>,
    mut ask: F,
) -> Landed
where
    F: FnMut(&[Message], &[Tool]) -> Result<tool_loop::Turn, String>,
{
    let system = match system_message(&project.context, paths) {
        Some(text) => text,
        None => return Landed::refused(&unreadable("no prompt to ask with")),
    };
    let inputs = cut_suggest_words_run::inputs(tree, project, cut);
    let end = footage_end(&inputs);
    if !suggest::has_target(target) && end <= cutpass::NO_TARGET {
        return Landed::refused(suggest::NO_TIMELINE);
    }
    let walk = walk_of(&inputs);
    let mut rows: Vec<String> = cut
        .segs
        .iter()
        .filter(|scene| scene.ins.is_empty())
        .map(|scene| (crate::cut_cam::scene_row(scene) + 1).to_string())
        .collect();
    rows.sort();
    rows.dedup();
    let user = user_turn_named(
        &project.context,
        end,
        target,
        &read_session_txt(tree),
        &rows,
    );
    let inserts: Vec<crate::cut::Seg> = cut
        .segs
        .iter()
        .filter(|seg| seg.is_insert())
        .cloned()
        .collect();
    let mut logs: Vec<String> = Vec::new();
    let mut previous: Option<Vec<String>> = None;
    let mut call = crate::ui::cut_suggest_watch::Call::new();
    // Read once per run, its reason said once per step. Unset means "find one on PATH" (`web_browser::firefox_path`).
    let firefox = paths
        .and_then(|paths| settings::read(paths).ok())
        .map(|conf| conf.firefox)
        .unwrap_or_default();
    if !crate::llm_web_offer::availability(&firefox).0 {
        call.with_web(false);
    }
    let last_reply = std::cell::RefCell::new(Vec::new());
    start_progress(end);
    let mut watch = watch_reply(&mut ask, &last_reply);
    let filmed = filmed_spans(&inputs);
    // A fresh `Plan` per attempt: a plan carried over would let a refused segment survive into the next answer.
    for number in FIRST_ATTEMPT.. {
        let complaint = previous
            .as_ref()
            .map(|problems| correction_from(problems, past_end_claim(problems, end)))
            .unwrap_or_default();
        let complaint = (!complaint.is_empty()).then_some(complaint.as_str());
        if crate::roles::cut_attempts_exhausted(number) {
            break;
        }
        // §8: the web tools come off after the first rejection.
        let (offered, withdrawn) = call.offer();
        logs.extend(withdrawn);
        if let Some(line) = crate::llm_web_offer::unavailable_log(STEP, &firefox) {
            logs.push(line);
        }
        let mut plan = new_plan(&inputs, &walk, end, target).with_context(&project.context);
        last_reply.borrow_mut().clear();
        // §12: read after `offer`, which marks the sentence as owed.
        let note = call.note_to_model();
        THINKING.with(|thinking| thinking.set(call.thinking()));
        let attempt = attempt_asking(
            &system,
            &user,
            complaint,
            note.as_deref(),
            &mut plan,
            target,
            &offered,
            &mut watch,
        );
        let (finished, ok) = (attempt.finished, attempt.ok);
        logs.extend(attempt.logs);
        // §09 §2 S8: no answer is the server's failure (or ⏹), not the model's: it ends the cut here, said once.
        if let Some(why) = attempt.failed {
            let stopped = crate::llm_retry::stopped_call(&why) || crate::cancel_leg::cancelled();
            let said = if stopped {
                STOPPED.to_string()
            } else {
                logs.push(tool_loop::failed_log(STEP, &why));
                why
            };
            return Landed {
                said,
                log: logs,
                wrote: false,
                segs: Vec::new(),
                applied: suggest::Applied::default(),
            };
        }
        logs.extend(retry_note(&mut call, &last_reply));
        if finished && ok {
            // §8's drop runs before the length is judged, so the walk-back counts what the page ends up with.
            let dropped = cut_suggest::drop_unfilmed(placed(&plan), &filmed);
            if dropped.1 > 0 {
                logs.push(cut_suggest::dropped_log(number, dropped.1));
            }
            if dropped.0.is_empty() {
                continue;
            }
            let applied = suggest::apply(&dropped.0, &inserts, &cut.fx, &walk);
            let said = Landed::landed_log(&applied.log);
            let mut log = std::mem::take(&mut logs);
            log.extend(applied.log.iter().cloned());
            return Landed {
                said,
                log,
                wrote: true,
                segs: applied.segs.clone(),
                applied,
            };
        }
        if call.answered(&replies_text(&last_reply)) {
            call.note_rejected();
        }
        let mut problems = suggest::whole_cut_problems(&placed(&plan), target);
        if !finished {
            // No finish_cut is the fault, named first: otherwise a cut with no target got an empty correction.
            problems.insert(0, NOT_FINISHED.to_string());
        }
        previous = Some(problems);
    }
    logs.push(format!(">>> {STEP}: {}", suggest::NO_VALID_CUT));
    Landed {
        said: suggest::NO_VALID_CUT.to_string(),
        log: logs,
        wrote: false,
        segs: Vec::new(),
        applied: suggest::Applied::default(),
    }
}

pub fn watch_reply<'a, F>(
    ask: &'a mut F,
    seen: &'a std::cell::RefCell<Vec<String>>,
) -> impl FnMut(&[Message], &[Tool]) -> Result<tool_loop::Turn, String> + 'a
where
    F: FnMut(&[Message], &[Tool]) -> Result<tool_loop::Turn, String>,
{
    move |conversation, offered| {
        let turn = ask(conversation, offered)?;
        // Paint the progress whole: the live reading saw it only up to its last 2 s.
        let text = crate::ui::cut_suggest_watch::reply_text(&turn);
        crate::ui::cut_suggest_progress::watch(&live_progress(&text));
        seen.borrow_mut().push(text);
        Ok(turn)
    }
}

fn replies_text(replies: &std::cell::RefCell<Vec<String>>) -> String {
    let mut text = String::new();
    for reply in replies.borrow().iter() {
        text.push_str(reply);
    }
    text
}

fn retry_note(
    call: &mut crate::ui::cut_suggest_watch::Call,
    replies: &std::cell::RefCell<Vec<String>>,
) -> Option<String> {
    call.note_reply_text(&replies_text(replies))
}

/// An unreadable file goes in as an empty timeline, which answers itself.
pub fn read_session_txt(tree: &Tree) -> String {
    std::fs::read_to_string(tree.session_txt()).unwrap_or_default()
}

pub fn dial(
    tree: &Tree,
    model: &str,
    endpoint: &services::Endpoint,
    body: &str,
) -> Result<(String, String), String> {
    let base = crate::server_leg::base_row(Server::Llm, model, "POST", "", STEP, "cut");
    let sent = crate::llm_retry_leg::chat(
        STEP,
        tree,
        &base,
        endpoint,
        body,
        &crate::cancel_leg::cancel_check_now(),
        &crate::ui::window::log_line,
    )?;
    Ok((sent.content_type, sent.body))
}

thread_local! {
    static THINKING: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

pub fn thinking_now() -> bool {
    THINKING.with(std::cell::Cell::get)
}

thread_local! {
    static LIVE: std::cell::RefCell<crate::ui::cut_suggest_watch::Live> = std::cell::RefCell::default();
}

pub fn live_progress(answer: &str) -> crate::ui::cut_suggest_watch::Progress {
    LIVE.with(|live| live.borrow_mut().report(answer))
}

pub fn start_progress(total: f64) {
    LIVE.with(|live| *live.borrow_mut() = crate::ui::cut_suggest_watch::Live::new(total));
}

fn progress_after(kept: usize) {
    LIVE.with(|live| live.borrow_mut().after(kept));
}

pub fn live_ask<'a>(
    tree: &'a Tree,
    conf: &'a settings::Conf,
) -> impl FnMut(&[Message], &[Tool]) -> Result<tool_loop::Turn, String> + 'a {
    let endpoint = services::llm_endpoint(conf);
    let model = conf.model.clone();
    move |conversation: &[Message], offered: &[Tool]| {
        // §2 S5: a refused `tools` field costs a log line and a bare resend, not the whole step.
        let (content_type, reply) = crate::llm_tool_refusal_leg::dial_honouring_refusal(
            STEP,
            &endpoint.url,
            Some(offered),
            &|offer| {
                // §4: thinking on from the prompt table; §8 turns it off after an all-reasoning reply.
                Ok(llm_request::body(
                    STEP,
                    &model,
                    conversation,
                    if thinking_now() {
                        crate::prompts::mode_of("cut")
                    } else {
                        crate::exchanges::Mode::Execute
                    },
                    offer,
                    true,
                )?
                .to_string())
            },
            &|body| dial(tree, &model, &endpoint, body),
            &crate::ui::window::log_line,
        )
        .map_err(|why| format!("{STEP} call to {model}: {why}"))?;
        let parsed =
            llm_request::reply_from(&content_type, &reply).map_err(|why| unreadable(&why))?;
        let finishing = parsed
            .tool_calls
            .iter()
            .any(|call| call.name == Tool::FinishCut.name());
        Ok(tool_loop::Turn {
            content: parsed.content.clone(),
            calls: parsed.tool_calls,
            finish: finishing,
        })
    }
}

pub use crate::ui::cut_suggest_land::session;

pub(crate) struct Press {
    paths: Option<Paths>,
    pub(crate) project: Project,
    pub(crate) cut: crate::cut::Cut,
    recordings: Vec<crate::timeline::Recording>,
}

pub(crate) enum Blocked {
    NoSession,
    Settings(String),
}

pub(crate) fn press_parts() -> Result<(Tree, Press), Blocked> {
    let Some(tree) = session() else {
        return Err(Blocked::NoSession);
    };
    let paths = settings::from_environment();
    if let Some(Err(reason)) = paths.as_ref().map(settings::read) {
        return Err(Blocked::Settings(reason));
    }
    Ok((
        tree,
        Press {
            paths,
            project: crate::ui::window::session_handle().borrow().clone(),
            cut: crate::ui::window::newest_review_cut(),
            recordings: crate::ui::cut_folds::page_recordings(),
        },
    ))
}

pub(crate) fn blocked(why: Blocked) -> Landed {
    match why {
        Blocked::NoSession => Landed::refused(suggest::NO_TIMELINE),
        Blocked::Settings(reason) => Landed::refused(&unreadable(&format!(
            "settings could not be read: {reason}"
        ))),
    }
}

pub fn press() -> Landed {
    let (tree, parts) = match press_parts() {
        Ok(got) => got,
        Err(why) => return blocked(why),
    };
    let conf = match parts.paths.as_ref().map(settings::read) {
        Some(Ok(conf)) => conf,
        _ => settings::Conf::default(),
    };
    let mut ask = live_ask(&tree, &conf);
    finish(&tree, parts, &mut ask)
}

pub(crate) fn ask_on_worker(tree: Tree, parts: Press) -> Landed {
    crate::ui::cut_folds::hold_on_this_thread(parts.recordings.clone());
    crate::exchange_leg::note_run_started();
    let conf = match parts.paths.as_ref().map(settings::read) {
        Some(Ok(conf)) => conf,
        _ => settings::Conf::default(),
    };
    let mut ask = live_ask(&tree, &conf);
    let landed = finish(&tree, parts, &mut ask);
    crate::exchange_leg::note_run_ended();
    landed
}

pub fn target_length_seconds(policy: &crate::project::Policy) -> f64 {
    policy.target_length_seconds.value.max(0.0)
}

fn finish<F>(tree: &Tree, parts: Press, ask: &mut F) -> Landed
where
    F: FnMut(&[Message], &[Tool]) -> Result<tool_loop::Turn, String>,
{
    let landed = run_model(
        tree,
        &parts.project,
        &parts.cut,
        // No derived length means `suggest::target_block` says "NO TARGET LENGTH" and the length complaint drops.
        target_length_seconds(&parts.project.policy),
        parts.paths.as_ref(),
        ask,
    );
    for line in &landed.log {
        crate::ui::window::log_line(line);
    }
    landed
}
