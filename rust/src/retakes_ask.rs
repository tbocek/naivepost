//! F1.9's request leg: the retake marking pass over HTTP; [`crate::retakes`] holds the rules. Answers come as §3.4
//! tool calls or strict JSON in the content (§S3), both placed through the tool, which decides what a valid mark is.

use crate::describe_call::user_context;
use crate::describe_call::wording;
use crate::edges::AlignedWord;
use crate::exchanges::{Message, Part};
use crate::layout::Tree;
use crate::llm_request;
use crate::project::Project;
use crate::retakes::{self, Outcome};
use crate::roles::Job;
use crate::services::{self, Server};
use crate::settings::{self, Conf, Paths};
use crate::textfmt::Retake;
use crate::tool_loop;
use crate::tools::retakes::{Line, Mark, Marks, Trim, AGAIN_REACH_SECONDS};
use crate::tools::{self, Tool};

pub const STEP: &str = retakes::STEP;

/// Beyond this the "repeat" is a new passage. P.machine.againReachSeconds
const RETAKE_READ_SECONDS: f64 = AGAIN_REACH_SECONDS;

#[derive(Debug, Clone, PartialEq)]
pub enum RunOutcome {
    Answered {
        marks: usize,
    },
    Cached {
        marks: usize,
    },
    Failed {
        reason: String,
    },
    /// No answer reached the draw (§09 §2 S8): the pool ends here, and the `marks` it placed through the tool stand.
    Unreached {
        reason: String,
        marks: usize,
    },
}

/// §S2 to §S7 with the wire in it, every line to `log`; a wire failure is reported and `retakes.tsv` still written.
pub fn run_pass(
    tree: &Tree,
    project: &Project,
    paths: &Paths,
    conf: &Conf,
    log: &mut impl FnMut(&str),
) -> Result<(), String> {
    let (lines, source_changes) = numbered_lines(tree, project);
    if retakes::too_few(&lines) {
        retakes::write_marks(tree, &[], &[], &[])?;
        log(&retakes::empty_marks_log());
        return Ok(());
    }
    let speech = retakes::speech_seconds(&lines);
    let brief = retakes::brief(&lines, &source_changes);
    log(&briefing_log(&lines));

    // S3: one `Marks` across every run, else three runs agreeing on a stretch count it thrice against the ceiling.
    let mut marks = Marks::new(lines.clone(), speech);
    let mut last: Option<String> = None;
    let mut standing = 0usize;
    let mut cached = 0usize;
    for run in 0..retakes::RUNS {
        match ask_run(tree, paths, conf, &brief, run, &mut marks) {
            RunOutcome::Answered { marks: named } => {
                standing += 1;
                let _ = named;
            }
            RunOutcome::Cached { marks: named } => {
                cached += 1;
                standing += 1;
                let _ = named;
            }
            RunOutcome::Failed { reason } => {
                if standing + (retakes::RUNS - run - 1) > 0 {
                    for line in tools::retakes::run_set_aside_log(
                        run,
                        &reason,
                        standing + (retakes::RUNS - run - 1),
                    ) {
                        log(&line);
                    }
                }
                last = Some(reason);
            }
            RunOutcome::Unreached {
                reason,
                marks: named,
            } => {
                // Earlier draws and this one's marks stand; the draws left are not asked of a server that gave none.
                if named > 0 {
                    standing += 1;
                    log(&tools::retakes::run_unreached_log(run, &reason, named));
                } else if standing > 0 {
                    for line in tools::retakes::run_set_aside_log(run, &reason, standing) {
                        log(&line);
                    }
                }
                last = Some(reason);
                break;
            }
        }
    }
    if cached > 0 {
        log(&tools::retakes::cached_runs_log(cached, retakes::RUNS));
    }
    if standing == 0 {
        if let Some(reason) = last {
            log(&format!("!!! retakes: no run answered -- {reason}"));
        }
        retakes::write_marks(tree, &[], &[], &[])?;
        return Ok(());
    }
    let pooled = retakes::dedupe(marks.marks().to_vec());

    let words = session_words(tree, project);
    let mut applied: Vec<Mark> = Vec::new();
    for mark in &pooled {
        let outcome = check_against_words(&marks, &words, &lines, mark);
        match outcome {
            Outcome::Applied { removed, trimmed } => {
                if trimmed {
                    log(&format!(
                        ">>> retakes: lines {}-{} trimmed to the words the later take repeats",
                        mark.from, mark.to
                    ));
                }
                applied.push(Mark {
                    removed,
                    trimmed,
                    ..mark.clone()
                });
            }
            Outcome::Dropped(reason) | Outcome::Refused(reason) => {
                log(&format!(
                    "!!! retakes: lines {}-{} -- {reason}",
                    mark.from, mark.to
                ));
            }
            Outcome::Rehear { from, to } => {
                match rehear(tree, paths, conf, &brief, &mut marks, from, to) {
                    Some(reheard) => {
                        log(&format!(
                            ">>> retakes: lines {from}-{to} re-heard, now marked from {} to {}",
                            reheard.removed.0, reheard.removed.1
                        ));
                        applied.push(reheard);
                    }
                    None => log(&format!(
                        "!!! retakes: lines {from}-{to} re-heard and still no repeat found -- left in the cut"
                    )),
                }
            }
        }
    }

    let spoken: Vec<(f64, f64)> = lines.iter().map(|line| (line.start, line.end)).collect();
    let aligned: Vec<AlignedWord> = words
        .iter()
        .map(|word| AlignedWord {
            word: word.match_word.clone(),
            s: word.start,
            e: word.end,
        })
        .collect();
    let as_retakes: Vec<Retake> = applied
        .iter()
        .map(|mark| Retake {
            s: mark.removed.0,
            e: mark.removed.1,
            again: again_second(&lines, mark),
            to: mark.removed.1,
            text: String::new(),
            whole: String::new(),
        })
        .collect();
    let (placed, notes) = retakes::place_edges(as_retakes, &aligned, |_| None, &spoken);
    for note in &notes {
        log(note);
    }
    let merged = retakes::merge_marks(applied);
    let marked: f64 = placed.iter().map(|row| (row.e - row.s).max(0.0)).sum();

    let ending = retakes::stage_marking(true, &lines, &merged, marked, speech);
    let refused = ending.iter().any(|line| line.starts_with("!!!"));
    for line in &ending {
        log(line);
    }
    if refused {
        // S6: refuse everything but still write the empty file, so Cut can tell "ran, refused" from "never ran".
        retakes::write_marks(tree, &[], &[], &[])?;
        return Ok(());
    }
    let texts: Vec<String> = placed.iter().map(|row| row.text.clone()).collect();
    let again_seconds: Vec<f64> = placed.iter().map(|row| row.again).collect();
    if merged.is_empty() {
        retakes::write_marks(tree, &[], &[], &[])?;
        return Ok(());
    }
    retakes::write_marks(tree, &merged, &texts, &again_seconds)?;
    Ok(())
}

/// Over the ceiling, the model must hear it in the reply, where it can still `unmark`.
pub fn finish_answer(marks: &Marks) -> String {
    let total = marks.finish();
    tools::ok(&serde_json::json!({
        "finished": true,
        "marks": total.marks,
        "speech_marked": total.share,
        "ceiling": total.ceiling,
        "over_ceiling": total.over,
        "marked_seconds": marks.marked_seconds(),
        "speech_seconds": marks.speech_seconds(),
        "all_runs_dropped": total.over,
        "why": if total.over {
            "over the ceiling: every mark from all three runs is thrown away -- take some back with \
             unmark and call finish again"
        } else {
            "inside the ceiling: the marks stand"
        },
    }))
}

/// The run index rides in the cache key, so three identical questions stay three draws; thinking off (§02 §2).
pub fn ask_run(
    tree: &Tree,
    paths: &Paths,
    conf: &Conf,
    brief: &str,
    draw: usize,
    marks: &mut Marks,
) -> RunOutcome {
    let system = system_message(paths, &user_context(tree));
    let parts = cache_parts(&system, brief, &conf.model, draw);
    if let Some(cached) = crate::llm_cache::read(tree, STEP, &parts) {
        crate::request_timing::record_cached(
            tree,
            crate::server_leg::base_row(Server::Llm, &conf.model, "POST", "", STEP, "retakes"),
        );
        // §6: the cached unit is the draw's accepted ops in order; a slot of any other shape is asked again.
        if let Some(ops) = cached_ops(&cached) {
            let named = replay(&ops, marks);
            return RunOutcome::Cached { marks: named };
        }
    }
    let messages = vec![
        Message {
            role: "system".to_string(),
            parts: vec![Part::Text(system)],
        },
        Message {
            role: "user".to_string(),
            parts: vec![Part::Text(brief.to_string())],
        },
    ];
    let offered: Vec<Tool> = tools::offered(Job::Retakes);
    let endpoint = services::llm_endpoint(conf);
    let mut final_content: Option<String> = None;
    let mut ops: Vec<Op> = Vec::new();
    let mut named = 0usize;
    let mut ask = |conversation: &[Message], tools: &[Tool]| -> Result<tool_loop::Turn, String> {
        let base =
            crate::server_leg::base_row(Server::Llm, &conf.model, "POST", "", STEP, "retakes");
        // §2 S5: a server that refuses `tools` is asked again without it, once, and not offered it again.
        let sent = crate::llm_tool_refusal_leg::dial_honouring_refusal(
            STEP,
            &endpoint.url,
            Some(tools),
            &|offer| {
                Ok(llm_request::body(
                    STEP,
                    &conf.model,
                    conversation,
                    crate::prompts::mode_of(STEP),
                    offer,
                    true,
                )?
                .to_string())
            },
            &|body| {
                crate::llm_retry_leg::chat(
                    STEP,
                    tree,
                    &base,
                    &endpoint,
                    body,
                    &crate::cancel_leg::cancel_check_now(),
                    &crate::ui::window::log_line,
                )
            },
            &crate::ui::window::log_line,
        )
        .map_err(|why| format!("{STEP} call to {}: {why}", conf.model))?;
        let reply = llm_request::reply_from(&sent.content_type, &sent.body)
            .map_err(|why| format!("{STEP}: {why}"))?;
        let finishing = reply
            .tool_calls
            .iter()
            .any(|call| call.name == Tool::Finish.name());
        // The job's own ABANDONED answer in a reply ends the run there, and it is the answer kept, never later prose.
        let abandoned = retakes::is_abandoned_answer(reply.answer());
        if abandoned || ((finishing || reply.tool_calls.is_empty()) && final_content.is_none()) {
            final_content = Some(reply.answer().to_string());
        }
        Ok(tool_loop::Turn {
            content: reply.content.clone(),
            calls: reply.tool_calls,
            finish: finishing || abandoned,
        })
    };
    let events = crate::fix_session::session_events(tree);
    let mut run_tool = |asked: &crate::exchanges::ToolCall| -> String {
        // §3.1's shared reads answered from the batch; `get_lines` is answered below with every pause (§3.4).
        if !matches!(asked.name.as_str(), "get_lines") {
            let ctx = crate::tool_reads::Context {
                user_context: &user_context(tree),
                job: Job::Retakes,
                policy: &marking_policy_fields(),
                lines: &shared_lines(marks.lines()),
                // What was on screen beside those lines: a cut back to the title card is how a restart looks.
                events: &events,
                frames: &[],
            };
            if let Some(answer) = crate::tool_reads::dispatch(&ctx, asked) {
                return answer;
            }
        }
        let args: serde_json::Value =
            serde_json::from_str(&asked.args).unwrap_or_else(|_| serde_json::json!({}));
        let number = |key: &str| args.get(key).and_then(|v| v.as_u64()).map(|v| v as u32);
        match asked.name.as_str() {
            "mark_abandoned" => match (number("from"), number("to")) {
                (Some(from), Some(to)) => {
                    let op = Op::Mark {
                        from,
                        to,
                        again: number("again").unwrap_or(0),
                    };
                    let answer = op.apply(marks);
                    if !crate::fix_transcripts::refused(&answer) {
                        named += 1;
                        ops.push(op);
                    }
                    answer
                }
                _ => tools::error("mark_abandoned needs \"from\" and \"to\""),
            },
            "unmark" => match (number("from"), number("to")) {
                (Some(from), Some(to)) => {
                    let op = Op::Unmark { from, to };
                    let answer = op.apply(marks);
                    if !crate::fix_transcripts::refused(&answer) {
                        ops.push(op);
                    }
                    answer
                }
                _ => tools::error("unmark needs \"from\" and \"to\""),
            },
            "get_lines" => match (number("from"), number("to")) {
                (Some(from), Some(to)) => lines_answer(marks, from, to),
                _ => tools::error("get_lines needs \"from\" and \"to\""),
            },
            "finish" => finish_answer(marks),
            other => tools::error(&format!("{other} is not one of this job's tools")),
        }
    };
    let run = tool_loop::run_saying(
        STEP,
        messages,
        &offered,
        &mut ask,
        &mut run_tool,
        &mut |line| crate::ui::window::log_line(line),
    );
    match run.outcome {
        tool_loop::Outcome::Failed(reason) => RunOutcome::Unreached {
            reason,
            marks: named,
        },
        // Out of rounds after marking: each mark went through the tool and stands like a finished run's.
        tool_loop::Outcome::Exhausted if named > 0 => {
            crate::ui::window::log_line(&out_of_rounds_log(draw, named));
            store_ops(tree, &parts, &ops);
            RunOutcome::Answered { marks: named }
        }
        tool_loop::Outcome::Exhausted => RunOutcome::Failed {
            reason: "no answer from it".to_string(),
        },
        tool_loop::Outcome::Finished { .. } => {
            let Some(content) = final_content else {
                return RunOutcome::Failed {
                    reason: "answered with nothing to read".to_string(),
                };
            };
            let from_json = apply_content(&content, marks, &mut ops);
            store_ops(tree, &parts, &ops);
            RunOutcome::Answered {
                marks: named + from_json,
            }
        }
    }
}

pub fn out_of_rounds_log(draw: usize, named: usize) -> String {
    format!(
        ">>> retakes: run {} ran out of rounds after {named} mark(s) -- they stand",
        draw + 1
    )
}

#[derive(Debug, Clone, PartialEq)]
enum Op {
    Mark { from: u32, to: u32, again: u32 },
    Unmark { from: u32, to: u32 },
}

impl Op {
    /// A mark takes its retake's first second with it (§12 §2).
    fn apply(&self, marks: &mut Marks) -> String {
        match *self {
            Op::Mark { from, to, again } => {
                let again = (again != 0).then_some(again);
                let onset = again
                    .and_then(|n| marks.lines().iter().find(|line| line.n == n))
                    .map(|line| line.start)
                    .unwrap_or(0.0);
                marks.mark_abandoned_at(from, to, again, Trim::none(), onset)
            }
            Op::Unmark { from, to } => marks.unmark(from, to),
        }
    }

    fn to_json(&self) -> serde_json::Value {
        match *self {
            Op::Mark { from, to, again } => {
                serde_json::json!({"op": "mark", "from": from, "to": to, "again": again})
            }
            Op::Unmark { from, to } => serde_json::json!({"op": "unmark", "from": from, "to": to}),
        }
    }
}

fn apply_content(content: &str, marks: &mut Marks, ops: &mut Vec<Op>) -> usize {
    let mut accepted = 0usize;
    for (from, to, again) in retakes::parse_answer(content) {
        let op = Op::Mark { from, to, again };
        if !crate::fix_transcripts::refused(&op.apply(marks)) {
            accepted += 1;
            ops.push(op);
        }
    }
    accepted
}

fn store_ops(tree: &Tree, parts: &[serde_json::Value], ops: &[Op]) {
    let list: Vec<serde_json::Value> = ops.iter().map(Op::to_json).collect();
    let body = serde_json::json!({ "retakes": list }).to_string();
    let _ = crate::llm_cache::store(tree, STEP, parts, &body);
}

fn cached_ops(body: &str) -> Option<Vec<Op>> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    value
        .get("retakes")?
        .as_array()?
        .iter()
        .map(|op| {
            let n = |key: &str| {
                op.get(key)
                    .and_then(serde_json::Value::as_u64)
                    .map(|v| v as u32)
            };
            match op.get("op")?.as_str()? {
                "mark" => Some(Op::Mark {
                    from: n("from")?,
                    to: n("to")?,
                    again: n("again").unwrap_or(0),
                }),
                "unmark" => Some(Op::Unmark {
                    from: n("from")?,
                    to: n("to")?,
                }),
                _ => None,
            }
        })
        .collect()
}

fn replay(ops: &[Op], marks: &mut Marks) -> usize {
    ops.iter()
        .filter(|op| {
            let accepted = !crate::fix_transcripts::refused(&op.apply(marks));
            accepted && matches!(op, Op::Mark { .. })
        })
        .count()
}

/// §S4: the repeat is looked for from `again`, no further than [`RETAKE_READ_SECONDS`].
fn check_against_words(
    marks: &Marks,
    words: &[SessionWord],
    lines: &[Line],
    mark: &Mark,
) -> Outcome {
    let attempt = words_in(lines, words, mark.from, mark.to);
    let whole_take = mark.from <= 1 && mark.to >= lines.len() as u32;
    let (tail, rephrase) = match mark.again {
        Some(n) => {
            let start = lines.iter().find(|line| line.n == n).map(|line| line.start);
            let end = start.map(|at| at + RETAKE_READ_SECONDS);
            let later = words_window(words, start, end);
            (retakes::repeated_tail_match(&attempt, &later), false)
        }
        None => (None, !whole_take),
    };
    let verdict = retakes::verify(
        marks, mark.from, mark.to, mark.again, tail, rephrase, whole_take,
    );
    if matches!(verdict, Outcome::Refused(_)) && !words.is_empty() {
        return retakes::reheat(mark.from, mark.to);
    }
    verdict
}

/// §S4's last clause: a re-ask over the same material, not a re-transcription (`words.json` is the ASR resume marker).
fn rehear(
    tree: &Tree,
    paths: &Paths,
    conf: &Conf,
    brief: &str,
    marks: &mut Marks,
    from: u32,
    to: u32,
) -> Option<Mark> {
    let message = format!(
        "{brief}\nThe previous answer was refused: lines {from}-{to} claim a retake but no repeated \
         tail was found in the words. Re-read the two attempts and answer again."
    );
    let mut scratch = Marks::new(marks.lines().to_vec(), 0.0);
    match ask_run(tree, paths, conf, &message, retakes::RUNS, &mut scratch) {
        RunOutcome::Failed { .. } | RunOutcome::Unreached { .. } => None,
        _ => scratch
            .marks()
            .iter()
            .find(|candidate| candidate.from == from && candidate.to == to)
            .cloned(),
    }
}

fn shared_lines(lines: &[Line]) -> Vec<crate::textfmt::Line> {
    lines
        .iter()
        .map(|line| crate::textfmt::Line {
            start: line.start,
            end: line.end,
            speaker: line.who.clone(),
            text: line.text.clone(),
        })
        .collect()
}

pub(crate) fn marking_policy_fields() -> Vec<(&'static str, String)> {
    let policy = crate::ui::live_session_policy();
    vec![
        (
            "markingPass",
            crate::policy::stored_word(&policy, "markingPass"),
        ),
        (
            "targetLengthSeconds",
            crate::policy::stored_word(&policy, "targetLengthSeconds"),
        ),
    ]
}

pub fn lines_answer(marks: &Marks, from: u32, to: u32) -> String {
    let rows: Vec<String> = marks
        .lines_with_pause(from, to)
        .into_iter()
        .map(|(line, pause)| {
            format!(
                "{} ({}s pause) [{}-{}] {}: {}",
                line.n,
                trim(pause),
                crate::preview::clock(Some(line.start)),
                crate::preview::clock(Some(line.end)),
                line.who,
                line.text
            )
        })
        .collect();
    tools::ok(&serde_json::json!({ "lines": rows }))
}

pub fn numbered_lines(tree: &Tree, project: &Project) -> (Vec<Line>, Vec<u32>) {
    let mut changes: Vec<u32> = Vec::new();
    let mut seen = 0usize;
    for source in &project.sources {
        let lane = lane_of(source.path.rsplit('/').next().unwrap_or(&source.path));
        let count = transcript_count(tree, &lane);
        if count == 0 {
            continue;
        }
        if seen > 0 {
            changes.push(seen as u32 + 1);
        }
        seen += count;
    }
    (retakes::spoken_lines(tree, project), changes)
}

fn transcript_count(tree: &Tree, lane: &str) -> usize {
    retakes::lane_rows(tree, lane).len()
}

#[derive(Debug, Clone)]
pub struct SessionWord {
    pub match_word: String,
    pub start: f64,
    pub end: f64,
}

pub fn session_words(tree: &Tree, project: &Project) -> Vec<SessionWord> {
    if let Ok(Some(list)) = crate::word_list::load(tree) {
        let lanes: Vec<String> = project
            .sources
            .iter()
            .filter(|source| !crate::sources::is_narrator_mic(source))
            .map(|source| lane_of(source.path.rsplit('/').next().unwrap_or(&source.path)))
            .collect();
        let words: Vec<SessionWord> = list
            .iter()
            .filter(|word| lanes.is_empty() || lanes.contains(&word.source))
            .map(|word| SessionWord {
                match_word: word.match_word.clone(),
                start: word.start,
                end: word.end,
            })
            .collect();
        if !words.is_empty() {
            return words;
        }
    }
    session_words_from_asr(tree, project)
}

fn session_words_from_asr(tree: &Tree, project: &Project) -> Vec<SessionWord> {
    let hz = crate::transcribe::SAMPLE_RATE as f64;
    let mut out = Vec::new();
    for source in &project.sources {
        if crate::sources::is_narrator_mic(source) {
            continue;
        }
        let lane = lane_of(source.path.rsplit('/').next().unwrap_or(&source.path));
        let Ok(Some(doc)) = crate::requests::read_words(tree, &lane) else {
            continue;
        };
        for word in doc.words {
            if word.word.trim().is_empty() {
                continue;
            }
            out.push(SessionWord {
                match_word: crate::word_list::bare(&word.word),
                start: word.start_sample as f64 / hz,
                end: word.end_sample as f64 / hz,
            });
        }
    }
    out
}

fn words_in(lines: &[Line], words: &[SessionWord], from: u32, to: u32) -> Vec<String> {
    let first = lines
        .iter()
        .find(|line| line.n == from)
        .map(|line| line.start);
    let last = lines.iter().find(|line| line.n == to).map(|line| line.end);
    let (Some(start), Some(end)) = (first, last) else {
        return Vec::new();
    };
    words_window(words, Some(start), Some(end))
}

fn words_window(words: &[SessionWord], start: Option<f64>, end: Option<f64>) -> Vec<String> {
    words
        .iter()
        .filter(|word| {
            start.map(|at| word.start >= at).unwrap_or(true)
                && end.map(|at| word.start <= at).unwrap_or(true)
        })
        .map(|word| word.match_word.clone())
        .collect()
}

fn again_second(lines: &[Line], mark: &Mark) -> f64 {
    mark.again
        .and_then(|n| lines.iter().find(|line| line.n == n))
        .map(|line| line.start)
        .unwrap_or(0.0)
}

fn briefing_log(lines: &[Line]) -> String {
    let pauses = lines
        .iter()
        .filter(|line| {
            let previous = lines.iter().find(|other| other.n + 1 == line.n);
            previous.is_some_and(|previous| {
                line.start - previous.end >= crate::tools::retakes::RETAKE_PAUSE_SECONDS
            })
        })
        .count();
    format!(
        ">>> retakes: briefing on {} spoken lines, {pauses} pause(s) of {} s or more",
        lines.len(),
        crate::tools::retakes::RETAKE_PAUSE_SECONDS
    )
}

/// The shipped `retake` prompt, overridable in the settings folder (§04-prepare#6); wrapped by [`system_message`].
pub fn system_wording(paths: &Paths) -> String {
    let shipped = crate::prompts::shipped_text("retake").unwrap_or_default();
    settings::prompt_text(paths, "retake", &shipped).unwrap_or(shipped)
}

pub fn system_message(paths: &Paths, context: &str) -> String {
    crate::prompt_assembly::system_message(
        &wording(paths, "system"),
        "retake",
        &system_wording(paths),
        context,
        false,
        false,
    )
}

fn cache_parts(system: &str, user: &str, model: &str, run: usize) -> Vec<serde_json::Value> {
    let request = crate::llm_cache::Request {
        system,
        user,
        state: "",
        speech: "",
        context: "",
        images: Vec::new(),
        run_index: Some(run as u32),
        model,
        thinking: false,
    };
    crate::llm_cache::parts(&request)
}

pub fn run_key(system: &str, brief: &str, model: &str, run: usize) -> Option<String> {
    crate::llm_cache::key(&cache_parts(system, brief, model, run))
}

fn trim(secs: f64) -> String {
    if (secs - secs.round()).abs() < 1e-9 {
        return format!("{}", secs.round() as i64);
    }
    format!("{:.1}", secs)
}

fn lane_of(name: &str) -> String {
    crate::audio_task::source_lane(name)
}
