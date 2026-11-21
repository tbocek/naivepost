//! F5.6 S2: the real `youtube` call — §3.9's six tools answered by the rules that already exist.

use crate::clip_pass_ask::wording;
use crate::exchanges::{Message, Mode, Part, ToolCall};
use crate::layout::Tree;
use crate::llm_request;
use crate::produce_details::FrameAt;
use crate::produce_upload as upload;
use crate::project::Publish;
use crate::roles::Job;
use crate::server_leg;
use crate::services::{self, Server};
use crate::settings::{self, Conf, Paths};
use crate::tool_loop;
use crate::tools::Tool;

/// The step name on this call's rows in `requests.tsv` (§09 §10: one line per request).
pub const STEP: &str = "youtube";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Collected {
    pub publish: Publish,
    pub wrote: bool,
    /// Every tool's answer text, in the order it was given, so a test can pin §3.9's wording.
    pub answers: Vec<String>,
}

/// S5's resend: the SAME messages and mode with no `tools` field, dialled through the same timed
/// leg so the refused request and its resend both leave a row behind (§09 §10: one line per
/// request).
#[allow(clippy::too_many_arguments)]
fn resend_without_tools(
    tree: &Tree,
    conversation: &[Message],
    model: &str,
    mode: Mode,
    endpoint: &services::Endpoint,
    base: &crate::requests::Request,
    cancelled: &dyn Fn() -> bool,
    dial_error: &std::rc::Rc<std::cell::RefCell<Option<String>>>,
    spoken: &std::rc::Rc<std::cell::RefCell<String>>,
) -> Result<tool_loop::Turn, String> {
    let bare = llm_request::body(STEP, model, conversation, mode, None, true)?.to_string();
    // §3's patience is for a transient.
    let reply = crate::llm_retry_leg::dial(
        STEP,
        tree,
        base,
        endpoint,
        &bare,
        cancelled,
        &crate::ui::window::log_line,
        &crate::llm_retry_leg::nap,
    );
    match reply.answer {
        Ok(sent) => read_turn(&sent, dial_error, spoken),
        Err(again) => {
            let again = format!("{STEP} call to {model}: {again}");
            dial_error.borrow_mut().get_or_insert(again.clone());
            Err(again)
        }
    }
}

/// Say S5's refusal where every headless flow says its lines: the run's own `log` closure cannot be
/// reached from inside the ask closure (it borrows the loop's state), and the window's log is the
/// sink both a test and the user read. §2 wants this line said ONCE per server, which
/// [`crate::llm_tools_offer`] is what guarantees.
fn say_refused(why: &str) {
    crate::ui::window::log_line(&tool_loop::refused_log(STEP, why));
}

fn read_turn(
    sent: &server_leg::Sent,
    dial_error: &std::rc::Rc<std::cell::RefCell<Option<String>>>,
    spoken: &std::rc::Rc<std::cell::RefCell<String>>,
) -> Result<tool_loop::Turn, String> {
    let reply = llm_request::reply_from(&sent.content_type, &sent.body).inspect_err(|why| {
        dial_error.borrow_mut().get_or_insert(why.clone());
    })?;
    let finishing = reply
        .tool_calls
        .iter()
        .any(|call| call.name == Tool::Finish.name());
    let turn = tool_loop::Turn {
        content: reply.answer().to_string(),
        calls: reply.tool_calls.clone(),
        finish: finishing,
    };
    if !turn.content.trim().is_empty() {
        *spoken.borrow_mut() = turn.content.clone();
    }
    Ok(turn)
}

/// The system message; a User Context adds the precedence rule, as on every other job.
pub fn system(paths: Option<&Paths>, context: &str) -> String {
    crate::prompt_assembly::system_message(
        &wording(paths, "system"),
        "youtube",
        &wording(paths, "youtube"),
        context,
        false,
        false,
    )
}

/// Room left in the request for what the model reads back on later rounds of the same conversation: about three
/// `get_lines` answers of `narrate_pass::GET_LINES_MAX_ROWS` rows.
pub const READ_ROOM_CHARS: usize = 24_000;

/// What the brief may take of the request ([`crate::llm_budget::PROMPT_MAX_CHARS`]): the bound less the system message,
/// the User Context the user message carries ahead of it, and [`READ_ROOM_CHARS`]. 11-scaling's context holds its
/// 45 000-character script, and a brief measured against the whole bound took the request to 164 270 characters.
pub fn brief_budget(system: &str, context: &str) -> usize {
    let around = system.chars().count() + user(context, "x").chars().count();
    crate::llm_budget::PROMPT_MAX_CHARS
        .saturating_sub(around + READ_ROOM_CHARS)
        .min(crate::produce_upload::BRIEF_MAX_CHARS)
}

/// The user message: the User Context block ahead of the brief. The context is what says "pick a frame" or
/// "draw it", what the title should carry and how the description reads, so the call is not made without it.
pub fn user(context: &str, brief: &str) -> String {
    crate::prompt_assembly::user_message(context, "youtube", brief)
}

pub fn messages(system: &str, brief: &str) -> Vec<Message> {
    vec![
        Message {
            role: "system".to_string(),
            parts: vec![Part::Text(system.to_string())],
        },
        Message {
            role: "user".to_string(),
            parts: vec![Part::Text(brief.to_string())],
        },
    ]
}

/// The body of one round: thinking ON (§F5.6 S2, and `prompts::THINKING_ON` lists `youtube`) and
/// the job's tools offered.
pub fn body(model: &str, system: &str, brief: &str) -> Result<String, String> {
    let tools = crate::tools::offered(Job::UploadText);
    let body = llm_request::body(
        STEP,
        model,
        &messages(system, brief),
        // §4 gives the upload text thinking ON; read from the prompt table so this and the retry
        // path below cannot drift apart (§10 §4).
        crate::prompts::mode_of(STEP),
        Some(&tools),
        // §4: every chat call is streamed; the reply is read by response content type
        // (`llm_request::reply_from`), so a plain-JSON fake still answers correctly.
        true,
    )?;
    Ok(body.to_string())
}

/// The frames this call may choose from, as produced-clock moments, plus where each clip begins.
pub struct Frames<'a> {
    /// Every extracted frame on the produced clock, sorted.
    pub moments: &'a [f64],
    /// Each kept clip's start on the produced clock, 1-based `clip` numbers index into this.
    pub starts: &'a [f64],
    pub interval: f64,
    /// The clips [`crate::produce_upload::brief`] was built from, and the narration over them: `get_lines` reads back
    /// through these what the brief's fold left out, stamped as the brief stamps it.
    pub clips: &'a [crate::produce_upload::BriefClip],
    pub narration: &'a [crate::narration::Entry],
}

pub fn call<FLog>(
    tree: &Tree,
    context: &str,
    brief: &str,
    publish: &Publish,
    frames: &Frames,
    edited_by_hand: bool,
    cancelled: &dyn Fn() -> bool,
    mut log: FLog,
) -> Result<Collected, String>
where
    FLog: FnMut(&str),
{
    let paths = settings::from_environment();
    let system = system(paths.as_ref(), context);
    let mut state = State {
        context: context.to_string(),
        publish: publish.clone(),
        wrote: false,
        answers: Vec::new(),
        frames_moments: frames.moments.to_vec(),
        starts: frames.starts.to_vec(),
        interval: frames.interval,
        clips: frames.clips.to_vec(),
        narration: frames.narration.to_vec(),
        edited_by_hand,
    };
    let offered = crate::tools::offered(Job::UploadText);
    // §2: the web tools ride on this job only if a browser can actually be driven, and the reason
    // they do not is said once.
    let web_firefox = paths
        .as_ref()
        .and_then(|paths| settings::read(paths).ok())
        .map(|conf| conf.firefox)
        .unwrap_or_default();
    let (offered, web_line) = crate::llm_web_offer::offer(STEP, &web_firefox, &offered);
    if let Some(line) = web_line {
        log(&line);
    }
    // The first dial error, kept so a call that never got an answer can name the model and the
    // reason instead of reporting an empty success.
    let dial_error: std::rc::Rc<std::cell::RefCell<Option<String>>> =
        std::rc::Rc::new(std::cell::RefCell::new(None));
    let spoken_ref = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let mut rounds = 0u32;
    // Read one dialled response as the loop's turn, recording the prose it spoke. Declared before
    // `ask` because every leg -- the ordinary one and S5's resend-without-tools -- ends by calling
    // it.
    let mut conversation = messages(&system, &user(context, brief));
    let mut ask = |conversation: &[Message], tools: &[Tool]| -> Result<tool_loop::Turn, String> {
        // Settings are re-read per round so an address edited mid-call lands on the next request
        // (§1).
        let conf = match paths.as_ref().map(settings::read) {
            Some(Ok(conf)) => conf,
            Some(Err(reason)) => {
                let why = format!("settings could not be read: {reason}");
                dial_error.borrow_mut().get_or_insert(why.clone());
                return Err(why);
            }
            None => Conf::default(),
        };
        let model = conf.model.clone();
        let mode = crate::prompts::mode_of(STEP);
        rounds += 1;
        // S5: this server has already refused the field -> ask without it and say nothing more.
        let offered = crate::llm_tools_offer::tools_for(&services::llm_endpoint(&conf).url, tools);
        let sent_body =
            match llm_request::body(STEP, &model, conversation, mode, offered.as_deref(), true) {
                Ok(sent_body) => sent_body.to_string(),
                Err(why) => {
                    dial_error
                        .borrow_mut()
                        .get_or_insert(format!("{STEP} call to {model}: {why}"));
                    return Err(format!("{STEP} call to {model}: {why}"));
                }
            };
        let endpoint = services::llm_endpoint(&conf);
        let base = server_leg::base_row(Server::Llm, &model, "chat", "", STEP, "upload");
        // §3's patience, except for a 4xx that refuses the `tools` field: that answer is not
        // transient and the caller's own resend-without-tools is the next move, so the door hands
        // it back unretried.
        let reply = crate::llm_retry_leg::dial(
            STEP,
            tree,
            &base,
            &endpoint,
            &sent_body,
            cancelled,
            &crate::ui::window::log_line,
            &crate::llm_retry_leg::nap,
        );
        let sent = match reply.answer {
            Ok(sent) => sent,
            Err(why) => {
                let why = format!("{STEP} call to {model}: {why}");
                // S5: the loop's first round, offered with tools, and an error that says the FIELD
                // is the problem -- resend the identical request without it, said once. A
                // remembered refusal or a dead server falls through to the plain failure, because
                // re-asking a down box answers the same way.
                if offered.is_some()
                    && rounds == 1
                    && crate::llm_tools_offer::honour_refusal(&endpoint.url, &why, 1)
                {
                    say_refused(&why);
                    rounds += 1;
                    return resend_without_tools(
                        tree,
                        conversation,
                        &model,
                        mode,
                        &endpoint,
                        &base,
                        cancelled,
                        &dial_error,
                        &spoken_ref,
                    );
                }
                dial_error.borrow_mut().get_or_insert(why.clone());
                return Err(why);
            }
        };
        if !sent.ok() {
            // The server's OWN message is what says whether this is a refusal of the `tools` field:
            // §1 keeps the body beside the status for exactly this reason, and "answered 400" alone
            // cannot tell a schema it dislikes from a broken server.
            let why = format!(
                "{STEP} call to {model} at {} answered {}: {}",
                endpoint.url,
                sent.status,
                sent.body.trim()
            );
            // A status answering "the tools field is not supported" arrives as a 400, not as a
            // transport error, so the same door applies here: honour it once and resend without the
            // field.
            if offered.is_some()
                && rounds == 1
                && crate::llm_tools_offer::honour_refusal(&endpoint.url, &why, 1)
            {
                say_refused(&why);
                rounds += 1;
                return resend_without_tools(
                    tree,
                    conversation,
                    &model,
                    mode,
                    &endpoint,
                    &base,
                    cancelled,
                    &dial_error,
                    &spoken_ref,
                );
            }
            dial_error.borrow_mut().get_or_insert(why.clone());
            return Err(why);
        }
        read_turn(&sent, &dial_error, &spoken_ref)
    };
    let mut run_tool = |asked: &ToolCall| -> String {
        // The web tools are answered by the real browser leg (§2), everything else by §3.9's own
        // tools.
        if let Some(answer) = crate::web_browser::dispatch(STEP, &web_firefox, asked) {
            return answer;
        }
        let answer = state.run_tool(asked);
        if answer.is_empty() {
            "ok".to_string()
        } else {
            answer
        }
    };
    // The round lines are said as each round goes, between that round's exchange lines and the next's.
    let run = tool_loop::run_saying(
        STEP,
        std::mem::take(&mut conversation),
        &offered,
        &mut ask,
        &mut run_tool,
        &mut |line| log(line),
    );
    // A round that could not be made is the call's own failure, named: §Failure is specific says
    // which server and why, and the caller writes nothing (S5 keeps the thinking only for a FAILED
    // DRAW).
    // §09 §2 S8: the loop ends a failed ask as `Failed`, with the ask's own sentence (it once ended it as
    // `Exhausted`, and only this side channel told the two apart). What was written before it stands.
    if let tool_loop::Outcome::Failed(why) = &run.outcome {
        if !state.wrote {
            return Err(dial_error
                .borrow_mut()
                .take()
                .unwrap_or_else(|| why.clone()));
        }
    }
    let text = if spoken_ref.borrow().trim().is_empty() {
        state.content_of(&run).unwrap_or_default()
    } else {
        spoken_ref.borrow().clone()
    };
    state.wrote |= peel_into(
        &mut state.publish,
        &text,
        &state.starts,
        &state.frames_moments,
    );
    // A run that ended with the model still asking (§2 S4) and nothing written is no answer: handed on as an empty
    // one, the walk filled the gap with three frames off the cut and made the first the thumbnail (11-scaling,
    // 2026-11-20, a slide where the context asked for the title slide).
    if run.outcome == tool_loop::Outcome::Exhausted && !state.wrote {
        return Err(no_answer_reason());
    }
    Ok(Collected {
        publish: state.publish,
        wrote: state.wrote,
        answers: state.answers,
    })
}

/// Why a call that ran out of rounds with nothing written fails.
pub fn no_answer_reason() -> String {
    format!(
        "{STEP}: the model gave no upload text -- it was still asking for tools after {} rounds",
        crate::roles::TOOL_ROUNDS
    )
}

struct State {
    publish: Publish,
    wrote: bool,
    answers: Vec<String>,
    frames_moments: Vec<f64>,
    starts: Vec<f64>,
    interval: f64,
    clips: Vec<crate::produce_upload::BriefClip>,
    narration: Vec<crate::narration::Entry>,
    edited_by_hand: bool,
    /// The User Context, which `get_context` hands back (§3.1).
    context: String,
}

impl State {
    fn run_tool(&mut self, asked: &ToolCall) -> String {
        let args: serde_json::Value =
            serde_json::from_str(&asked.args).unwrap_or(serde_json::Value::Null);
        let text = || string_of(&args, "text");
        match asked.name.as_str() {
            n if n == Tool::SetTitle.name() => {
                let box_ = self.publish.title_box.unwrap_or_default();
                let answer = upload::set_title(&self.publish, &text(), &box_, self.edited_by_hand);
                self.publish.thumb_title = text();
                self.publish.title = text();
                self.wrote = true;
                self.answers.push(answer.answer.clone());
                answer.answer
            }
            n if n == Tool::SetDescription.name() => {
                let answer = upload::set_description(&text());
                self.publish.description = text();
                self.wrote = true;
                self.answers.push(answer.clone());
                answer
            }
            n if n == Tool::PickFrame.name() => {
                let clip = usize_of(&args, "clip").unwrap_or(0);
                let offset = number_of(&args, "offset").unwrap_or(0.0);
                match upload::pick_frame(clip, offset, &self.starts, &self.frames_moments) {
                    Ok(picked) => {
                        self.publish.own = true;
                        self.publish.frames = vec![format!("frame:{:.1}", picked.taken)];
                        self.wrote = true;
                        self.answers.push(picked.answer.clone());
                        if !self.publish.prompt.trim().is_empty() {
                            let answer = format!(
                                "{} — the edit instruction ({}) is kept but nothing will be drawn: \
                                 the picked frame is the thumbnail",
                                picked.answer, self.publish.prompt
                            );
                            self.answers.pop();
                            self.answers.push(answer.clone());
                            return answer;
                        }
                        picked.answer
                    }
                    Err(why) => {
                        self.answers.push(why.clone());
                        why
                    }
                }
            }
            n if n == Tool::SetThumbnailInstruction.name() => {
                let negative = string_of(&args, "negative");
                let negative = if negative.is_empty() {
                    None
                } else {
                    Some(negative.as_str())
                };
                match upload::set_thumbnail_instruction(self.publish.own, &text(), negative) {
                    Ok(answer) => {
                        self.publish.prompt = text();
                        if let Some(neg) = negative {
                            self.publish.negative = neg.to_string();
                        }
                        self.wrote = true;
                        self.answers.push(answer.clone());
                        answer
                    }
                    Err(why) => {
                        self.answers.push(why.clone());
                        why
                    }
                }
            }
            n if n == Tool::GetFrames.name() => {
                let clip = usize_of(&args, "clip").unwrap_or(0);
                let at = number_of(&args, "at");
                let span = clip_span(&self.starts, clip);
                let candidates = crate::produce_upload_frames::get_frames(
                    &self.frames_moments,
                    span.0,
                    span.1,
                    at,
                    self.interval,
                );
                let answer = format!(
                    "{} candidate frame(s) in clip {clip}: {}",
                    candidates.len(),
                    candidates
                        .iter()
                        .map(|at| format!("{:.1}", at))
                        .collect::<Vec<String>>()
                        .join(", ")
                );
                self.answers.push(answer.clone());
                answer
            }
            // S1's escape hatch: a folded brief tells the model to read the rest with `get_lines`,
            // so this arm is what makes that sentence a promise rather than a dead end.
            // `get_events` reads the same clip blocks: what was on screen is their SEEN lines, on the produced clock this brief speaks
            // (first rewrite: offered, and answered "no such tool for this job").
            n if n == Tool::GetLines.name() || n == Tool::GetEvents.name() => {
                let from = number_of(&args, "from").unwrap_or(0.0);
                let to = number_of(&args, "to").unwrap_or(f64::MAX);
                let answer = upload::read_back(&self.clips, &self.narration, from, to);
                self.answers.push(answer.clone());
                answer
            }
            n if n == Tool::Finish.name() => {
                let missing =
                    upload::finish_needs(&self.publish.thumb_title, &self.publish.description);
                let answer = if missing.is_empty() {
                    "finished".to_string()
                } else {
                    // S8 keeps the previous value for what is missing, so `finish` NAMES it rather
                    // than quietly shipping last run's words under this video.
                    format!("still missing: {}", missing.join(", "))
                };
                self.answers.push(answer.clone());
                answer
            }
            n if n == Tool::GetContext.name() => {
                let read = crate::tool_reads::Context {
                    user_context: &self.context,
                    job: Job::UploadText,
                    policy: &[],
                    lines: &[],
                    events: &[],
                    frames: &[],
                };
                let answer = crate::tool_reads::dispatch(&read, asked).unwrap_or_default();
                self.answers.push(answer.clone());
                answer
            }
            other => format!("no such tool for this job: {other}"),
        }
    }

    fn content_of(&self, run: &tool_loop::Run) -> Option<String> {
        let text = run
            .messages
            .iter()
            .filter(|m| m.role == "assistant")
            .map(|m| {
                m.parts
                    .iter()
                    .map(|part| match part {
                        Part::Text(text) => text.as_str(),
                        Part::Image(_) | Part::Call { .. } => "",
                    })
                    .collect::<String>()
            })
            .collect::<Vec<String>>()
            .join("\n");
        (!text.trim().is_empty()).then_some(text)
    }
}

/// A clip's `(start, end)` on the produced clock.
fn clip_span(starts: &[f64], clip: usize) -> (f64, f64) {
    let Some(index) = clip.checked_sub(1) else {
        return (0.0, f64::MAX);
    };
    let Some(&start) = starts.get(index) else {
        return (0.0, f64::MAX);
    };
    let end = starts.get(index + 1).copied().unwrap_or(f64::MAX);
    (start, end)
}

/// Apply §3.9's prose fallback to the record: `TITLE:`/`THUMBNAIL:`/description off the front of the reply.
/// Returns whether anything landed.
fn peel_into(publish: &mut Publish, reply: &str, starts: &[f64], frames: &[f64]) -> bool {
    let (title, thumbnail, description) = upload::peel(reply);
    let mut wrote = false;
    if let Some(title) = title {
        publish.thumb_title = title.clone();
        publish.title = title;
        wrote = true;
    }
    if let Some(thumbnail) = thumbnail {
        match crate::produce_details::frame_line(thumbnail.trim()) {
            Some(FrameAt::Clip(clip, offset)) => {
                if let Ok(picked) = upload::pick_frame(clip, offset, starts, frames) {
                    publish.own = true;
                    publish.frames = vec![format!("frame:{:.1}", picked.taken)];
                }
            }
            Some(FrameAt::Seconds(at)) => {
                publish.own = true;
                publish.frames = vec![format!("frame:{at:.1}")];
            }
            None => publish.prompt = thumbnail,
        }
        wrote = true;
    }
    if let Some(description) = description {
        publish.description = description;
        wrote = true;
    }
    wrote
}

fn string_of(args: &serde_json::Value, key: &str) -> String {
    args.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

fn number_of(args: &serde_json::Value, key: &str) -> Option<f64> {
    let value = args.get(key)?;
    if let Some(number) = value.as_f64() {
        return Some(number);
    }
    value.as_str()?.trim().parse().ok()
}

fn usize_of(args: &serde_json::Value, key: &str) -> Option<usize> {
    number_of(args, key).map(|number| number.max(0.0) as usize)
}
