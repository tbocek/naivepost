//! F1.7 Describe (`spec/04-prepare.md`): a footage source's frames into an event log.

use std::path::Path;

use crate::clock::frame_name;
use crate::layout::Tree;
use crate::prepare::EXTRACTION_GRID;
use crate::roles::VISION_FRAMES_PER_CALL;
use crate::tools::describe::{self, Batch, Event};

pub const STEP: &str = "describe";

/// `P.machine.describeFramesPerReq`
pub const FRAMES_PER_REQ: usize = VISION_FRAMES_PER_CALL as usize;

/// `P.machine.describeFrameWidth`
pub const FRAME_WIDTH: u32 = describe_frame_width();

const fn describe_frame_width() -> u32 {
    crate::frames::LLM_FRAME_WIDTH
}

/// S0: frames off F1.6's 250 ms grid; inside a scene the wait doubles from `freq` up to `longest` (F1.6 S6's
/// back-off), a new scene starts at `freq` again.
pub fn pick_frames_backed(
    changes: &[f64],
    duration: f64,
    grid: f64,
    freq: f64,
    longest: f64,
) -> Vec<f64> {
    if duration <= 0.0 || grid <= 0.0 || freq <= 0.0 {
        return Vec::new();
    }
    let mut starts: Vec<f64> = vec![0.0];
    starts.extend(
        changes
            .iter()
            .filter(|at| **at > 0.0 && **at < duration)
            .copied(),
    );
    starts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let mut out: Vec<f64> = Vec::new();
    for (index, start) in starts.iter().enumerate() {
        let end = starts.get(index + 1).copied().unwrap_or(duration);
        // Snapped up onto the grid, so a change at 3.12 s names the frame at 3.25 s, not one before the change.
        let first = snap_up(*start, grid, duration);
        push_frame(&mut out, first);
        let (mut at, mut wait) = (first, freq);
        loop {
            at += wait;
            if at >= end - 1e-9 {
                break;
            }
            push_frame(&mut out, snap_up(at, grid, duration));
            wait = (wait * 2.0).min(longest.max(freq));
        }
    }
    out
}

fn snap_up(at: f64, grid: f64, duration: f64) -> f64 {
    let steps = (at / grid).ceil();
    let snapped = steps * grid;
    if snapped >= duration {
        // The last grid step inside the take: a change in the final quarter second gets a frame that exists.
        let last = ((duration - grid).max(0.0) / grid).floor() * grid;
        last.max(0.0)
    } else {
        snapped
    }
}

fn push_frame(out: &mut Vec<f64>, at: f64) {
    if out.last().is_some_and(|last| (*last - at).abs() < 1e-9) {
        return;
    }
    out.push(at);
}

pub fn every_frame_refusal(base: &str) -> String {
    format!("{base} was extracted as every-frame; describe needs the 250 ms grid -- rerun Prepare")
}

pub fn is_every_frame(frames: &[f64], grid: f64) -> bool {
    if frames.len() < 2 || grid <= 0.0 {
        return false;
    }
    frames.windows(2).all(|pair| pair[1] - pair[0] < grid / 2.0)
}

pub fn refuse_missing(frames: &[f64]) -> Option<String> {
    if frames.is_empty() {
        return Some("no frames to describe -- the frames folder is empty".to_string());
    }
    None
}

pub fn sorted(frames: &[f64]) -> Vec<f64> {
    let mut out = frames.to_vec();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    out
}

pub fn scale_plan(width: u32) -> Vec<String> {
    vec!["-vf".to_string(), format!("scale={width}:-2")]
}

/// The stored frame's own clock name (`base` + `at`), so `events.tsv` and `.llmframes/` name the same instant.
pub fn scaled_name(base: f64, at: f64) -> String {
    format!("{}.jpg", frame_name(base + at))
}

pub fn hearing_log(video: &str, audio: &str, offset_secs: f64) -> String {
    format!(
        ">>> [{video}] hearing {audio} alongside it, starting {} s in",
        trim_seconds(offset_secs)
    )
}

pub(crate) fn trim_seconds(secs: f64) -> String {
    if (secs - secs.round()).abs() < 1e-9 {
        return format!("{}", secs.round() as i64);
    }
    let text = format!("{secs:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[derive(Debug, Clone, PartialEq)]
pub struct EventRow {
    pub at: f64,
    pub text: String,
}

pub fn parse_events(tsv: &str) -> Vec<EventRow> {
    let mut out = Vec::new();
    for line in tsv.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        let mut fields = line.splitn(3, '\t');
        let at = match fields.next().and_then(|head| head.parse::<f64>().ok()) {
            Some(at) => at,
            None => continue,
        };
        let first = match fields.next() {
            Some(first) => first,
            None => continue,
        };
        // Three fields and a numeric middle: §6's shape, so the text is the third field.
        let text = match (first.parse::<f64>(), fields.next()) {
            (Ok(_), Some(text)) => text,
            _ => first,
        };
        out.push(EventRow {
            at,
            text: text.to_string(),
        });
    }
    out
}

/// S2: the chunks already done, as start indices into `frames`.
pub fn starts_already_logged(rows: &[EventRow], frames: &[f64], per_req: usize) -> Vec<usize> {
    chunk_plan(frames, per_req)
        .into_iter()
        .filter(|start| {
            let at = match frames.get(*start) {
                Some(at) => *at,
                None => return false,
            };
            rows.iter().any(|row| (row.at - at).abs() < 1e-9)
        })
        .collect()
}

/// S2: the last [`describe::RECENT_EVENTS`] rows, oldest first.
pub fn seed_history(rows: &[EventRow]) -> Vec<String> {
    let keep = describe::RECENT_EVENTS;
    rows.iter()
        .rev()
        .take(keep)
        .rev()
        .map(|row| row.text.clone())
        .collect()
}

pub fn seed_state(state_txt: Option<&str>) -> String {
    match state_txt.map(str::trim) {
        Some(text) if !text.is_empty() => text.to_string(),
        _ => "Recording just started.".to_string(),
    }
}

pub fn read_state(tree: &Tree, lane: &str) -> Option<String> {
    std::fs::read_to_string(tree.describe_state(lane)).ok()
}

pub fn read_events(tree: &Tree, lane: &str) -> Vec<EventRow> {
    std::fs::read_to_string(tree.events_tsv(lane))
        .map(|text| parse_events(&text))
        .unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stamp {
    pub at: f64,
    pub new_scene: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Speech {
    pub before: Vec<String>,
    pub during: Vec<String>,
    pub after: Vec<String>,
}

/// S3: the whole user message, in the spec's exact order.
pub fn message(
    context: &str,
    state: &str,
    from: f64,
    to: f64,
    last_events: &[String],
    speech: &Speech,
    stamps: &[Stamp],
) -> String {
    let mut out = String::new();
    if !context.trim().is_empty() {
        out.push_str(context.trim_end());
        out.push('\n');
    }
    out.push_str(&format!("STATE so far: {state}\n"));
    out.push_str(&format!(
        "Frames cover t={}s to t={}s. A frame marked NEW SCENE is the first after a scene change.\n",
        trim_seconds(from),
        trim_seconds(to)
    ));
    if !last_events.is_empty() {
        out.push_str("Just before this: ");
        out.push_str(&last_events.join(" | "));
        out.push('\n');
    }
    out.push_str(&describe::speech_block(
        &speech.before,
        &speech.during,
        &speech.after,
    ));
    let total = stamps.len();
    for (index, stamp) in stamps.iter().enumerate() {
        let label = if stamp.new_scene { ", NEW SCENE" } else { "" };
        out.push_str(&format!(
            "[+{}s] FRAME {} of {}{label}\n",
            stamp_text(stamp.at),
            index + 1,
            total
        ));
    }
    out
}

/// `[+0.8s]`: one decimal, no unit inside the brackets (§F1.7's layout).
fn stamp_text(at: f64) -> String {
    format!("{at:.1}")
}

pub fn cache_key(system: &str, content: &str, images: &[Vec<u8>], model: &str) -> String {
    let request = crate::llm_cache::Request {
        system,
        user: content,
        state: "",
        speech: "",
        context: "",
        images: images
            .iter()
            .map(|bytes| crate::llm_request::data_url(bytes, "image/jpeg"))
            .collect(),
        run_index: None,
        model,
        // §2: thinking is off for this job.
        thinking: false,
    };
    // `key` refuses only an empty list or a value JSON cannot encode; neither is reachable here.
    crate::llm_cache::key(&crate::llm_cache::parts(&request)).expect("a describe ask always keys")
}

pub fn cached_reply(tree: &Tree, key: &str) -> Option<String> {
    crate::llm_cache::read_at(tree, STEP, key)
}

pub fn store_reply(tree: &Tree, key: &str, reply: &str) -> Result<(), String> {
    match crate::llm_cache::store_at(tree, STEP, key, reply) {
        crate::llm_cache::Stored::Failed(reason) => Err(reason),
        _ => Ok(()),
    }
}

/// §3.2's prose floor: "EVENT [+14.2s]: …" and "STATE: …" lines read into the tool calls they stand for.
pub fn prose_calls(reply: &str, stamps: &[f64]) -> Vec<(String, serde_json::Value)> {
    let mut calls = Vec::new();
    // A label counts only where it starts a line, and the last labelled line is the answer: a thinking model writes
    // drafts ("**Drafting EVENT:**") before it.
    let state_label = regex::Regex::new(r"(?m)^[ \t]*STATE:").expect("a fixed pattern");
    let (rest, state) = match state_label.find_iter(reply).last() {
        Some(found) => (
            &reply[..found.start()],
            Some(flatten_line(&reply[found.end()..])),
        ),
        None => (reply, None),
    };
    let stamped = regex::Regex::new(
        r"(?m)^[ \t]*EVENT\s*\[\s*([+-]?[0-9]+(?:\.[0-9]+)?)\s*s?\s*\]\s*:\s*(.*)$",
    )
    .expect("a fixed pattern");
    for line in stamped.captures_iter(rest) {
        let Ok(at) = line[1].parse::<f64>() else {
            continue;
        };
        let nearest = stamps
            .iter()
            .enumerate()
            .min_by(|a, b| (a.1 - at).abs().total_cmp(&(b.1 - at).abs()));
        if let Some((index, offset)) = nearest {
            let text = flatten_line(&line[2]);
            if (offset - at).abs() <= PROSE_SNAP_SECONDS && reads_as_an_event(&text) {
                calls.push((
                    "record_event".to_string(),
                    serde_json::json!({ "frame": index + 1, "text": text }),
                ));
            }
        }
    }
    if calls.is_empty() && !stamps.is_empty() {
        let event_label = regex::Regex::new(r"(?m)^[ \t]*EVENT:").expect("a fixed pattern");
        let event = match event_label.find_iter(rest).last() {
            Some(found) => Some(flatten_line(&rest[found.end()..])),
            None if state.is_some() => Some(flatten_line(rest)),
            None => None,
        };
        if let Some(text) = event.filter(|text| reads_as_an_event(text)) {
            calls.push((
                "record_event".to_string(),
                serde_json::json!({ "frame": 1, "text": text }),
            ));
        }
    }
    if let Some(text) = state.filter(|text| reads_as_an_event(text)) {
        calls.push(("set_state".to_string(), serde_json::json!({ "text": text })));
    }
    calls
}

/// An event is a sentence or two; a longer line is the model's notes with a label in front.
pub const PROSE_LINE_MAX: usize = 400;

pub fn reads_as_an_event(text: &str) -> bool {
    !text.is_empty() && text.chars().count() <= PROSE_LINE_MAX && !text.contains("**")
}

pub const PROSE_SNAP_SECONDS: f64 = 1.0;

pub(crate) fn flatten_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Frames counted from 1 as the request numbers them: an answer naming frame 0 and none past `count - 1` counted
/// from zero, so its `record_event`s move up by one. Per answer, never across answers.
pub fn counted_from_one(
    calls: Vec<(String, serde_json::Value)>,
    count: usize,
) -> Vec<(String, serde_json::Value)> {
    let frame_of = |args: &serde_json::Value| args.get("frame").and_then(|v| v.as_u64());
    let from_zero = calls
        .iter()
        .any(|(name, args)| name == "record_event" && frame_of(args) == Some(0));
    // An answer that also names a frame by its stamped second, or the last frame by its number, did not count from 0.
    let all_from_zero = calls
        .iter()
        .filter(|(name, _)| name == "record_event")
        .all(|(_, args)| frame_of(args).is_some_and(|frame| (frame as usize) < count));
    if !from_zero || !all_from_zero {
        return calls;
    }
    calls
        .into_iter()
        .map(|(name, mut args)| {
            if name == "record_event" {
                if let Some(frame) = frame_of(&args) {
                    args["frame"] = serde_json::json!(frame + 1);
                }
            }
            (name, args)
        })
        .collect()
}

pub fn apply_tool(batch: &mut Batch, name: &str, args: &serde_json::Value) -> String {
    match name {
        "record_event" => {
            let frame = args.get("frame").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let calm = args.get("calm").and_then(|v| v.as_bool()).unwrap_or(false);
            batch.record_event(frame, text, calm)
        }
        "set_state" => {
            let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
            batch.set_state(text)
        }
        "finish" => {
            let missing = batch.finish();
            if missing.is_empty() {
                crate::tools::ok(&serde_json::json!({"missing": 0}))
            } else {
                let frames: Vec<usize> = missing.iter().map(|m| m.frame).collect();
                crate::tools::ok(&serde_json::json!({
                    "missing": frames.len(),
                    "frames": frames,
                    "first_frame_has_no_history": missing.iter().any(|m| m.reason
                        == describe::MissingReason::FirstFrameWithNoHistory),
                }))
            }
        }
        other => crate::tools::error(&format!(
            "unknown tool {other} -- describe answers record_event, set_state and finish here; get_events, get_frames, get_context and speech_around are answered by the caller (see describe_call::read_answers)"
        )),
    }
}

pub fn events_rows(
    frames: &[f64],
    events: &[Event],
    has_history: bool,
    batch_end: f64,
) -> Vec<String> {
    let mut rows = Vec::new();
    for (index, at) in frames.iter().enumerate() {
        let frame = index + 1;
        let end = frames.get(index + 1).copied().unwrap_or(batch_end);
        let cold_opening = frame == 1 && !has_history;
        let text = match events.iter().find(|event| event.frame == frame) {
            Some(event) if cold_opening && describe::is_same(&event.text) => {
                Batch::SAME_WITHOUT_HISTORY.to_string()
            }
            Some(event) => event.text.clone(),
            None if cold_opening => Batch::SAME_WITHOUT_HISTORY.to_string(),
            None => "same".to_string(),
        };
        rows.push(crate::textfmt::event_row(*at, end, &text));
    }
    rows
}

pub fn state_line(state: Option<&str>) -> String {
    state.unwrap_or("").to_string()
}

pub fn write_chunk(
    tree: &Tree,
    lane: &str,
    rows: &[String],
    state: Option<&str>,
) -> Result<(), String> {
    std::fs::create_dir_all(tree.describe_dir(lane))
        .map_err(|err| format!("{}: {err}", tree.describe_dir(lane).display()))?;
    if !rows.is_empty() {
        // The chunk's rows replace any an earlier run logged over the same seconds (under another scene pick); the file
        // is written whole, in time order, through a `.part`.
        let at_of = |row: &str| {
            row.split('\t')
                .next()
                .and_then(|at| at.trim().parse::<f64>().ok())
        };
        // First row's start to last row's end (the start where a row names no end).
        let end_of = |row: &str| {
            row.split('\t')
                .nth(1)
                .and_then(|end| end.trim().parse::<f64>().ok())
                .or_else(|| at_of(row))
        };
        let lo = rows
            .iter()
            .filter_map(|row| at_of(row))
            .fold(f64::INFINITY, f64::min);
        let hi = rows
            .iter()
            .filter_map(|row| end_of(row))
            .fold(f64::NEG_INFINITY, f64::max);
        let path = tree.events_tsv(lane);
        let held = std::fs::read_to_string(&path).unwrap_or_default();
        let mut all: Vec<(f64, String)> = held
            .lines()
            .filter(|line| !line.trim().is_empty())
            .filter_map(|line| {
                let at = at_of(line)?;
                (at < lo - 1e-9 || at >= hi - 1e-9).then(|| (at, line.to_string()))
            })
            .collect();
        all.extend(
            rows.iter()
                .filter_map(|row| Some((at_of(row)?, row.clone()))),
        );
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let text: String = all.iter().map(|(_, line)| format!("{line}\n")).collect();
        let part = path.with_extension("tsv.part");
        std::fs::write(&part, text).map_err(|err| format!("{}: {err}", part.display()))?;
        std::fs::rename(&part, &path).map_err(|err| format!("{}: {err}", path.display()))?;
    }
    std::fs::write(tree.describe_state(lane), state_line(state))
        .map_err(|err| format!("state.txt: {err}"))
}

pub fn chunk_plan(frames: &[f64], per_req: usize) -> Vec<usize> {
    if per_req == 0 {
        return Vec::new();
    }
    (0..frames.len()).step_by(per_req).collect()
}

pub fn is_new_scene(at: f64, previous: Option<f64>, changes: &[f64]) -> bool {
    match previous {
        None => true,
        Some(previous) => changes
            .iter()
            .any(|change| *change > previous && *change <= at + 1e-9),
    }
}

pub fn pick_log(base: &str, frames: &[f64]) -> String {
    format!(
        ">>> [{base}] describe: {} frames -> {} requests",
        frames.len(),
        crate::roles::vision_batches(frames.len())
    )
}

/// `beat` is the first wait and the longest ([`pick_frames_backed`]).
pub fn stage_log_backed(
    base: &str,
    frames_on_disk: &[f64],
    changes: &[f64],
    duration: f64,
    beat: (f64, f64),
    alongside: &[(String, f64)],
) -> Vec<String> {
    let (freq, longest) = beat;
    let grid = GRID;
    if is_every_frame(frames_on_disk, grid) {
        return vec![every_frame_refusal(base)];
    }
    if frames_on_disk.is_empty() {
        return Vec::new();
    }
    let picked = sorted(&pick_frames_backed(changes, duration, grid, freq, longest));
    if let Some(refusal) = refuse_missing(&picked) {
        return vec![format!(">>> [{base}] {refusal}")];
    }
    let mut lines = Vec::new();
    // Said before the count: the words are what the descriptions are built from.
    for (audio, offset) in alongside {
        lines.push(hearing_log(base, audio, *offset));
    }
    lines.push(pick_log(base, &picked));
    lines
}

pub fn picked_for(tree: &Tree, lane: &str, frames_on_disk: &[f64]) -> Vec<f64> {
    let changes = read_changes(tree, lane);
    let duration = frames_on_disk.last().copied().unwrap_or(0.0) + GRID;
    sorted(&pick_frames_backed(
        &changes,
        duration,
        GRID,
        crate::text_gate::HEARTBEAT_S,
        longest_heartbeat(tree, lane),
    ))
}

/// The back-off's ([`crate::text_gate::UNSEEN_S`]) where the text gate vouches for the scenes, else the heartbeat.
pub fn longest_heartbeat(tree: &Tree, lane: &str) -> f64 {
    if crate::text_gate::changes_for_describe(tree, lane).is_some() {
        crate::text_gate::UNSEEN_S
    } else {
        crate::text_gate::HEARTBEAT_S
    }
}

/// `time\tscore` rows; a row without a score scores 0.
pub fn read_pixel_changes_scored(tree: &Tree, lane: &str) -> Vec<(f64, f64)> {
    let Ok(text) = std::fs::read_to_string(tree.scenes_tsv(lane)) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| {
            let mut cells = line.split('\t');
            let at = cells.next()?.trim().parse::<f64>().ok()?;
            let score = cells
                .next()
                .and_then(|cell| cell.trim().parse::<f64>().ok());
            Some((at, score.unwrap_or(0.0)))
        })
        .collect()
}

pub fn planned_requests(tree: &Tree, lane: &str) -> usize {
    let frames = frames_on_disk(&tree.frames_dir(lane));
    if frames.is_empty() || is_every_frame(&frames, GRID) {
        return 0;
    }
    chunk_plan(&picked_for(tree, lane, &frames), FRAMES_PER_REQ).len()
}

pub fn stage_log_for(tree: &Tree, lane: &str, alongside: &[(String, f64)]) -> Vec<String> {
    let frames = frames_on_disk(&tree.frames_dir(lane));
    let changes = read_changes(tree, lane);
    let duration = frames.last().copied().unwrap_or(0.0) + GRID;
    stage_log_backed(
        base_of_lane(lane),
        &frames,
        &changes,
        duration,
        (crate::text_gate::HEARTBEAT_S, longest_heartbeat(tree, lane)),
        alongside,
    )
}

/// S1 at ▶ for every source: refusals keep their own lines, the plans sum into one (one source keeps its own).
pub fn plan_lines(tree: &Tree, lanes: &[String]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut plans: Vec<(String, usize)> = Vec::new();
    for lane in lanes {
        let said = stage_log_for(tree, lane, &[]);
        if let [only] = said.as_slice() {
            let picked = picked_for(tree, lane, &frames_on_disk(&tree.frames_dir(lane)));
            if *only == pick_log(base_of_lane(lane), &picked) {
                plans.push((only.clone(), picked.len()));
                continue;
            }
        }
        lines.extend(said);
    }
    match plans.as_slice() {
        [] => {}
        [(line, _)] => lines.push(line.clone()),
        _ => lines.push(format!(
            ">>> describe: {} recordings, {} frames -> {} requests",
            plans.len(),
            plans.iter().map(|(_, frames)| frames).sum::<usize>(),
            plans
                .iter()
                .map(|(_, frames)| crate::roles::vision_batches(*frames))
                .sum::<usize>()
        )),
    }
    lines
}

fn base_of_lane(lane: &str) -> &str {
    lane
}

/// The text gate's (`textscenes.tsv`, F1.6 S6) when it ran and is no older than the pixel pass's, else the pixel's.
pub fn read_changes(tree: &Tree, lane: &str) -> Vec<f64> {
    crate::text_gate::changes_for_describe(tree, lane)
        .unwrap_or_else(|| read_pixel_changes(tree, lane))
}

pub fn read_pixel_changes(tree: &Tree, lane: &str) -> Vec<f64> {
    let Ok(text) = std::fs::read_to_string(tree.scenes_tsv(lane)) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| line.split('\t').next()?.trim().parse::<f64>().ok())
        .collect()
}

pub const GRID: f64 = EXTRACTION_GRID;

/// Offsets into the take, read from the names F1.6 wrote.
pub fn frames_on_disk(dir: &Path) -> Vec<f64> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    // Parsed with `clock::read_frame` (the inverse of `frame_name`), so a name of another shape reports nothing.
    let mut out: Vec<f64> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            let stem = name.strip_suffix(".jpg")?;
            crate::clock::read_frame(stem)
        })
        .collect();
    // Rebased on the earliest picture on disk: these rules, `t=` and `[+N.Ns]` count from the take's start.
    out.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let Some(&first) = out.first() else {
        return Vec::new();
    };
    for at in out.iter_mut() {
        *at -= first;
    }
    out
}
