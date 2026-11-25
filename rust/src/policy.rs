//! F0.7 Derive the editing policy (`spec/03-shell.md` F0.7): the User Context's prose turned into a [`Policy`],
//! each proposal validated against the catalogue; the run layer sends the request.

use crate::project::{CutMode, Field, MarkingPass, Origin, Policy};
use crate::prompts;
use crate::tools::Tool;

pub const PROMPT: &str = "policy";

/// What the model put forward through `tool:set_policy`, strings as they arrive over the wire.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    pub field: String,
    pub value: String,
    pub because: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Applied {
    Set,
    /// Not stored; the sentence the model gets back to correct itself (S3).
    Refused(String),
}

pub const DERIVING_FIRST: &str =
    "reading the User Context for the editing policy first \u{2014} the suggestion follows";

pub fn is_empty(context: &str) -> bool {
    context.trim().is_empty()
}

/// One row of the catalogue `tool:set_policy` validates against; empty `values` is a number of seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CatalogueRow {
    pub field: &'static str,
    pub id: &'static str,
    pub values: &'static [&'static str],
}

/// The seven fields F0.7 derives, in the order the log says them; S3 validates against this list.
pub fn derived_fields() -> [CatalogueRow; 7] {
    [
        CatalogueRow {
            field: "markingPass",
            id: "P.policy.markingPass",
            values: &["joins", "retakes", "none"],
        },
        CatalogueRow {
            field: "cutMode",
            id: "P.policy.cutMode",
            values: &["words", "model"],
        },
        CatalogueRow {
            field: "captionsPass",
            id: "P.policy.captionsPass",
            values: ON_OFF,
        },
        CatalogueRow {
            field: "speedPass",
            id: "P.policy.speedPass",
            values: ON_OFF,
        },
        CatalogueRow {
            field: "decorationsPass",
            id: "P.policy.decorationsPass",
            values: ON_OFF,
        },
        CatalogueRow {
            field: "targetLengthSeconds",
            id: "P.policy.targetLengthSeconds",
            values: &[],
        },
        // Open-ended, so no `values`: `apply` checks the shape of a code.
        CatalogueRow {
            field: "language",
            id: "P.policy.language",
            values: &[],
        },
    ]
}

/// A language code as the recogniser and voice take it: two or three lower-case letters (ISO 639).
fn is_language_code(code: &str) -> bool {
    (2..=3).contains(&code.len()) && code.chars().all(|c| c.is_ascii_lowercase())
}

/// The accepted switch spellings; `true`/`false` too, because JSON booleans arrive unquoted.
const ON_OFF: &[&str] = &["on", "off", "true", "false"];

fn lookup(field: &str) -> Option<CatalogueRow> {
    // A model reading the list may send a field's id for its name: both say the one field.
    let field = field.trim();
    derived_fields()
        .into_iter()
        .find(|row| row.field == field || row.id == field)
}

/// S3: validate one proposal and store it if it passes; a refusal (unknown field, value out of range) leaves the
/// policy as it is. No hand-set precedence: a valid proposal always stores, whatever `source` the field carries.
pub fn apply(policy: &mut Policy, proposal: &Proposal) -> Applied {
    if proposal.field.trim().is_empty() {
        return Applied::Refused(format!(
            "that set_policy named no field \u{2014} the fields are {}",
            derived_fields()
                .iter()
                .map(|r| r.field)
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let Some(row) = lookup(&proposal.field) else {
        return Applied::Refused(format!(
            "{} is not a policy field \u{2014} the fields are {}",
            proposal.field,
            derived_fields()
                .iter()
                .map(|r| r.field)
                .collect::<Vec<_>>()
                .join(", ")
        ));
    };
    if !row.values.is_empty() && !row.values.contains(&proposal.value.as_str()) {
        return Applied::Refused(format!(
            "{} is out of range for {} \u{2014} it takes {}",
            proposal.value,
            row.field,
            row.values.join(" / ")
        ));
    }
    let because = (!proposal.because.is_empty()).then(|| proposal.because.clone());
    match row.field {
        "markingPass" => policy.marking_pass = Field {
            value: parse_marking(&proposal.value),
            origin: Origin::Model,
            because,
        },
        "cutMode" => policy.cut_mode = Field {
            value: parse_cut_mode(&proposal.value),
            origin: Origin::Model,
            because,
        },
        "captionsPass" => policy.captions_pass = bool_field(&proposal.value, because),
        "speedPass" => policy.speed_pass = bool_field(&proposal.value, because),
        "decorationsPass" => policy.decorations_pass = bool_field(&proposal.value, because),
        "targetLengthSeconds" => match proposal.value.parse::<f64>() {
            Ok(seconds) if seconds >= 0.0 => policy.target_length_seconds = Field {
                value: seconds,
                origin: Origin::Model,
                because,
            },
            _ => {
                return Applied::Refused(format!(
                    "{} is not a length in seconds for {} \u{2014} send a number of seconds, or 0 for no target",
                    proposal.value, row.field
                ))
            }
        },
        "language" if is_language_code(&proposal.value) => {
            policy.language = Field {
                value: proposal.value.clone(),
                origin: Origin::Model,
                because,
            }
        }
        "language" => {
            return Applied::Refused(format!(
                "{} is not a language code for {} \u{2014} send its two-letter code, lower case: en, de, fr",
                proposal.value, row.field
            ))
        }
        // `lookup` returned this row from the same catalogue; reaching here means this match drifted from it.
        _ => unreachable!("catalogue row {} has no writer", row.field),
    }
    Applied::Set
}

fn parse_marking(value: &str) -> MarkingPass {
    match value {
        "joins" => MarkingPass::Joins,
        "none" => MarkingPass::None,
        _ => MarkingPass::Retakes,
    }
}

fn parse_cut_mode(value: &str) -> CutMode {
    match value {
        "words" => CutMode::Words,
        _ => CutMode::Model,
    }
}

fn bool_field(value: &str, because: Option<String>) -> Field<bool> {
    Field {
        value: value != "off" && value != "false",
        origin: Origin::Model,
        because,
    }
}

/// Built here, never sent; the run layer owns the HTTP.
#[derive(Debug, Clone, PartialEq)]
pub struct DerivationRequest {
    pub prompt: &'static str,
    pub thinking: bool,
    pub tools: Vec<Tool>,
    pub context: String,
}

pub fn request(context: &str) -> DerivationRequest {
    DerivationRequest {
        prompt: PROMPT,
        thinking: prompts::thinking(PROMPT),
        tools: crate::tools::policy_tools(),
        context: context.to_string(),
    }
}

/// The cut-stage passes a switch governs: F3.9 captions, F3.10 speeds, F3.11 decorations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    Captions,
    Speeds,
    Decorations,
}

pub fn marking_pass_of(policy: &Policy) -> MarkingPass {
    policy.marking_pass.value
}

/// A cut mode nobody chose follows the marking pass (a scripted recording's cut comes from its words too).
pub fn cut_mode_of(policy: &Policy) -> CutMode {
    if policy.cut_mode.origin == crate::project::Origin::Default
        && policy.marking_pass.value == MarkingPass::Joins
    {
        return CutMode::Words;
    }
    policy.cut_mode.value
}

/// Off means never asked, not asked-and-ignored.
pub fn pass_runs(policy: &Policy, pass: Pass) -> bool {
    match pass {
        Pass::Captions => policy.captions_pass.value,
        Pass::Speeds => policy.speed_pass.value,
        Pass::Decorations => policy.decorations_pass.value,
    }
}

/// True when they differ: `retakes.tsv` and `final.txt` hold the old pass's output, which the new one would misread.
pub fn invalidated_by_marking_change(old: MarkingPass, new: MarkingPass) -> bool {
    old != new
}

/// Whether the policy still matches the context it was derived from; a never-derived project always needs one.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Tracker {
    derived_from: Option<String>,
}

impl Tracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn needs_derive(&self, context: &str) -> bool {
        self.derived_from.as_deref() != Some(context)
    }

    pub fn mark_derived(&mut self, context: &str) {
        self.derived_from = Some(context.to_string());
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Derived {
    /// The model could not be reached: still not derived, so the next ▶ asks again.
    pub model_fault: bool,
    pub used_defaults: bool,
    /// §12 entry 21: a target length was read from the User Context and stored.
    pub target_read: bool,
    /// §12 entry 21: a length was mentioned but not spellable in seconds, so the gap is said.
    pub target_gap: bool,
    pub applied: Vec<(&'static str, Applied)>,
    /// Each landed proposal, index-aligned with `applied` (refusals are in neither).
    pub proposals: Vec<Proposal>,
    pub refusals: Vec<String>,
}

impl Derived {
    pub fn status(&self) -> String {
        if self.used_defaults {
            return "no User Context \u{2014} every field at its default".to_string();
        }
        if let Some(last) = self.refusals.last() {
            return last.clone();
        }
        format!("policy derived \u{2014} {} field(s)", self.applied.len())
    }
}

/// How many times a derivation lets the model answer; unbounded would hang on a model inventing a field.
pub const DERIVE_ROUNDS: u32 = 3;

/// S1-S4 in one call; `answer` is the model, handed the request and the refusals so far. Refusals feed the next
/// round; accepted values stay put.
pub fn derive(
    policy: &mut Policy,
    context: &str,
    answer: &mut dyn FnMut(&DerivationRequest, &[String]) -> Vec<Proposal>,
) -> Derived {
    if is_empty(context) {
        return Derived {
            used_defaults: true,
            ..Derived::default()
        };
    }
    let mut out = read_target_length(policy, context);
    read_language(policy, context, &mut out);
    let req = request(context);
    for _ in 0..DERIVE_ROUNDS {
        let proposals = answer(&req, &out.refusals);
        if let Some(fault) = proposals
            .iter()
            .find_map(|proposal| match proposal.field.as_str() {
                crate::policy_call::FAULT_FIELD => Some(proposal.because.clone()),
                _ => None,
            })
        {
            if !out.refusals.contains(&fault) {
                out.refusals.push(fault);
            }
            out.model_fault = true;
            // One dead model is one fault: asking again would spend §3's patience ladder per round.
            break;
        }
        let before = out.refusals.len();
        for proposal in proposals {
            match apply(policy, &proposal) {
                Applied::Refused(say) => out.refusals.push(say),
                other => {
                    // Only landed proposals are recorded, keeping the two lists index-aligned.
                    let name = lookup(&proposal.field)
                        .map(|row| row.field)
                        .unwrap_or("unknown");
                    out.proposals.push(proposal.clone());
                    out.applied.push((name, other));
                }
            }
        }
        if out.refusals.len() == before {
            break;
        }
    }
    out
}

/// §12 entry 21: read `P.policy.targetLengthSeconds` from the User Context's own words, validated by [`apply`].
pub fn read_target_length(policy: &mut Policy, context: &str) -> Derived {
    // Not the script: "stolen in about 20 minutes" is the news, not how long the video should run.
    let reading =
        crate::policy_length::target_length_of(&crate::prompt_assembly::without_script(context));
    let mut out = Derived::default();
    // A length mentioned but not spellable in seconds is still logged (§12); no mention stops here.
    if !reading.mentioned {
        return out;
    }
    let proposal = Proposal {
        field: "targetLengthSeconds".to_string(),
        value: format!("{}", reading.seconds),
        because: "the User Context's own words".to_string(),
    };
    match apply(policy, &proposal) {
        Applied::Refused(say) => out.refusals.push(say),
        other => {
            out.proposals.push(proposal.clone());
            out.applied.push(("targetLengthSeconds", other));
            out.target_read = reading.seconds > crate::tools::cutpass::NO_TARGET;
            // The store took 0 = none, which is not a read: the mention stands as a gap for the log.
            out.target_gap = !out.target_read;
        }
    }
    out
}

/// `P.policy.language` from the User Context's own words ("The talk is in German"), so it needs no model. Not the
/// script, which may quote any language; a context that does not say leaves the field alone.
fn read_language(policy: &mut Policy, context: &str, out: &mut Derived) {
    let Ok(said) = regex::Regex::new(
        r"(?i)\b(?:talk|lecture|video|session|speech|recordings?)\s+(?:is|are)\s+(?:spoken\s+)?in\s+(English|German|French)\b",
    ) else {
        return;
    };
    let words = crate::prompt_assembly::without_script(context);
    let Some(name) = said.captures(&words).and_then(|found| found.get(1)) else {
        return;
    };
    let proposal = Proposal {
        field: "language".to_string(),
        value: crate::roles::language_code(name.as_str()),
        because: "the User Context's own words".to_string(),
    };
    let landed = apply(policy, &proposal);
    out.proposals.push(proposal);
    out.applied.push(("language", landed));
}

/// The extra line a target-length read earns: the refusal or the gap, which [`derived_log`] cannot say.
pub fn target_length_log(derived: &Derived) -> Option<String> {
    if let Some(Applied::Refused(say)) = derived
        .applied
        .iter()
        .find(|(field, _)| *field == "targetLengthSeconds")
        .map(|(_, outcome)| outcome.clone())
    {
        return Some(format!("!!! policy: {say}"));
    }
    derived.target_gap.then(|| {
        "policy: a length was mentioned in the User Context but could not be read \
         \u{2014} the target length stays none"
            .to_string()
    })
}

/// What a derivation could not settle, each said once; silence would read as a policy the model chose.
pub fn refused_log(derived: &Derived) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for refusal in &derived.refusals {
        let line = format!("!!! policy: {refusal} \u{2014} that field keeps its default");
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    lines
}

/// S4: one line per value stored (`Applied::Set`): field, value read back via [`stored_word`], and `because`.
pub fn derived_log(derived: &Derived, policy: &Policy) -> Vec<String> {
    derived
        .applied
        .iter()
        .enumerate()
        .filter(|(_, (_, outcome))| matches!(outcome, Applied::Set))
        .map(|(index, (field, _))| {
            let because = derived
                .proposals
                .get(index)
                .map(|proposal| proposal.because.clone())
                .filter(|reason| !reason.is_empty())
                .unwrap_or_else(|| "no reason given".to_string());
            format!(
                "policy: {field} = {} \u{2014} {because}",
                stored_word(policy, field)
            )
        })
        .collect()
}

/// Spelled as §10 does: enums by words, switches as on/off, a length in seconds (`0` is none).
pub fn stored_word(policy: &Policy, field: &str) -> String {
    match field {
        "markingPass" => {
            let word = match policy.marking_pass.value {
                MarkingPass::Joins => "joins",
                MarkingPass::Retakes => "retakes",
                MarkingPass::None => "none",
            };
            word.to_string()
        }
        "cutMode" => {
            let word = match policy.cut_mode.value {
                CutMode::Words => "words",
                CutMode::Model => "model",
            };
            word.to_string()
        }
        "captionsPass" => pass_word(policy.captions_pass.value).to_string(),
        "speedPass" => pass_word(policy.speed_pass.value).to_string(),
        "decorationsPass" => pass_word(policy.decorations_pass.value).to_string(),
        "targetLengthSeconds" => format!("{}", policy.target_length_seconds.value),
        "language" => policy.language.value.clone(),
        _ => String::new(),
    }
}

fn pass_word(on: bool) -> &'static str {
    if on {
        "on"
    } else {
        "off"
    }
}

/// Which marks a changed `markingPass` throws away (§03); the file's existence is the resume marker (§00).
pub fn invalidated_marks(before: &Policy, after: &Policy) -> Vec<&'static str> {
    if invalidated_by_marking_change(before.marking_pass.value, after.marking_pass.value) {
        vec!["retakes.tsv", "final.txt"]
    } else {
        Vec::new()
    }
}
