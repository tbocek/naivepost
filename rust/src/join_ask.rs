//! F1.10 S3's live half: the ask itself.
//!
//! [`crate::joins`] owns every rule that settles with no server. This module is the live leg: it builds the two messages §F1.10 spells, dials the LLM through
//! [`crate::llm_retry_leg`] (as every chat ask does) and hands the reply to [`crate::joins::answer_join`] so the tool's ceilings decide what may go.
//! A server that is down answers `Err` naming it, which the pass carries as a refusal: the video keeps the stumble (§F1.10). Tests point `LLM_SERVER` at a local fake.
//! Wordings come from [`crate::settings::prompt_text`] with [`crate::prompts::shipped_text`] as fallback, as in [`crate::narrate_call`].

use crate::cancel_leg;
use crate::clip_pass_ask::wording;
use crate::exchanges::Message;
use crate::joins::{self, Outcome};
use crate::layout::Tree;
use crate::llm_cache;
use crate::llm_request;
use crate::project::Project;
use crate::requests::{Request, Service};
use crate::seam_retries::{self, Asking};
use crate::services;
use crate::settings::{self, Conf};
use crate::tools::textedit::{Join, SEAM_REACH_WORDS};
use crate::word_list::Word;

/// Re-exported [`crate::prompts::fenced_block`] under the name callers learned first.
pub use crate::prompts::fenced_block;

/// What one seam's ask came to, and whether it is finished asking.
#[derive(Debug, Clone, PartialEq)]
pub struct Answered {
    pub outcome: Outcome,
    /// Whether this seam may be asked again. `false` only when a retry is still worth making.
    pub settled: bool,
    /// The answer text, so the caller can log it as it arrived. Empty when nothing was answered.
    pub reply: String,
    /// The ask failed at the server, not the answer, so the join is NOT asked again: `seam_retries` counts refused answers, not wire failures.
    pub failed: bool,
    /// Whether this answer came from `cache/llm/textedit` (§6's "N join(s) repaired, M from the cache"); a cached reply arrives looking identical.
    pub from_cache: bool,
}

/// One seam's live ask: build the two messages, honour the cache, dial, read the reply.
///
/// `attempt` is 0-based and selects the cache slot ([`seam_retries::ask_slot`]), so a retry is not served the reply just refused.
///
/// A cache hit opens no socket; §6 keys on the exact request, so an edited prompt misses.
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
            // An unreadable settings file is reported like a down server: the pass keeps the stumble rather than dialling a guessed address.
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

/// [`ask`] for a second look: the answer is marked as one ([`joins::marked_second_look`]) before it is judged and
/// cached, so it stands now and on every later run.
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

/// An answer filed as final under the join's input, marked as a second look, so the next run applies it without
/// asking: the way that stands when the second look picked none of those offered.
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
    llm_cache::store(tree, joins::STEP, &parts, &joins::marked_second_look(reply));
}

/// A join refused on every try keeps its words, and that outcome is filed under the join's input like an answer, so the next run asks nothing about an unchanged join.
/// Only a refused ANSWER settles this way: a call that never reached the model ([`Answered::failed`]) is asked again next run.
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
        joins::STEP,
        &parts,
        r#"{"drop_before":"","drop_after":""}"#,
    );
}

/// [`ask`] with the settings already read, for a caller that resolved them itself.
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

/// [`ask_at`], saying whether this ask is a second look ([`ask_looking_again`]).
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
    if let Some(cached) = llm_cache::read(tree, joins::STEP, &parts) {
        // §09 §10: the cached answer writes its own `cache` line with no wire time: the record that this ask cost nothing.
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
    // No model configured: asking again answers the same way, so this settles; checked before dialling since a body cannot be built without one.
    if let Err(reason) = chat_body_with(&model, &crate::clip_pass_ask::two_messages(&system, &user))
    {
        return Answered {
            outcome: Outcome::Refused(reason),
            settled: true,
            reply: String::new(),
            failed: true,
            from_cache: false,
        };
    }
    let base = base_row(&model);
    let endpoint = services::llm_endpoint(conf);
    let body = match chat_body_with(&model, &crate::clip_pass_ask::two_messages(&system, &user)) {
        Ok(body) => body.to_string(),
        Err(reason) => {
            return Answered {
                outcome: Outcome::Refused(reason),
                settled: true,
                reply: String::new(),
                failed: true,
                from_cache: false,
            }
        }
    };
    let sent = match crate::llm_retry_leg::chat(
        joins::STEP,
        tree,
        &base,
        &endpoint,
        &body,
        cancelled,
        &crate::ui::window::log_line,
    ) {
        Ok(sent) => sent,
        // A transport failure is not a refusal: the join is not retried against a missing server, and nothing is cached.
        Err(reason) => {
            return Answered {
                outcome: Outcome::Refused(reason),
                settled: true,
                reply: String::new(),
                failed: true,
                from_cache: false,
            }
        }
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
        llm_cache::store(tree, joins::STEP, &first, reply.as_str());
    }
    Answered {
        outcome,
        settled: true,
        reply,
        failed: false,
        from_cache: false,
    }
}

/// Read a reply the way every chat job reads it, then let the rules already written decide.
fn judge(reply: &str, before: &[String], after: &[String]) -> Outcome {
    let mut join = Join::new(
        &before.iter().map(String::as_str).collect::<Vec<&str>>(),
        &after.iter().map(String::as_str).collect::<Vec<&str>>(),
    );
    joins::answer_join(&mut join, reply, before, after)
}

/// The body a seam's ask sends, for a test that pins its shape: thinking on, and no tools offered (§3.5).
pub fn body_for_test(shown: &[String]) -> String {
    chat_body_with(
        "test-model",
        &crate::clip_pass_ask::two_messages("system wording", &shown.join(" ")),
    )
    .map(|v| v.to_string())
    .unwrap_or_default()
}

/// SYSTEM for a join call: house rules cut to textedit's sections, the job's wording, and the precedence rule only with a User Context (§09 §8).
fn join_system(context: &str) -> String {
    let paths = settings::from_environment();
    crate::prompt_assembly::system_message(
        &wording(paths.as_ref(), "system"),
        "textedit",
        &wording(paths.as_ref(), "textedit"),
        context,
        false,
        false,
    )
}

/// The chat body of a join ask: thinking on (§4, `joins::thinking_on`), streamed, and no tools offered (§3.5).
fn chat_body_with(model: &str, conversation: &[Message]) -> Result<serde_json::Value, String> {
    // §4: every call is streamed. The request ASKS for `stream` and the reader routes on the RESPONSE's content type
    // (`llm_request::reply_from` / `is_event_stream`), so a one-shot fake that answers plain JSON is still read.
    // §4 gives the text edit thinking ON, read from the prompt table (§10 §4).
    let mut body = llm_request::body(
        joins::STEP,
        model,
        conversation,
        crate::prompts::mode_of("textedit"),
        None,
        true,
    )?;
    body["temperature"] = serde_json::json!(joins::JOIN_TEMPERATURE);
    Ok(body)
}

/// The answer text out of a chat reply: `content`, never the reasoning; an event-stream body is read as chunks, anything else as one JSON envelope (§1).
fn answer_of(content_type: &str, reply: &str) -> String {
    llm_request::reply_from(content_type, reply)
        .map(|parsed| parsed.answer().to_string())
        // Neither JSON nor a stream answers with nothing; `judge` turns the empty answer into the step's degraded verdict.
        .unwrap_or_default()
}

/// The deciding parts for one join ask, and so the cache key [`ask_at`] looks up; the retry's slot rides in `state` to keep two asks apart (§6).
/// Public so a caller can plant or check an answer through the door the pass hashes: it takes the two finished messages,
/// since `joins::request` and `join_system` are private.
pub fn seam_parts(system: &str, user: &str, model: &str, attempt: u32) -> Vec<serde_json::Value> {
    // The temperature rides in the key: an answer drawn at another temperature is not this ask's answer.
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

/// A `Request` carrying what only the caller knows, for the timed row `server_leg::call` writes.
fn base_row(model: &str) -> Request {
    Request {
        started: String::new(),
        run: String::new(),
        step: "prepare".to_string(),
        job: "textedit".to_string(),
        service: Service::Llm,
        model: model.to_string(),
        kind: "chat".to_string(),
        ..Default::default()
    }
}

/// What the whole pass came to.
#[derive(Debug, Clone, Default)]
pub struct Pass {
    /// Per word of the input list: whether it survives into `final.txt`.
    pub kept: Vec<bool>,
    pub logs: Vec<String>,
    /// Words removed at the seams, before dedupe.
    pub by_seams: usize,
    /// Words removed in all, seams and dedupe together — S6's first number.
    pub removed: usize,
    /// Separate dropped runs — S6's "stretch(es)".
    pub stretches: usize,
    /// Recordings this pass took out entire, for the yellow wash on Cut.
    pub whole: Vec<String>,
}

/// The whole join pass with the wire in it: every seam asked in order, each answer matched back,
/// then S4's dedupe, S5's marks and S6's two files written together.
///
/// The BEFORE and AFTER windows are taken off the words still standing, so a later seam sees a clean join: showing what an earlier seam removed made
/// the one-stretch check count that stretch and refuse a right answer.
pub fn run_seams(
    tree: &Tree,
    project: &Project,
    words: &[Word],
    times: &[(f64, f64)],
    reached: &mut dyn FnMut(f64, &str),
) -> Pass {
    run_seams_saying(tree, project, words, times, reached, &mut |_| {})
}

/// [`run_seams`], each line also said to `say` as the pass goes: a join's lines before the next join is asked, so they
/// stand after that join's own exchange lines rather than all at the end (first rewrite: the pass's brief and every
/// join's verdict came out after the last ask).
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
    // F1.10: what the fix took off a recording's end goes before any join is asked, so BEFORE shows the words
    // that stand and the removal reaches the recording's end.
    let tails = joins::fixed_out_tails(words);
    for index in &tails {
        kept[*index] = false;
    }
    // What was standing when the pass began, so the whole-take flag can tell a word this pass removed from one already gone.
    let started_kept: Vec<bool> = kept.clone();
    let mut pass = Pass {
        kept: kept.clone(),
        ..Default::default()
    };
    if total == 0 {
        return pass;
    }
    // S1: too few joinable words to hold a join; `press_joins` already reported the count.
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
    // Joins whose every ask ended without a usable answer: kept as recorded and said loudly at the end, since quietly keeping every stumble reads like finding none.
    let mut unanswered = 0usize;
    // §09 §2 S8: the first join no answer reached (server down, refusing after §3's patience, ⏹) ends the asking; the
    // joins left stay as recorded and are asked on the next run. First rewrite: every join after it dialled the same
    // dead server again, each through §3's patience.
    let mut gone: Option<usize> = None;
    for (index, seam) in seams.iter().enumerate() {
        let k = index + 1;
        // What the joins before this one said goes out now, before this one is asked.
        flush(&pass.logs);
        if gone.is_some() {
            unanswered += 1;
            continue;
        }
        // Each join is a thinking ask that can take minutes: say which one, so the bar moves and the status names it.
        reached(
            index as f64 / n as f64,
            &format!("repairing join {k} of {n}"),
        );
        let before = window_before(words, &kept, *seam);
        // AFTER stops where the next take starts: past it lies the NEXT join's stumble, which the model would cut into the good take.
        let until = seams.get(index + 1).copied().unwrap_or(words.len());
        let after = window_after(words, &kept, *seam, until);
        let wide = joins::wide_view(words, &kept, *seam, &seams, WIDE_WORDS);
        if before.is_empty() || after.is_empty() {
            // Nothing standing on one side: there is no join left to ask about here.
            continue;
        }
        let mut asking = Asking::start(retries);
        let mut last_refusal: Option<String> = None;
        // A second look ([`Outcome::LookAgain`]): the ways the next ask may pick from. Its pick stands; anything else,
        // and no answer at all, leaves the first of them standing, filed so the next run asks nothing.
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
            // The second look's answer counts only as one of the ways it was offered.
            if let Some(ways) = offered.take() {
                let picked = ways
                    .iter()
                    .find(|way| way.outcome == answered.outcome)
                    .cloned();
                let way = match picked {
                    Some(way) => way,
                    // A server that did not answer picked nothing either; the first way stands this run, unfiled.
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
                    // The refusal on the last allowed ask ends the join: its tail already said "nothing removed
                    // there", and asking once more would be a third ask with seamRetries = 1 (and a second line).
                    if tail.is_none() || asking.attempt >= seam_retries::attempts(asking.retries) {
                        keep_for_good(tree, &project.context, k, n, &wide, &before, &after);
                        unanswered += 1;
                        break;
                    }
                    // The retry is told why, so it does not answer the same way again.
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
    // The seconds actually spoken, for F1.11's check that a retake's onset is clear of speech; read off the list the marks came from.
    let spoken: Vec<(f64, f64)> = words.iter().map(|word| (word.start, word.end)).collect();
    let written: Vec<String> = words.iter().map(|word| word.written.clone()).collect();
    let sources: Vec<String> = words.iter().map(|word| word.source.clone()).collect();
    for note in crate::tools::textedit::dedupe_joins(&written, times, &mut kept) {
        pass.logs
            .push(crate::tools::textedit::dedupe_log_head(&note));
    }
    for note in crate::tools::textedit::restart_joins(&written, times, &mut kept) {
        pass.logs
            .push(crate::tools::textedit::dedupe_log_head(&note));
    }
    // S5: the dropped runs become marks and F1.11 places their edges: the words fence both edges, each lane's cached envelope chooses inside the fence.
    // No envelope leaves the mark on its word times (the documented fallback, not a failure).
    let mut aligned: Vec<crate::edges::AlignedWord> = words
        .iter()
        .map(|word| crate::edges::AlignedWord {
            word: word.match_word.clone(),
            s: word.start,
            e: word.end,
        })
        .collect();
    // F1.11: a word the aligner squeezed is timed again by the speech recognizer before an edge is placed beside it.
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
    // The project's stored source paths, as the words cut reads them (`hand_edit::session_lanes`): the word list's
    // `source` is a bare recording name, never a path, so stat-ing it found no recording and every join edge was
    // placed without the sound (first rewrite: 09-account 69.34 cut 40 ms into the dropped "wie").
    let held = crate::edges::load(tree, &joins::project_lanes(tree, project));
    let (marks, edge_notes) =
        joins::marks_for(times, &kept, &aligned, crate::edges::finder(&held), &spoken);
    pass.logs.extend(edge_notes);
    // Only words THIS pass removed count toward the flag: `kept` also holds words gone before the joins, which would hang a whole-take wash on an untouched recording.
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
    // S6: both files, in one step, together.
    if let Err(error) = joins::write_pair(tree, &sources, &written, &kept, &pass.whole, &marks) {
        pass.logs.push(format!(
            "!!! text edit: could not write the text files -- {error}"
        ));
        pass.kept = kept;
        return pass;
    }
    pass.removed = kept.iter().filter(|keep| !**keep).count();
    pass.stretches = stretches(&kept);
    // The completion line is spoken only when this pass changed the text: each seam already said "nothing removed there".
    if pass.removed > 0 {
        // §6's summary of the asks, before the arithmetic line. `applied` counts repaired seams; a reply read back from `cache/llm/textedit` counts in both halves.
        pass.logs.push(crate::tools::textedit::joins_repaired_log(
            applied, from_cache,
        ));
        pass.logs
            .push(joins::written_log(pass.removed, total, pass.stretches));
    }
    pass.kept = kept;
    pass
}

/// What every line this pass speaks starts with.
pub const JOIN_PREFIX: &str = ">>> text edit:";

/// How many standing words the wide view shows either side of a join: enough for the sentence a restart
/// started in, and the one before it.
pub const WIDE_WORDS: usize = 60;

/// The pass's loud line when joins ended with no usable answer: they are kept as recorded, stumbles and all.
/// The line for the joins a dead server left unasked: kept as recorded, asked on the next run.
pub fn server_gone_log(k: usize, n: usize) -> String {
    format!("!!! text edit: no answer reached join {k} -- joins {} to {n} are kept as recorded and asked on the next run", k + 1)
}

pub fn unanswered_log(unanswered: usize, n: usize) -> String {
    format!("!!! text edit: {unanswered} of {n} join(s) got no usable answer -- kept as recorded")
}

/// The `>>> text edit: join k of n: ...` line for an applied seam.
pub fn applied_log(k: usize, n: usize, before: usize, after: usize) -> String {
    format!("{JOIN_PREFIX} join {k} of {n}: {before} word(s) off BEFORE, {after} off AFTER")
}

/// The line for a `keep_join` answer: the whole answer, said as such.
pub fn kept_log(k: usize, n: usize) -> String {
    format!("{JOIN_PREFIX} join {k} of {n}: kept whole -- nothing removed there")
}

/// The BEFORE window: the last [`SEAM_REACH_WORDS`] surviving words before the seam.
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

/// The AFTER window: the first [`SEAM_REACH_WORDS`] surviving words from the seam on, stopping at `until` (where
/// the next take starts), so a window never runs on into the next join.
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

/// Take `count` surviving words off the end of the run before `seam`; only survivors count, so a second join on the seam cannot charge a word twice.
pub fn take_off_end(kept: &mut [bool], seam: usize, count: usize) {
    let edge = seam.min(kept.len());
    for _ in 0..count {
        match kept[..edge].iter().rposition(|keep| *keep) {
            Some(index) => kept[index] = false,
            None => break,
        }
    }
}

/// Take `count` surviving words off the run before `seam`, past the last `leave` survivors, which stand: a stretch
/// taken from inside BEFORE ([`Outcome::Applied`]'s `leave`). `leave` 0 is [`take_off_end`].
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

/// Take `count` surviving words off the start of the run after `seam`.
pub fn take_off_start(kept: &mut [bool], seam: usize, count: usize) {
    let start = seam.min(kept.len());
    for _ in 0..count {
        match kept[start..].iter().position(|keep| *keep) {
            Some(offset) => kept[start + offset] = false,
            None => break,
        }
    }
}

/// How many separate dropped runs there are — S6's "stretch(es)".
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
