//! F1.8 Fix's request leg (§02-services §2: thinking off, "the same lines respelled; times and speakers unchanged"):
//! one chat call per block; [`crate::fix_transcripts`] holds the rules and refuses a moved count, time or speaker.

use crate::describe_call::wording;
use crate::exchanges::{Message, Part};
use crate::fix_transcripts::{self, Reply};
use crate::layout::Tree;
use crate::llm_request;
use crate::services::{self, Server};
use crate::settings::{self, Paths};
use crate::textfmt::{FrameEvent, Line};
use crate::tools::Tool;

pub const STEP: &str = fix_transcripts::FIX_STEP;

/// One row per recording, a dial (`program: TEXT_TASK`); a source with no transcript fails naming what is missing.
pub fn stage(project: &crate::project::Project) -> crate::run_stages::Stage {
    let tasks: Vec<crate::run_stages::Task> = project
        .sources
        .iter()
        .filter(|source| !source.clip)
        .map(|source| crate::run_stages::Task {
            label: format!("fixing {}", crate::audio_task::source_lane(&source.path)),
            program: crate::run_stages::TEXT_TASK.to_string(),
            // What the door cannot read off the session: the recording kind and whether its words are narration.
            args: vec![
                source.path.clone(),
                if source.footage {
                    "video".to_string()
                } else {
                    "audio".to_string()
                },
                if crate::sources::is_narrator_mic(source) && source.narrator == 1 {
                    "1".to_string()
                } else {
                    "0".to_string()
                },
            ],
        })
        .collect();
    crate::run_stages::Stage {
        track: crate::runqueue::TRACK_FIX,
        name: "fix",
        phase: 2,
        of: 2,
        kind: "chunk",
        // Placement first, merge last; §F1.13's word list before the merge, whose marking pass reads it.
        tasks: crate::fix_session::placement_rows(project)
            .into_iter()
            .chain(tasks)
            .chain(crate::word_list::row(project))
            .chain(crate::fix_session::merge_rows(project))
            .collect(),
    }
}

pub fn run_task(task: &crate::run_stages::Task, log: &mut impl FnMut(&str)) -> Result<(), String> {
    let paths = settings::from_environment()
        .ok_or("nowhere to keep the settings -- neither XDG_CONFIG_HOME nor HOME is set")?;
    let session = crate::startup::open_dir();
    let tree = Tree::new(&session)
        .map_err(|_| format!("{}: not a project folder to fix into", session.display()))?;
    let source = task
        .args
        .first()
        .cloned()
        .ok_or("the fix row names no source")?;
    let lane = crate::audio_task::source_lane(&source);
    let is_video = task.args.get(1).map(String::as_str) == Some("video");
    let is_commentary = task.args.get(2).map(String::as_str) == Some("1");
    let conf = settings::read(&paths).unwrap_or_default();
    stage_chunk(&tree, &paths, &conf, &lane, is_video, is_commentary, log)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn stage_chunk(
    tree: &Tree,
    paths: &Paths,
    conf: &settings::Conf,
    lane: &str,
    is_video: bool,
    is_commentary: bool,
    log: &mut impl FnMut(&str),
) -> Result<usize, String> {
    let lines = fix_transcripts::load_transcript(tree, lane)?;
    if lines.is_empty() {
        log(&format!(
            ">>> [{lane}] nothing to fix -- the transcript is empty"
        ));
        return Ok(0);
    }
    // §F1.8 S2's cross-source grounding is `crate::fix_session::session_fix`'s; this door fixes one source.
    let every_line: Vec<(String, Line)> = lines
        .iter()
        .cloned()
        .map(|line| (lane.to_string(), line))
        .collect();
    let every_event: Vec<(String, FrameEvent)> = fix_transcripts::load_events(tree, lane)
        .into_iter()
        .map(|event| (lane.to_string(), event))
        .collect();

    let blocks = fix_transcripts::blocks(&lines);
    let total = blocks.len();
    let prompt = cache_prompt(paths, &user_context(tree));
    let mut fixed: Vec<Line> = Vec::with_capacity(lines.len());
    let mut asked = 0usize;
    let mut from_cache = 0usize;
    let mut unreached = false;
    for (index, block) in blocks.into_iter().enumerate() {
        log(&fix_transcripts::checkpoint(index + 1, total, lane));
        let (from, to) = fix_transcripts::context_window(
            block.first().map(|line| line.start).unwrap_or(0.0),
            block.last().map(|line| line.end).unwrap_or(0.0),
        );
        let context = fix_transcripts::context_text(from, to, lane, &[], &every_line, &every_event);
        // §F1.8 S3: a block is stored under its own rows, so a re-run costs nothing.
        let cached = fix_transcripts::cached_block(tree, &prompt, &block);
        let hit = cached.is_some();
        let outcome = match cached {
            Some(reply) => {
                from_cache += 1;
                fix_transcripts::stored_block(&block, &context, reply)?
            }
            // The server gave this recording no answer: its later blocks are not asked of it again.
            None if unreached => fix_transcripts::heard_block(&block),
            None => {
                asked += 1;
                fix_transcripts::fix_block(&block, &context, ask_for(tree, paths, conf))?
            }
        };
        if let (Some(why), false) = (&outcome.unreached, unreached) {
            log(&fix_transcripts::unreached_log(lane, why));
        }
        unreached = unreached || outcome.unreached.is_some();
        if !outcome.valid && outcome.unreached.is_none() {
            log(&fix_transcripts::give_up_log(lane, index, total));
        }
        // Filed whatever the outcome, unless just read back or never answered (its raw text would replay as a fix).
        if !hit && outcome.unreached.is_none() {
            if let Err(err) = fix_transcripts::store_block(tree, &prompt, &block, &outcome.lines) {
                log(&format!("!!! could not keep the fix: {err}"));
            }
        }
        fixed.extend(outcome.lines);
    }
    fix_transcripts::write_fixed(tree, lane, is_video, is_commentary, &fixed)?;
    // Cache-answered blocks say nothing; `requests.tsv` files every cache hit.
    let _ = (asked, from_cache);
    Ok(total)
}

pub fn ask_for<'a>(
    tree: &'a Tree,
    paths: &'a Paths,
    conf: &'a settings::Conf,
) -> impl FnMut(&str) -> Result<Vec<Reply>, String> + 'a {
    move |message: &str| ask_once(tree, paths, conf, message)
}

/// One chat call, answered by one `fix_line` call a line (§3.3); every dial writes a timed `requests.tsv` row
/// (§09 §10). The call is asked for outright: the fixer does not think, so nothing is lost by it, and a profile's
/// older wording, which asks for the rows back, is answered through the tool as well.
pub fn ask_once(
    tree: &Tree,
    paths: &Paths,
    conf: &settings::Conf,
    message: &str,
) -> Result<Vec<Reply>, String> {
    let system = fix_system(paths);
    let context = crate::project::load(tree.dir())
        .map(|project| project.context)
        .unwrap_or_default();
    let user = crate::prompt_assembly::user_message(
        &crate::prompt_assembly::without_script(&context),
        STEP,
        message,
    );
    let messages = vec![
        Message {
            role: "system".to_string(),
            parts: vec![Part::Text(system)],
        },
        Message {
            role: "user".to_string(),
            parts: vec![Part::Text(user)],
        },
    ];
    let endpoint = services::llm_endpoint(conf);
    let base = crate::server_leg::base_row(Server::Llm, &conf.model, "POST", "", STEP, "fix");
    let build = |tools: Option<&[Tool]>| -> Result<String, String> {
        let mut body = llm_request::body(
            STEP,
            &conf.model,
            &messages,
            crate::prompts::mode_of(STEP),
            tools,
            true,
        )?;
        body["temperature"] = serde_json::json!(fix_transcripts::FIX_TEMPERATURE);
        if tools.is_some() {
            body["tool_choice"] = serde_json::json!("required");
        }
        Ok(body.to_string())
    };
    // A server that does not answer costs this block its fix, not the run; unfiled, the next run asks again. One
    // that refuses the `tools` field is asked again without it, and answers with the rows (§09 §2 S5).
    let sent = match crate::llm_tool_refusal_leg::dial_honouring_refusal(
        STEP,
        &endpoint.url,
        Some(&crate::tools::offered(crate::roles::Job::CleanTranscript)),
        &build,
        &|body: &str| {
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
    ) {
        Ok(sent) => sent,
        Err(why) => {
            return Ok(vec![Reply::Unreached(format!(
                "{STEP} call to {}: {why}",
                conf.model
            ))]);
        }
    };
    let reply = llm_request::reply_from(&sent.content_type, &sent.body)
        .map_err(|why| format!("{STEP}: {why}"))?;
    let name = Tool::FixLine.name();
    let fixes: Vec<Reply> = reply
        .tool_calls
        .iter()
        .filter(|call| call.name == name)
        .filter_map(|call| serde_json::from_str::<serde_json::Value>(&call.args).ok())
        .filter_map(|args| {
            Some(Reply::Fix {
                n: u32::try_from(args.get("n")?.as_u64()?).ok()?,
                text: args.get("text")?.as_str()?.trim().to_string(),
            })
        })
        .collect();
    if !fixes.is_empty() {
        return Ok(fixes);
    }
    let rows = fix_transcripts::answered_rows(reply.answer());
    if rows.is_empty() {
        let answer = reply.answer().trim();
        if !answer.is_empty() && !answer.contains('\n') && !answer.contains('\t') {
            return Ok(vec![Reply::Bare(answer.to_string())]);
        }
        return Ok(vec![Reply::Unreadable(
            fix_transcripts::NO_LINES.to_string(),
        )]);
    }
    Ok(rows.into_iter().map(Reply::Row).collect())
}

/// The fix wording and the User Context: a change to either asks every block again.
pub fn cache_prompt(paths: &Paths, context: &str) -> String {
    format!(
        "{}\n\n{}\ntemperature {}",
        fix_system(paths),
        crate::prompt_assembly::without_script(context),
        fix_transcripts::FIX_TEMPERATURE
    )
}

fn user_context(tree: &Tree) -> String {
    crate::project::load(tree.dir())
        .map(|project| project.context)
        .unwrap_or_default()
}

fn fix_system(paths: &Paths) -> String {
    crate::prompt_assembly::system_message(
        &wording(paths, "system"),
        "fix",
        &wording(paths, "fix"),
        "",
        false,
        false,
    )
}
