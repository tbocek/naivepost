//! F1.10 S3's live half: builds §F1.10's two messages, dials the LLM and hands the reply to
//! [`crate::joins::answer_join`]; a down server is a refusal and the video keeps the stumble.

use crate::cancel_leg;
use crate::clip_pass_ask::wording;
use crate::exchanges::Message;
use crate::joins::{self, Outcome};
use crate::layout::Tree;
use crate::llm_cache;
use crate::llm_request;
use crate::project::Project;
use crate::requests::{Request, Service};
use crate::roles::Job;
use crate::seam_retries::{self, Asking};
use crate::services;
use crate::settings::{self, Conf};
use crate::tools::textedit::{Join, SEAM_REACH_WORDS};
use crate::tools::Tool;
use crate::word_list::Word;

#[derive(Debug, Clone, PartialEq)]
pub struct Answered {
    pub outcome: Outcome,
    /// `false` only when a retry is still worth making.
    pub settled: bool,
    pub reply: String,
    /// Failed at the server, not the answer: not asked again (`seam_retries` counts refused answers only).
    pub failed: bool,
    /// From `cache/llm/textedit` (§6's "M from the cache"); a cached reply looks identical.
    pub from_cache: bool,
}

/// `attempt` (0-based) selects the cache slot ([`seam_retries::ask_slot`]), so a retry is not served the reply
/// just refused; §6 keys on the exact request, so an edited prompt misses.
#[allow(clippy::too_many_arguments)]
pub fn ask(
    tree: &Tree,
    user_context: &str,
    k: usize,
    n: usize,
    wide: &str,
    before: &[String],
    after: &[String],
    attempt: u32,
    refused: Option<&str>,
    cancelled: &dyn Fn() -> bool,
) -> Answered {
    let conf = match settings::from_environment().as_ref().map(settings::read) {
        Some(Ok(conf)) => conf,
        Some(Err(reason)) => {
            // An unreadable settings file is reported like a down server, rather than dialling a guessed address.
            return Answered {
                outcome: Outcome::Refused(format!("settings could not be read: {reason}")),
                settled: true,
                reply: String::new(),
                failed: true,
                from_cache: false,
            };
        }
        None => Conf::default(),
    };
    ask_at(
        tree,
        &conf,
        user_context,
        k,
        n,
        wide,
        before,
        after,
        attempt,
        refused,
        cancelled,
    )
}

/// The answer is marked a second look ([`joins::marked_second_look`]) before it is judged and cached, so it stands.
#[allow(clippy::too_many_arguments)]
pub fn ask_looking_again(
    tree: &Tree,
    user_context: &str,
    k: usize,
    n: usize,
    wide: &str,
    before: &[String],
    after: &[String],
    attempt: u32,
    refused: Option<&str>,
    cancelled: &dyn Fn() -> bool,
) -> Answered {
    let conf = settings::from_environment()
        .as_ref()
        .and_then(|paths| settings::read(paths).ok())
        .unwrap_or_default();
    ask_with(
        tree,
        &conf,
        user_context,
        (k, n),
        (wide, before, after),
        attempt,
        refused,
        cancelled,
        true,
    )
}

/// Filed as final, marked a second look, so the next run applies it without asking.
fn file_answer(
    tree: &Tree,
    user_context: &str,
    (k, n): (usize, usize),
    (wide, before, after): (&str, &[String], &[String]),
    reply: &str,
) {
    let model = settings::from_environment()
        .as_ref()
        .and_then(|paths| settings::read(paths).ok())
        .unwrap_or_default()
        .model;
    let system = join_system(user_context);
    let first = joins::request(user_context, k, n, wide, before, after, None);
    let parts = seam_parts(&system, &first, &model, 0);
    llm_cache::store(tree, joins::KEY, &parts, &joins::marked_second_look(reply));
}

/// A join refused on every try is filed as kept, so the next run asks nothing; a call that never reached the model
/// ([`Answered::failed`]) is asked again.
#[allow(clippy::too_many_arguments)]
pub fn keep_for_good(
    tree: &Tree,
    user_context: &str,
    k: usize,
    n: usize,
    wide: &str,
    before: &[String],
    after: &[String],
) {
    let model = settings::from_environment()
        .as_ref()
        .and_then(|paths| settings::read(paths).ok())
        .unwrap_or_default()
        .model;
    let system = join_system(user_context);
    let first = joins::request(user_context, k, n, wide, before, after, None);
    let parts = seam_parts(&system, &first, &model, 0);
    llm_cache::store(
        tree,
        joins::KEY,
        &parts,
        r#"{"drop_before":"","drop_after":""}"#,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn ask_at(
    tree: &Tree,
    conf: &Conf,
    user_context: &str,
    k: usize,
    n: usize,
    wide: &str,
    before: &[String],
    after: &[String],
    attempt: u32,
    refused: Option<&str>,
    cancelled: &dyn Fn() -> bool,
) -> Answered {
    ask_with(
        tree,
        conf,
        user_context,
        (k, n),
        (wide, before, after),
        attempt,
        refused,
        cancelled,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
fn ask_with(
    tree: &Tree,
    conf: &Conf,
    user_context: &str,
    (k, n): (usize, usize),
    (wide, before, after): (&str, &[String], &[String]),
    attempt: u32,
    refused: Option<&str>,
    cancelled: &dyn Fn() -> bool,
    second_look: bool,
) -> Answered {
    let model = conf.model.clone();
    let system = join_system(user_context);
    let user = joins::request(user_context, k, n, wide, before, after, refused);
    let parts = seam_parts(&system, &user, &model, attempt);
    if let Some(cached) = llm_cache::read(tree, joins::KEY, &parts) {
        let outcome = judge(&cached, before, after);
        crate::request_timing::record_cached(tree, base_row(&model));
        return Answered {
            outcome,
            settled: true,
            reply: cached,
            failed: false,
            from_cache: true,
        };
    }
    let failed = |reason: String| Answered {
        outcome: Outcome::Refused(reason),
        settled: true,
        reply: String::new(),
        failed: true,
        from_cache: false,
    };
    let base = base_row(&model);
    let endpoint = services::llm_endpoint(conf);
    let conversation = crate::clip_pass_ask::two_messages(&system, &user);
    // §09 §2 S5: a server that refuses the `tools` field is asked again without it, and answers in its text.
    let sent = crate::llm_tool_refusal_leg::dial_honouring_refusal(
        joins::STEP,
        &endpoint.url,
        Some(&crate::tools::offered(Job::Joins)),
        // No model: asking again answers the same, so this settles.
        &|tools| Ok(chat_body_with(&model, &conversation, tools)?.to_string()),
        // A transport failure is not a refusal: not retried against a missing server, and nothing is cached.
        &|body| {
            crate::llm_retry_leg::chat(
                joins::STEP,
                tree,
                &base,
                &endpoint,
                body,
                cancelled,
                &crate::ui::window::log_line,
            )
        },
        &crate::ui::window::log_line,
    );
    let sent = match sent {
        Ok(sent) => sent,
        Err(reason) => return failed(reason),
    };
    let reply = answer_of(&sent.content_type, &sent.body);
    let reply = if second_look {
        joins::marked_second_look(&reply)
    } else {
        reply
    };
    let outcome = judge(&reply, before, after);
    if outcome.usable() {
        let first = joins::request(user_context, k, n, wide, before, after, None);
        let first = seam_parts(&system, &first, &model, 0);
        llm_cache::store(tree, joins::KEY, &first, reply.as_str());
    }
    Answered {
        outcome,
        settled: true,
        reply,
        failed: false,
        from_cache: false,
    }
}

fn judge(reply: &str, before: &[String], after: &[String]) -> Outcome {
    let mut join = Join::new(
        &before.iter().map(String::as_str).collect::<Vec<&str>>(),
        &after.iter().map(String::as_str).collect::<Vec<&str>>(),
    );
    joins::answer_join(&mut join, reply, before, after)
}

pub fn body_for_test(shown: &[String]) -> String {
    chat_body_with(
        "test-model",
        &crate::clip_pass_ask::two_messages("system wording", &shown.join(" ")),
        Some(&crate::tools::offered(Job::Joins)),
    )
    .map(|v| v.to_string())
    .unwrap_or_default()
}

/// House rules cut to textedit's sections, the job's wording, and the precedence rule only with a User Context.
fn join_system(context: &str) -> String {
    let paths = settings::from_environment();
    crate::prompt_assembly::system_message(
        &wording(paths.as_ref(), "system"),
        joins::KEY,
        &wording(paths.as_ref(), joins::KEY),
        context,
        false,
        false,
    )
}

/// Thinking on (§4), streamed, `remove_at_join` offered (§3.5) and left to the model to call: a forced call is
/// answered without thinking (64 of 140 joins within a word of the hand cut, against 93; 2026-11-30).
fn chat_body_with(
    model: &str,
    conversation: &[Message],
    tools: Option<&[Tool]>,
) -> Result<serde_json::Value, String> {
    // The request asks for `stream`; the reader routes on the response's content type, so plain JSON is read too.
    let mut body = llm_request::body(
        joins::STEP,
        model,
        conversation,
        crate::prompts::mode_of(joins::KEY),
        tools,
        true,
    )?;
    body["temperature"] = serde_json::json!(joins::JOIN_TEMPERATURE);
    Ok(body)
}

/// The `remove_at_join` call's arguments, else `content` holding the same JSON (the model answered in text 31 times
/// of 140, and a profile's older wording asks for it); never the reasoning. An event stream is read as chunks,
/// anything else as one JSON envelope (§1).
fn answer_of(content_type: &str, reply: &str) -> String {
    let Ok(parsed) = llm_request::reply_from(content_type, reply) else {
        return String::new();
    };
    let call = Tool::RemoveAtJoin.name();
    match parsed.tool_calls.iter().find(|made| made.name == call) {
        Some(made) => made.args.clone(),
        None => parsed.answer().to_string(),
    }
}

/// The cache key's parts [`ask_at`] looks up, from the finished messages; the retry's slot rides in `state` (§6).
pub fn seam_parts(system: &str, user: &str, model: &str, attempt: u32) -> Vec<serde_json::Value> {
    let state = format!(
        "{}\ntemperature {}",
        seam_retries::ask_slot(system, attempt),
        joins::JOIN_TEMPERATURE
    );
    let request = llm_cache::Request {
        system,
        user,
        state: &state,
        speech: "",
        context: "",
        images: Vec::new(),
        run_index: None,
        model,
        thinking: joins::thinking_on(),
    };
    llm_cache::parts(&request)
}

fn base_row(model: &str) -> Request {
    Request {
        started: String::new(),
        run: String::new(),
        step: "prepare".to_string(),
        job: joins::KEY.to_string(),
        service: Service::Llm,
        model: model.to_string(),
        kind: "chat".to_string(),
        ..Default::default()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Pass {
    /// Per input word: whether it survives into `final.txt`.
    pub kept: Vec<bool>,
    pub logs: Vec<String>,
    pub by_seams: usize,
    pub removed: usize,
    pub stretches: usize,
    pub whole: Vec<String>,
}

/// Each join's lines are said before the next join is asked, so they stand after its own exchange lines.
pub fn run_seams_saying(
    tree: &Tree,
    project: &Project,
    words: &[Word],
    times: &[(f64, f64)],
    reached: &mut dyn FnMut(f64, &str),
    say: &mut dyn FnMut(&str),
) -> Pass {
    let mut said = 0usize;
    let pass = seams_pass(
        tree,
        project,
        words,
        times,
        reached,
        &mut |logs: &[String]| {
            for line in &logs[said.min(logs.len())..] {
                say(line);
            }
            said = logs.len();
        },
    );
    for line in &pass.logs[said.min(pass.logs.len())..] {
        say(line);
    }
    pass
}

fn seams_pass(
    tree: &Tree,
    project: &Project,
    words: &[Word],
    times: &[(f64, f64)],
    reached: &mut dyn FnMut(f64, &str),
    flush: &mut dyn FnMut(&[String]),
) -> Pass {
    let total = words.len();
    let mut kept = vec![true; total];
    // F1.10: what the fix took off a recording's end goes first, so BEFORE shows the words that stand.
    let tails = joins::fixed_out_tails(words);
    for index in &tails {
        kept[*index] = false;
    }
    // So the whole-take flag can tell a word this pass removed from one already gone.
    let started_kept: Vec<bool> = kept.clone();
    let mut pass = Pass {
        kept: kept.clone(),
        ..Default::default()
    };
    if total == 0 {
        return pass;
    }
    if joins::too_few(words) {
        return pass;
    }
    let seams = joins::seams(words);
    let n = seams.len();
    if !tails.is_empty() {
        let mut recordings: Vec<&str> = tails
            .iter()
            .map(|index| words[*index].source.as_str())
            .collect();
        recordings.dedup();
        pass.logs
            .push(joins::fixed_out_log(tails.len(), recordings.len()));
    }
    let retries = seam_retries::SEAM_RETRIES;
    let cancelled = cancel_leg::cancel_check_now();
    let mut applied = 0usize;
    let mut from_cache = 0usize;
    // Kept as recorded and said loudly at the end: quietly keeping every stumble reads like finding none.
    let mut unanswered = 0usize;
    // §09 §2 S8: the first join no answer reached ends the asking; the rest stay as recorded until the next run.
    let mut gone: Option<usize> = None;
    for (index, seam) in seams.iter().enumerate() {
        let k = index + 1;
        flush(&pass.logs);
        if gone.is_some() {
            unanswered += 1;
            continue;
        }
        reached(
            index as f64 / n as f64,
            &format!("repairing join {k} of {n}"),
        );
        let before = window_before(words, &kept, *seam);
        // AFTER stops where the next take starts, or the model would cut the next join's stumble into the good take;
        // after a fragment it runs on through the take after it, the restart only there to be seen.
        let until = joins::after_until(words, &seams, index);
        let after = window_after(words, &kept, *seam, until);
        let wide = joins::wide_view(words, &kept, *seam, &seams, WIDE_WORDS);
        if before.is_empty() || after.is_empty() {
            continue;
        }
        let mut asking = Asking::start(retries);
        let mut last_refusal: Option<String> = None;
        // A second look: its pick stands; else the first way stands, filed so the next run asks nothing.
        let mut offered: Option<Vec<joins::Choice>> = None;
        let mut take =
            |outcome: Outcome, from_cached: bool, pass: &mut Pass, kept: &mut Vec<bool>| {
                if from_cached {
                    from_cache += 1;
                }
                match outcome {
                    Outcome::Applied {
                        before: off_before,
                        after: off_after,
                        leave,
                    } => {
                        take_off_end_leaving(kept, *seam, off_before, leave);
                        take_off_start(kept, *seam, off_after);
                        applied += 1;
                        pass.logs.push(applied_log(k, n, off_before, off_after));
                    }
                    _ => pass.logs.push(kept_log(k, n)),
                }
            };
        loop {
            let ask_now = if offered.is_some() {
                ask_looking_again
            } else {
                ask
            };
            let answered = ask_now(
                tree,
                &project.context,
                k,
                n,
                &wide,
                &before,
                &after,
                asking.attempt,
                last_refusal.as_deref(),
                &cancelled,
            );
            if let Some(ways) = offered.take() {
                let picked = ways
                    .iter()
                    .find(|way| way.outcome == answered.outcome)
                    .cloned();
                let way = match picked {
                    Some(way) => way,
                    None if answered.failed => ways[0].clone(),
                    None => {
                        let first = ways[0].clone();
                        pass.logs.push(joins::unpicked_line(k));
                        file_answer(
                            tree,
                            &project.context,
                            (k, n),
                            (&wide, &before, &after),
                            &first.reply,
                        );
                        first
                    }
                };
                take(way.outcome, answered.from_cache, &mut pass, &mut kept);
                break;
            }
            match answered.outcome {
                outcome @ (Outcome::Applied { .. } | Outcome::Kept) => {
                    take(outcome, answered.from_cache, &mut pass, &mut kept);
                    break;
                }
                Outcome::LookAgain { reason, choices } => {
                    if asking.refused().is_none() || asking.spent_all() {
                        let first = choices[0].clone();
                        file_answer(
                            tree,
                            &project.context,
                            (k, n),
                            (&wide, &before, &after),
                            &first.reply,
                        );
                        take(first.outcome, answered.from_cache, &mut pass, &mut kept);
                        break;
                    }
                    pass.logs.push(joins::look_again_line(k, &reason));
                    offered = Some(choices);
                    last_refusal = Some(reason);
                }
                Outcome::Refused(reason) => {
                    if answered.failed {
                        pass.logs
                            .push(joins::refusal_line(k, &reason, "nothing removed there"));
                        unanswered += 1;
                        gone = Some(k);
                        break;
                    }
                    let tail = asking.refused();
                    pass.logs.push(joins::refusal_line(
                        k,
                        &reason,
                        tail.unwrap_or("nothing removed there"),
                    ));
                    // A refusal on the last allowed ask ends the join; its tail already said "nothing removed there".
                    if tail.is_none() || asking.attempt >= seam_retries::attempts(asking.retries) {
                        keep_for_good(tree, &project.context, k, n, &wide, &before, &after);
                        unanswered += 1;
                        break;
                    }
                    last_refusal = Some(reason);
                }
            }
        }
    }
    if let Some(k) = gone.filter(|k| *k < n) {
        pass.logs.push(server_gone_log(k, n));
    }
    if unanswered > 0 {
        pass.logs.push(unanswered_log(unanswered, n));
    }
    pass.by_seams = kept.iter().filter(|keep| !**keep).count();
    let spoken: Vec<(f64, f64)> = words.iter().map(|word| (word.start, word.end)).collect();
    let written = crate::word_list::written(words);
    let sources: Vec<String> = words.iter().map(|word| word.source.clone()).collect();
    for note in crate::tools::textedit::dedupe_joins(&written, times, &mut kept, &seams) {
        pass.logs
            .push(crate::tools::textedit::dedupe_log_head(&note));
    }
    for note in crate::tools::textedit::restart_joins(&written, times, &mut kept, &seams) {
        pass.logs
            .push(crate::tools::textedit::dedupe_log_head(&note));
    }
    joins::drop_beside_removed(words, &mut kept);
    // S5: the words fence both edges, each lane's cached envelope chooses inside; no envelope leaves word times.
    let mut aligned: Vec<crate::edges::AlignedWord> = words
        .iter()
        .map(|word| crate::edges::AlignedWord {
            word: word.match_word.clone(),
            s: word.start,
            e: word.end,
        })
        .collect();
    let mut times = times.to_vec();
    crate::retime::retime(
        tree,
        project,
        words,
        &mut times,
        &mut aligned,
        &kept,
        &mut |line| pass.logs.push(line),
    );
    let times = &times[..];
    // The project's stored paths: the word list's `source` is a bare recording name, which stats nothing.
    let held = crate::edges::load(tree, &joins::project_lanes(tree, project));
    let (marks, edge_notes) =
        joins::marks_for(times, &kept, &aligned, crate::edges::finder(&held), &spoken);
    pass.logs.extend(edge_notes);
    // Only words this pass removed count: `kept` also holds words gone before the joins.
    let removed_by_pass: Vec<bool> = kept
        .iter()
        .enumerate()
        .map(|(index, keep)| !*keep && started_kept[index])
        .collect();
    let flagged = joins::whole_takes(words, &removed_by_pass);
    for (base, start, end) in &flagged {
        pass.logs.push(joins::whole_take_log(base, *start, *end));
        pass.whole.push(base.clone());
    }
    if let Err(error) = joins::write_pair(tree, &sources, &written, &kept, &pass.whole, &marks) {
        pass.logs.push(format!(
            "!!! text edit: could not write the text files -- {error}"
        ));
        pass.kept = kept;
        return pass;
    }
    pass.removed = kept.iter().filter(|keep| !**keep).count();
    pass.stretches = stretches(&kept);
    // Spoken only when this pass changed the text: each seam already said "nothing removed there".
    if pass.removed > 0 {
        pass.logs.push(crate::tools::textedit::joins_repaired_log(
            applied, from_cache,
        ));
        pass.logs
            .push(joins::written_log(pass.removed, total, pass.stretches));
    }
    pass.kept = kept;
    pass
}

pub const JOIN_PREFIX: &str = ">>> text edit:";

/// Enough for the sentence a restart started in, and the one before it.
pub const WIDE_WORDS: usize = 60;

/// The joins a dead server left unasked: kept as recorded, asked on the next run.
pub fn server_gone_log(k: usize, n: usize) -> String {
    format!("!!! text edit: no answer reached join {k} -- joins {} to {n} are kept as recorded and asked on the next run", k + 1)
}

pub fn unanswered_log(unanswered: usize, n: usize) -> String {
    format!("!!! text edit: {unanswered} of {n} join(s) got no usable answer -- kept as recorded")
}

pub fn applied_log(k: usize, n: usize, before: usize, after: usize) -> String {
    format!("{JOIN_PREFIX} join {k} of {n}: {before} word(s) off BEFORE, {after} off AFTER")
}

pub fn kept_log(k: usize, n: usize) -> String {
    format!("{JOIN_PREFIX} join {k} of {n}: kept whole -- nothing removed there")
}

pub fn window_before(words: &[Word], kept: &[bool], seam: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let end = seam.min(words.len());
    let mut index = end;
    while index > 0 && out.len() < SEAM_REACH_WORDS {
        index -= 1;
        if kept.get(index).copied().unwrap_or(true) {
            out.push(words[index].written.clone());
        }
    }
    out.reverse();
    out
}

/// Stops at `until`, where the next take starts, so a window never runs on into the next join.
pub fn window_after(words: &[Word], kept: &[bool], seam: usize, until: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let start = seam.min(words.len());
    let end = until.min(words.len());
    let mut index = start;
    while index < end && out.len() < SEAM_REACH_WORDS {
        if kept.get(index).copied().unwrap_or(true) {
            out.push(words[index].written.clone());
        }
        index += 1;
    }
    out
}

/// Past the last `leave` survivors, which stand ([`Outcome::Applied`]'s `leave`).
pub fn take_off_end_leaving(kept: &mut [bool], seam: usize, count: usize, leave: usize) {
    let edge = seam.min(kept.len());
    let mut skipped = 0usize;
    let mut taken = 0usize;
    for index in (0..edge).rev() {
        if taken == count {
            break;
        }
        if !kept[index] {
            continue;
        }
        if skipped < leave {
            skipped += 1;
            continue;
        }
        kept[index] = false;
        taken += 1;
    }
}

pub fn take_off_start(kept: &mut [bool], seam: usize, count: usize) {
    let start = seam.min(kept.len());
    for _ in 0..count {
        match kept[start..].iter().position(|keep| *keep) {
            Some(offset) => kept[start + offset] = false,
            None => break,
        }
    }
}

pub fn stretches(kept: &[bool]) -> usize {
    let mut out = 0usize;
    let mut inside = false;
    for keep in kept {
        if !*keep && !inside {
            out += 1;
            inside = true;
        } else if *keep {
            inside = false;
        }
    }
    out
}
