//! Model calls at a glance — `spec/11-flow-index.md` §4.

use crate::{
    cut_captions, llm_cache, narrate_pass, prepare, produce_subtitles,
    project::{CutMode, MarkingPass},
    roles::{self, Job},
};

/// The five rows of §4's table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Prepare,
    Cut,
    Narrate,
    Produce,
    Setup,
}

impl Stage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Prepare => "Prepare",
            Self::Cut => "Cut",
            Self::Narrate => "Narrate",
            Self::Produce => "Produce",
            Self::Setup => "Setup",
        }
    }
}

/// The cache said in words after a step's calls, when every one of them is answered from it unchanged.
pub const CACHE_NOTE: &str = "an unchanged ask is answered from the cache";
/// The same after the names of the calls it holds for, when only some are.
pub const CACHE_NOTE_SOME: &str = "answered from the cache when unchanged";
/// A Prepare bill said before the frames and the words exist ([`crate::prepare::ingest_pending`]).
pub const COUNTED_LATER: &str = "describe and fix are counted once the frames and the words are in";

/// One model's share of a step: how many requests it takes and what rode with them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub model: &'static str,
    pub calls: usize,
    /// The web tools went with the request (§2's `(+ web tools)` rows).
    pub web: bool,
    /// An unchanged repeat of this call is answered from disk instead of asked again.
    pub cached: bool,
}

impl Call {
    /// The count as the log says it: `describe ×10 (+web)`, the cache said once for the whole step ([`Summary::one_line`]).
    pub fn counted(&self) -> String {
        let mut out = format!("{} \u{d7}{}", self.model, self.calls);
        if self.web {
            out.push_str(" (+web)");
        }
        out
    }

    /// The table's own notation: `describe ×10 (+web) · cached`.
    pub fn line(&self) -> String {
        if self.calls == 0 {
            return String::new();
        }
        let mut out = format!("{} \u{d7}{}", self.model, self.calls);
        if self.web {
            out.push_str(" (+web)");
        }
        if self.cached {
            out.push_str(" \u{b7} cached");
        }
        out
    }
}

/// One step's whole bill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub stage: Stage,
    pub calls: Vec<Call>,
}

impl Summary {
    fn new(stage: Stage) -> Self {
        Self {
            stage,
            calls: Vec::new(),
        }
    }

    /// Total requests this step makes.
    pub fn asked(&self) -> usize {
        self.calls.iter().map(|call| call.calls).sum()
    }

    /// The step as the log says it: its calls joined by ` · `, then which of them an unchanged ask answers from the
    /// cache, in words. Empty when the step asks nobody. (First rewrite: each call carried the table's `· cached`, and
    /// a first run's "retake ×3 · cached" read as answers already in hand.)
    pub fn one_line(&self) -> String {
        self.line_with(None)
    }

    /// [`Self::one_line`] with a note in front of the cache's, for a count still to come ([`COUNTED_LATER`]).
    pub fn line_with(&self, later: Option<&str>) -> String {
        let asked: Vec<&Call> = self.calls.iter().filter(|call| call.calls > 0).collect();
        let line = asked
            .iter()
            .map(|call| call.counted())
            .collect::<Vec<_>>()
            .join(" \u{b7} ");
        let cached: Vec<&str> = asked
            .iter()
            .filter(|call| call.cached)
            .map(|call| call.model)
            .collect();
        let cache = match cached.len() {
            0 => None,
            n if n == asked.len() => Some(CACHE_NOTE.to_string()),
            _ => Some(format!("{} {CACHE_NOTE_SOME}", cached.join(", "))),
        };
        let notes: Vec<String> = later.map(str::to_string).into_iter().chain(cache).collect();
        match (line.is_empty(), notes.is_empty()) {
            (_, true) => line,
            (true, false) => notes.join("; "),
            (false, false) => format!("{line} \u{2014} {}", notes.join("; ")),
        }
    }

    /// This bill before the frames and the words exist: describe and fix left out, since what is on disk is not
    /// what they will be asked ([`COUNTED_LATER`] says so instead).
    pub fn before_ingest(&self) -> Self {
        let mut out = self.clone();
        out.calls
            .retain(|call| !matches!(call.model, "describe" | "fix"));
        out
    }

    /// The call for one model, if this step makes any.
    pub fn of(&self, model: &str) -> Option<&Call> {
        self.calls.iter().find(|call| call.model == model)
    }
}

/// A call whose flags come from §2's two tables rather than being typed here.
fn from_job(model: &'static str, job: Job, calls: usize) -> Call {
    Call {
        model,
        calls,
        web: roles::web_tools(job),
        cached: llm_cache::uses_cache(job),
    }
}

/// Prepare: `describe ×(frames/4) · fix ×(lines/25) · retake ×3 or textedit ×(joins)`, cached.
pub fn prepare(frames: usize, lines: usize, marking: MarkingPass, joins: usize) -> Summary {
    let mut s = Summary::new(Stage::Prepare);
    s.calls.push(from_job(
        "describe",
        Job::Describe,
        roles::vision_batches(frames),
    ));
    s.calls.push(from_job(
        "fix",
        Job::CleanTranscript,
        prepare::fixer_calls(lines),
    ));
    match marking {
        MarkingPass::Retakes => s.calls.push(from_job(
            "retake",
            Job::Retakes,
            roles::RETAKE_RUNS_POOLED as usize,
        )),
        MarkingPass::Joins => s.calls.push(from_job("textedit", Job::Joins, joins)),
        MarkingPass::None => {}
    }
    s
}

/// Cut: `cut ×1 (+web) · captions ×(clips/5) · speed ×1 · effects ×1`.
pub fn cut(
    clips: usize,
    cut_mode: CutMode,
    captions_on: bool,
    speed_on: bool,
    decorations_on: bool,
) -> Summary {
    let mut s = Summary::new(Stage::Cut);
    if cut_mode == CutMode::Model {
        s.calls.push(from_job("cut", Job::ModelCut, 1));
    }
    if captions_on {
        s.calls.push(from_job(
            "captions",
            Job::ClipRules,
            cut_captions::batches(clips).len(),
        ));
    }
    if speed_on {
        s.calls.push(from_job("speed", Job::ClipRules, 1));
    }
    if decorations_on {
        s.calls.push(from_job("effects", Job::ClipRules, 1));
    }
    s
}

/// Narrate: `narrate ×1 (+web) · TTS ×(lines)`.
pub fn narrate(lines: usize) -> Summary {
    let mut s = Summary::new(Stage::Narrate);
    s.calls.push(Call {
        model: "narrate",
        calls: 1,
        web: roles::web_tools(Job::Narrate),
        cached: narrate_pass::served_from_cache(),
    });
    s.calls.push(Call {
        model: "tts",
        calls: lines,
        web: false,
        cached: true,
    });
    s
}

/// Produce: `youtube ×1 (+web) · sd.cpp ×1 when drawn · translate ×(languages × batches)`.
pub fn produce(instruction: &str, frame_named: bool, cues: usize, languages: usize) -> Summary {
    let mut s = Summary::new(Stage::Produce);
    s.calls.push(from_job("youtube", Job::UploadText, 1));
    if roles::thumbnail_wanted(instruction, frame_named) {
        s.calls.push(Call {
            model: "sd.cpp",
            calls: 1,
            web: false,
            cached: false,
        });
    }
    s.calls.push(from_job(
        "translate",
        Job::Subtitles,
        produce_subtitles::batches(cues).len() * languages,
    ));
    s
}

/// Setup: `policy ×1` — new, run on the next ▶ after the User Context changed.
pub fn setup() -> Summary {
    let mut s = Summary::new(Stage::Setup);
    s.calls.push(Call {
        model: "policy",
        calls: 1,
        web: false,
        cached: false,
    });
    s
}
