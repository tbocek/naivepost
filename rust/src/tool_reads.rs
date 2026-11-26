//! The §3.1 shared reading tools (`get_context`, `get_lines`, `get_events`, `get_frames`), answered from what
//! the calling leg has in hand, so a read returns the seconds the request was built from.

use serde_json::json;

use crate::exchanges::ToolCall;
use crate::roles::Job;
use crate::textfmt::{FrameEvent, Line};
use crate::tools;

pub struct Context<'a> {
    pub user_context: &'a str,
    /// `get_context` answers with the policy fields this job reads, not all of them.
    pub job: Job,
    /// `(name, value)` spelled as `naivepost.json` spells them; the caller knows which its job reads.
    pub policy: &'a [(&'a str, String)],
    /// In the order the request numbered them; `get_lines` counts from 1 over these.
    pub lines: &'a [Line],
    pub events: &'a [FrameEvent],
    pub frames: &'a [f64],
}

/// `None` when the call is the job's own; a bad argument is a [`tools::error`] naming what to send instead.
pub fn dispatch(ctx: &Context, call: &ToolCall) -> Option<String> {
    let args: serde_json::Value = serde_json::from_str(&call.args).unwrap_or_else(|_| json!({}));
    match call.name.as_str() {
        "get_context" => Some(context_of(ctx)),
        "get_lines" => Some(lines_of(ctx, &args)),
        "get_events" => Some(events_of(ctx, &args)),
        "get_frames" => Some(frames_of(ctx, &args)),
        // Not `finish`: every job ends with its own check list.
        _ => None,
    }
}

/// An empty context is an empty field, not an error: "no User Context" is information the model needs.
fn context_of(ctx: &Context) -> String {
    let mut fields = serde_json::Map::new();
    for (name, value) in ctx.policy {
        fields.insert(
            (*name).to_string(),
            serde_json::Value::String(value.clone()),
        );
    }
    tools::ok(&json!({
        "job": job_name(ctx.job),
        "userContext": ctx.user_context,
        "policy": fields,
    }))
}

fn job_name(job: Job) -> &'static str {
    match job {
        Job::Describe => "what is on screen",
        Job::CleanTranscript => "clean transcript",
        Job::Joins => "joins",
        Job::Retakes => "retakes",
        Job::ModelCut => "model cut",
        Job::ClipRules => "captions, speed, effects",
        Job::Narrate => "narration",
        Job::UploadText => "upload text",
        Job::Subtitles => "subtitles in other languages",
    }
}

fn lines_of(ctx: &Context, args: &serde_json::Value) -> String {
    let (Some(from), Some(to)) = (number(args, "from"), number(args, "to")) else {
        return tools::error("get_lines needs \"from\" and \"to\" line numbers");
    };
    if from > to {
        return tools::error(&format!(
            "get_lines was asked from {from} to {to}, which is backwards -- send the smaller number first"
        ));
    }
    if ctx.lines.is_empty() {
        return tools::error("this request carried no transcript lines to read");
    }
    let first = from.max(1.0);
    let last = (to as usize).min(ctx.lines.len());
    if first as usize > last {
        return tools::error(&format!(
            "lines {from}-{to} are outside this block, which runs 1..={}",
            ctx.lines.len()
        ));
    }
    let rows: Vec<String> = (first as usize..=last)
        .filter_map(|index| ctx.lines.get(index - 1))
        .map(|line| {
            format!(
                "{}\t{}\t{}",
                crate::fix_transcripts::stamp_span(line.start, line.end),
                line.speaker,
                line.text
            )
        })
        .collect();
    tools::ok(&json!({"from": first, "to": last, "lines": rows}))
}

/// The EVENT lines whose span touches those seconds (overlap, not containment).
fn events_of(ctx: &Context, args: &serde_json::Value) -> String {
    let (Some(from), Some(to)) = (number(args, "from"), number(args, "to")) else {
        return tools::error("get_events needs \"from\" and \"to\" session seconds");
    };
    let (from, to) = if from <= to { (from, to) } else { (to, from) };
    let rows: Vec<String> = ctx
        .events
        .iter()
        .filter(|event| event.end > from && event.start < to)
        .map(|event| {
            format!(
                "EVENT {}\t{}",
                crate::fix_transcripts::stamp_span(event.start, event.end),
                event.text
            )
        })
        .collect();
    tools::ok(&json!({"from": from, "to": to, "events": rows}))
}

/// Which frame number each stamp is; `clip` is accepted and echoed for §3.7's per-clip passes.
fn frames_of(ctx: &Context, args: &serde_json::Value) -> String {
    if ctx.frames.is_empty() {
        return tools::error("this request carried no frames to read");
    }
    let picked: Vec<f64> = match (number(args, "from"), number(args, "to")) {
        (Some(from), Some(to)) => {
            let (from, to) = if from <= to { (from, to) } else { (to, from) };
            ctx.frames
                .iter()
                .copied()
                .filter(|at| *at >= from && *at < to)
                .collect()
        }
        _ => ctx.frames.to_vec(),
    };
    if picked.is_empty() {
        return tools::error(&format!(
            "no frame falls in that stretch; this batch runs {} to {}",
            tools::mm_ss(ctx.frames[0]),
            tools::mm_ss(*ctx.frames.last().unwrap_or(&0.0)),
        ));
    }
    let frames: Vec<serde_json::Value> = ctx
        .frames
        .iter()
        .enumerate()
        .filter(|(_, at)| picked.contains(at))
        .map(|(index, at)| json!({"frame": index + 1, "at": tools::mm_ss(*at)}))
        .collect();
    tools::ok(&json!({"frames": frames, "already_sent": true}))
}

fn number(args: &serde_json::Value, key: &str) -> Option<f64> {
    match args.get(key)? {
        serde_json::Value::Number(number) => number.as_f64(),
        serde_json::Value::String(text) => text.trim().parse::<f64>().ok(),
        _ => None,
    }
}
