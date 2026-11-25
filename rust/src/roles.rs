//! Which job asks which server (spec/02-services.md §2): web tools per job and the cut's attempt rules.

/// Biggest first (measured: 90 passes, 150 fails). P.machine.diarWindowsSeconds
pub const DIAR_WINDOWS_SECONDS: [f64; 3] = [90.0, 45.0, 25.0];

/// "Four frames a call". P.machine.describeFramesPerReq
pub const VISION_FRAMES_PER_CALL: u32 = 4;

/// Windows overlap by a third. P.machine.diarHopShare
pub const DIAR_HOP_SHARE: (u32, u32) = (2, 3);

/// At the biggest window; lower rungs take a quarter of their own window. P.machine.anchorPerSeconds
pub const ANCHOR_PER_SECONDS: f64 = 12.0;

pub const RETAKE_RUNS_POOLED: u32 = 3;

/// Cut, narrate, upload text. P.eng.llmAttempts
pub const LLM_ATTEMPTS: u32 = 3;

/// Beyond it the step gets no answer from the model (09 §2). P.eng.llmToolRounds
pub const TOOL_ROUNDS: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    /// What is on screen: one EVENT per frame plus a running STATE.
    Describe,
    /// The same lines respelled; times and speakers unchanged, enforced.
    CleanTranscript,
    /// markingPass joins: the two takes run on as one, only deletions accepted.
    Joins,
    /// markingPass retakes: line numbers of abandoned stretches.
    Retakes,
    /// cutMode model: segments in session seconds copied off the timeline.
    ModelCut,
    /// Captions, speed and effects: per clip, in the clip's own seconds.
    ClipRules,
    /// A line per clip with an emotion, then spoken in the cloned voice.
    Narrate,
    /// Title, thumbnail (frame or instruction), description.
    UploadText,
    /// Numbered lines translated, one call per language.
    Subtitles,
}

pub fn web_tools(job: Job) -> bool {
    matches!(job, Job::ModelCut | Job::Narrate | Job::UploadText)
}

pub fn vision_batches(frames: usize) -> usize {
    let per_call = VISION_FRAMES_PER_CALL as usize;
    frames / per_call + usize::from(!frames.is_multiple_of(per_call))
}

/// A model that filled the reasoning block with no answer is asked for the answer alone; other failures keep thinking.
pub fn cut_retry_thinking(previous_reasoned: bool, previous_answer_empty: bool) -> bool {
    !(previous_reasoned && previous_answer_empty)
}

/// Withdrawn after the first rejected attempt: they cost a round each, and later attempts copy off the timeline.
pub fn cut_attempt_web(attempt: u32) -> bool {
    attempt == 1
}

pub fn cut_attempts_exhausted(attempt: u32) -> bool {
    attempt >= LLM_ATTEMPTS
}

/// §2: "only when an instruction exists and no frame was named".
pub fn thumbnail_wanted(instruction: &str, frame_named: bool) -> bool {
    !instruction.trim().is_empty() && !frame_named
}

/// From `SUBTITLE_LANGUAGES`: `code`, ISO-639-2 `tag` and `name` (00-principles.md §6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    pub code: String,
    pub tag: String,
    pub name: String,
}

impl Language {
    /// The name, what a prompt reads as a language; code and tag are for filenames (`<stem>.de.srt`, 08 §7).
    pub fn ask_for(&self) -> &str {
        &self.name
    }
}

/// `code:tag:name` entries, comma-separated (03-shell.md §3); a short entry fills from the code, a codeless one drops.
pub fn subtitle_languages(raw: &str) -> Vec<Language> {
    let mut out = Vec::new();
    for entry in raw.split(',') {
        let fields: Vec<&str> = entry.split(':').map(str::trim).collect();
        let code = fields.first().copied().unwrap_or_default();
        if code.is_empty() {
            continue;
        }
        let field = |i: usize| {
            fields
                .get(i)
                .filter(|v| !v.is_empty())
                .map(|v| v.to_string())
                .unwrap_or_else(|| code.to_string())
        };
        out.push(Language {
            code: code.to_string(),
            tag: field(1),
            name: field(2),
        });
    }
    out
}

pub const BUILT_IN_LANGUAGES: [(&str, &str, &str); 3] = [
    ("en", "eng", "English"),
    ("de", "deu", "German"),
    ("fr", "fra", "French"),
];

/// An empty `SUBTITLE_LANGUAGES` is an unfilled file, not a wish for untagged tracks.
pub fn languages_or_built_in(raw: &str) -> Vec<Language> {
    let listed = subtitle_languages(raw);
    if !listed.is_empty() {
        return listed;
    }
    BUILT_IN_LANGUAGES
        .iter()
        .map(|(code, tag, name)| Language {
            code: code.to_string(),
            tag: tag.to_string(),
            name: name.to_string(),
        })
        .collect()
}

/// `German` and `de` both answer `de`: the page ticks by name, the policy holds codes; unknown is kept as given.
pub fn language_code(given: &str) -> String {
    let given = given.trim();
    BUILT_IN_LANGUAGES
        .iter()
        .find(|(code, _, name)| {
            code.eq_ignore_ascii_case(given) || name.eq_ignore_ascii_case(given)
        })
        .map_or_else(|| given.to_string(), |(code, _, _)| code.to_string())
}

pub fn known_languages() -> Vec<Language> {
    languages_or_built_in(
        &crate::settings::from_environment()
            .and_then(|paths| crate::settings::read(&paths).ok())
            .map(|conf| conf.subtitle_languages)
            .unwrap_or_default(),
    )
}

pub fn language_name(code: &str) -> String {
    let code = code.trim();
    known_languages()
        .into_iter()
        .find(|language| language.code.eq_ignore_ascii_case(code))
        .map(|language| language.ask_for().to_string())
        .or_else(|| {
            BUILT_IN_LANGUAGES
                .iter()
                .find(|(known, _, _)| known.eq_ignore_ascii_case(code))
                .map(|(_, _, name)| name.to_string())
        })
        .unwrap_or_else(|| code.to_string())
}
