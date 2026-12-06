//! The tool catalogue (02-services §3): which tools a job is offered, and the two result shapes.

use serde::Serialize;

use crate::roles::{self, Job};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    // 3.1 Shared
    GetContext,
    GetLines,
    GetEvents,
    WebSearch,
    WebRead,
    GetFrames,
    Finish,
    // 3.2 Describe
    DescribeFrames,
    // 3.3 Fix
    FixLine,
    // 3.4 Retake marking
    MarkAbandoned,
    Unmark,
    // 3.5 Text edit
    RemoveAtJoin,
    // 3.6 Cut
    AddSegment,
    RemoveSegment,
    SetSpeed,
    CutStatus,
    FinishCut,
    // 3.7 Captions / speed / decorations
    AddCaption,
    SetClipSpeed,
    AddEffect,
    // 3.8 Narration
    WriteLine,
    LeaveSilent,
    ListEmotions,
    DescribeInsert,
    // 3.9 Upload text and thumbnail
    SetTitle,
    SetDescription,
    PickFrame,
    SetThumbnailInstruction,
    // 3.10 Translate
    TranslateLines,
    // 3.11 Policy derivation
    SetPolicy,
    // 3.12 Text gate
    JudgeText,
    // 3.13 Who is who
    NameSpeakers,
    // 3.14 Plan
    ReadSource,
    NoteSource,
    SetOutline,
    SetScript,
    WriteCard,
}

impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            Self::GetContext => "get_context",
            Self::GetLines => "get_lines",
            Self::GetEvents => "get_events",
            Self::WebSearch => "web_search",
            Self::WebRead => "web_read",
            Self::GetFrames => "get_frames",
            Self::Finish => "finish",
            Self::DescribeFrames => "describe_frames",
            Self::FixLine => "fix_line",
            Self::MarkAbandoned => "mark_abandoned",
            Self::Unmark => "unmark",
            Self::RemoveAtJoin => "remove_at_join",
            Self::AddSegment => "add_segment",
            Self::RemoveSegment => "remove_segment",
            Self::SetSpeed => "set_speed",
            Self::CutStatus => "cut_status",
            Self::FinishCut => "finish_cut",
            Self::AddCaption => "add_caption",
            Self::SetClipSpeed => "set_clip_speed",
            Self::AddEffect => "add_effect",
            Self::WriteLine => "write_line",
            Self::LeaveSilent => "leave_silent",
            Self::ListEmotions => "list_emotions",
            Self::DescribeInsert => "describe_insert",
            Self::SetTitle => "set_title",
            Self::SetDescription => "set_description",
            Self::PickFrame => "pick_frame",
            Self::SetThumbnailInstruction => "set_thumbnail_instruction",
            Self::TranslateLines => "translate_lines",
            Self::SetPolicy => "set_policy",
            Self::JudgeText => "judge_text",
            Self::NameSpeakers => "name_speakers",
            Self::ReadSource => "read_source",
            Self::NoteSource => "note_source",
            Self::SetOutline => "set_outline",
            Self::SetScript => "set_script",
            Self::WriteCard => "write_card",
        }
    }
}

pub fn offered(job: Job) -> Vec<Tool> {
    let mut out: Vec<Tool> = match job {
        // One call holds the batch's events and its state: as `record_event` a frame and `set_state`, the state was
        // left out 36 times of 42. No read tools: the message already carries everything.
        Job::Describe => vec![Tool::DescribeFrames],
        // §3.3: one call a line, each naming its line, so no text slides into the line beside it.
        Job::CleanTranscript => vec![Tool::FixLine],
        // No `get_frames`: no picture travels with a retake request, so it could only answer "no frames".
        Job::Retakes => vec![
            Tool::GetContext,
            Tool::GetLines,
            Tool::GetEvents,
            Tool::Finish,
            Tool::MarkAbandoned,
            Tool::Unmark,
        ],
        // §3.5: the one call a join is answered with, the words it removes quoted.
        Job::Joins => vec![Tool::RemoveAtJoin],
        Job::ModelCut => vec![
            Tool::GetContext,
            Tool::GetLines,
            Tool::GetEvents,
            Tool::GetFrames,
            Tool::AddSegment,
            Tool::RemoveSegment,
            Tool::SetSpeed,
            Tool::CutStatus,
            Tool::FinishCut,
        ],
        Job::ClipRules => vec![
            Tool::GetFrames,
            Tool::Finish,
            Tool::AddCaption,
            Tool::SetClipSpeed,
            Tool::AddEffect,
        ],
        Job::Narrate => return crate::narrate_live::offered_tools(),
        Job::UploadText => vec![
            Tool::GetContext,
            Tool::GetLines,
            Tool::GetEvents,
            Tool::GetFrames,
            Tool::Finish,
            Tool::SetTitle,
            Tool::SetDescription,
            Tool::PickFrame,
            Tool::SetThumbnailInstruction,
        ],
        // One call holds the batch: as one call a line it took 2.3 times as long (210 s for 90 a batch of 150).
        Job::Subtitles => vec![Tool::TranslateLines],
    };
    if roles::web_tools(job) {
        out.push(Tool::WebSearch);
        out.push(Tool::WebRead);
    }
    out
}

pub fn policy_tools() -> Vec<Tool> {
    vec![Tool::GetContext, Tool::SetPolicy]
}

impl Tool {
    /// From §3's tables (`name?` is optional); a name-only tool gets `{}`, since llama.cpp builds its grammar from it.
    pub fn parameters(self) -> serde_json::Value {
        use serde_json::json;
        let number = || json!({"type": "number"});
        let integer = || json!({"type": "integer"});
        let text = || json!({"type": "string"});
        let schema = |props: serde_json::Value, required: &[&str]| json!({"type": "object", "properties": props, "required": required});
        match self {
            Self::GetContext
            | Self::Finish
            | Self::CutStatus
            | Self::FinishCut
            | Self::ListEmotions => schema(json!({}), &[]),
            Self::GetLines | Self::GetEvents => {
                schema(json!({"from": number(), "to": number()}), &["from", "to"])
            }
            Self::WebSearch => schema(
                crate::web_tools::WEB_SEARCH_ARGUMENTS
                    .iter()
                    .map(|(name, said)| {
                        (
                            name.to_string(),
                            json!({"type": "string", "description": said}),
                        )
                    })
                    .collect::<serde_json::Map<_, _>>()
                    .into(),
                &["broad", "medium", "narrow"],
            ),
            Self::WebRead => schema(json!({"url": text()}), &["url"]),
            Self::GetFrames => schema(
                json!({"clip": integer(), "at": number(), "from": number(), "to": number()}),
                &[],
            ),
            Self::DescribeFrames => schema(
                json!({
                    "events": {"type": "array", "description": self::describe::EVENTS_SAY, "items": schema(
                        json!({
                            "frame": {"type": "integer", "description": self::describe::FRAME_SAYS},
                            "text": {"type": "string", "description": self::describe::EVENT_TEXT_SAYS},
                        }),
                        &["frame", "text"],
                    )},
                    "state": {"type": "string", "description": self::describe::STATE_SAYS},
                }),
                &["events", "state"],
            ),
            Self::SetTitle | Self::SetDescription => schema(json!({"text": text()}), &["text"]),
            Self::TranslateLines => schema(
                json!({"lines": {"type": "array", "description": crate::produce_translate_ask::LINES_SAY,
                "items": schema(
                    json!({
                        "n": {"type": "integer", "description": crate::produce_translate_ask::NUMBER_SAYS},
                        "text": {"type": "string", "description": crate::produce_translate_ask::TEXT_SAYS},
                    }),
                    &["n", "text"],
                )}}),
                &["lines"],
            ),
            Self::MarkAbandoned => schema(
                json!({"from": integer(), "to": integer(), "again": integer()}),
                &["from", "to", "again"],
            ),
            Self::Unmark => schema(json!({"from": integer(), "to": integer()}), &["from", "to"]),
            Self::FixLine => schema(
                json!({
                    "n": {"type": "integer", "description": self::fix::LINE_NUMBER_SAYS},
                    "text": {"type": "string", "description": self::fix::LINE_TEXT_SAYS},
                }),
                &["n", "text"],
            ),
            Self::RemoveAtJoin => schema(
                json!({
                    "drop_before": {"type": "string", "description": self::textedit::DROP_BEFORE_SAYS},
                    "drop_after": {"type": "string", "description": self::textedit::DROP_AFTER_SAYS},
                }),
                &["drop_before", "drop_after"],
            ),
            Self::AddSegment => schema(
                json!({"start": number(), "end": number(), "why": text()}),
                &["start", "end", "why"],
            ),
            Self::RemoveSegment => schema(json!({"start": number()}), &["start"]),
            Self::SetSpeed => schema(
                json!({"start": number(), "rate": number()}),
                &["start", "rate"],
            ),
            Self::AddCaption => schema(
                json!({"clip": integer(), "start": number(), "end": number(), "text": text()}),
                &["clip", "start", "end", "text"],
            ),
            Self::SetClipSpeed => schema(
                json!({"clip": integer(), "rate": number()}),
                &["clip", "rate"],
            ),
            Self::AddEffect => schema(
                json!({"clip": integer(), "kind": {"type": "string", "enum": ["zoom", "stop", "volume"]},
                    "start": number(), "end": number(), "gain": number(),
                    "closer": number(), "glide": number(),
                    "keep": {"type": "string", "enum": ["middle", "top"]}}),
                &["clip", "kind", "start", "end"],
            ),
            Self::WriteLine => schema(
                json!({"clip": integer(), "at": number(), "text": text(), "emotion": text(),
                    "pos": {"type": "string", "enum": ["top", "center", "bottom"]}}),
                &["clip", "at", "text", "emotion"],
            ),
            Self::LeaveSilent | Self::DescribeInsert => {
                schema(json!({"clip": integer()}), &["clip"])
            }
            Self::PickFrame => schema(
                json!({"clip": integer(), "offset": number()}),
                &["clip", "offset"],
            ),
            Self::SetThumbnailInstruction => {
                schema(json!({"text": text(), "negative": text()}), &["text"])
            }
            Self::SetPolicy => schema(
                json!({"field": text(), "value": {"type": ["string", "number", "boolean"]}, "because": text()}),
                &["field", "value", "because"],
            ),
            Self::JudgeText => schema(
                json!({"changed": {"type": "boolean"}, "what": text()}),
                &["changed", "what"],
            ),
            Self::NameSpeakers => schema(
                json!({"people": {"type": "array", "description": crate::who::PEOPLE_SAY, "items": schema(
                    json!({
                        "speaker": {"type": "string", "description": crate::who::SPEAKER_SAYS},
                        "name": {"type": "string", "description": crate::who::NAME_SAYS},
                        "camera": {"type": "string", "description": crate::who::CAMERA_SAYS},
                        "because": {"type": "string", "description": crate::who::BECAUSE_SAYS},
                    }),
                    &["speaker", "name", "camera", "because"],
                )}}),
                &["people"],
            ),
            Self::ReadSource => schema(json!({"url": text()}), &["url"]),
            Self::NoteSource => schema(
                json!({
                    "link": text(),
                    "title": text(),
                    "facts": {"type": "array", "description": crate::plan_ask::FACTS_SAY, "items": text()},
                }),
                &["link", "title", "facts"],
            ),
            Self::SetOutline => schema(
                json!({"bullets": {"type": "array", "items": schema(
                    json!({
                        "text": text(),
                        "sub": {"type": "array", "description": crate::plan_ask::SUB_SAYS, "items": text()},
                    }),
                    &["text"],
                )}}),
                &["bullets"],
            ),
            Self::SetScript => schema(
                json!({"paragraphs": {"type": "array", "items": text()}}),
                &["paragraphs"],
            ),
            Self::WriteCard => schema(json!({"svg": text()}), &["svg"]),
        }
    }
}

/// §3.14: what each step of Plan is offered. Research reads and keeps; an outline and a script are one call each;
/// a change asked in the person's words may do any of it.
pub fn plan_tools(step: &crate::plan_proto::Step) -> Vec<Tool> {
    use crate::plan_proto::Step;
    match step {
        Step::Research => vec![
            Tool::ReadSource,
            Tool::WebSearch,
            Tool::NoteSource,
            Tool::Finish,
        ],
        Step::Outline => vec![Tool::SetOutline],
        Step::Script => vec![Tool::SetScript],
        // The card is checked as it is written, so the model may write it again before it finishes.
        Step::Broll(_) => vec![Tool::WriteCard, Tool::Finish],
        Step::Revise(_) => vec![
            Tool::ReadSource,
            Tool::WebSearch,
            Tool::NoteSource,
            Tool::SetOutline,
            Tool::SetScript,
            Tool::Finish,
        ],
    }
}

/// A source's story as `read_source` returns it, in bytes: a whole article, where `web_read` is a fact looked up.
pub const READ_SOURCE_MAX_BYTES: usize = 16_000;

pub fn who_tools() -> Vec<Tool> {
    vec![Tool::NameSpeakers]
}

pub fn text_gate_tools() -> Vec<Tool> {
    vec![Tool::JudgeText]
}

/// `{}` around a sentence the model can act on, serialised so a quote or newline cannot break the client.
pub fn error(reason: &str) -> String {
    #[derive(Serialize)]
    struct Error<'a> {
        error: &'a str,
    }
    serde_json::to_string(&Error { error: reason }).expect("one string field always serialises")
}

pub fn ok(body: &impl Serialize) -> String {
    serde_json::to_string(body).expect("a caller's own struct always serialises")
}

pub use crate::roles::TOOL_ROUNDS;

pub fn rounds_exhausted(round: u32) -> bool {
    round > TOOL_ROUNDS
}

pub fn asked_to_finish(silent_rounds: u32) -> bool {
    silent_rounds == 1
}

pub fn exhausted_log(step: &str) -> String {
    format!("!!! {step}: still calling tools after {TOOL_ROUNDS} rounds -- no answer from it")
}

pub const WEB_SEARCH_MAX_HITS: usize = 8;

/// Page text one `web_read` returns, in bytes — past that the page is a cost, not an answer.
pub const WEB_READ_MAX_BYTES: usize = 6000;

pub const WEB_CALL_SECONDS: u64 = 45;

pub fn web_ladder_budget() -> (u64, u32) {
    (WEB_CALL_SECONDS, 3)
}

pub fn is_web_tool(tool: Tool) -> bool {
    matches!(tool, Tool::WebSearch | Tool::WebRead)
}

/// In the units the model meant (§3.6); minutes keep counting past an hour (`62:05`).
pub fn mm_ss(seconds: f64) -> String {
    let whole = seconds.max(0.0) as u64;
    format!("{:02}:{:02}", whole / 60, whole % 60)
}

/// Up to two decimals, trailing zeros dropped, whole numbers bare (`3`, `2.5`, `0.25`).
pub fn short_seconds(value: f64) -> String {
    if value == value.trunc() {
        return format!("{}", value as i64);
    }
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub fn tenths(seconds: f64) -> String {
    format!("{:.1} s", seconds)
}

pub mod clips;
pub mod cutpass;
pub mod describe;
pub mod fix;
pub mod retakes;
pub mod textedit;
