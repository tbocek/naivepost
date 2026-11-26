//! §4's bill (`spec/11-flow-index.md` §4): one log line saying what a press will cost, from the live session.

use crate::narrate_preview_media::session_tree;
use crate::{
    cut, joins, layout, model_calls, narration, policy, prepare, project::Project, run, word_list,
};

/// As one log line (`Prepare: describe ×2 · fix ×1 …`); `None` when the step asks no model.
pub fn line_for(step: run::Step) -> Option<String> {
    let summary = summary_for(step)?;
    if summary.asked() == 0 {
        return None;
    }
    Some(format!("{}: {}", summary.stage.label(), summary.one_line()))
}

/// The Setup row: `policy ×1`, the call F0.7 makes on the next ▶ after the User Context changed.
pub fn setup_line() -> String {
    let summary = model_calls::setup();
    format!("{}: {}", summary.stage.label(), summary.one_line())
}

pub fn summary_for(step: run::Step) -> Option<model_calls::Summary> {
    let project = crate::ui::window::live_project();
    let tree = session_tree();
    Some(bill_for(step, &project, tree.as_ref()))
}

/// From a project and session folder handed in.
pub fn bill_for(
    step: run::Step,
    project: &Project,
    tree: Option<&layout::Tree>,
) -> model_calls::Summary {
    match step {
        run::Step::Prepare => prepare_bill(project, tree),
        run::Step::Suggest => cut_bill(project, tree),
        run::Step::Narrate => narrate_bill(tree),
        run::Step::Produce => produce_bill(project, tree),
    }
}

/// Prepare: `describe ×(frames/4) · fix ×(lines/25) · retake ×3 or textedit ×(joins)`.
/// Divisors come from `roles::vision_batches`/`prepare::fixer_calls`, so bill and readout move together.
pub fn prepare_bill(project: &Project, tree: Option<&layout::Tree>) -> model_calls::Summary {
    let counts = tree.map_or_else(prepare::Counts::default, |tree| {
        prepare::count(tree, project)
    });
    let marking = policy::marking_pass_of(&project.policy);
    let joins = tree.map_or(0, seam_count);
    model_calls::prepare(counts.frames, counts.lines, marking, joins)
}

/// Cut: `cut ×1 (+web) · captions ×(clips/5) · speed ×1 · effects ×1`, each only when `policy::pass_runs` lets it.
pub fn cut_bill(project: &Project, tree: Option<&layout::Tree>) -> model_calls::Summary {
    let held = tree
        .and_then(|tree| cut::load(tree).ok())
        .unwrap_or_default();
    model_calls::cut(
        held.segs.len(),
        policy::cut_mode_of(&project.policy),
        policy::pass_runs(&project.policy, policy::Pass::Captions),
        policy::pass_runs(&project.policy, policy::Pass::Speeds),
        policy::pass_runs(&project.policy, policy::Pass::Decorations),
    )
}

/// Narrate: `narrate ×1 (+web) · TTS ×(lines)`.
pub fn narrate_bill(tree: Option<&layout::Tree>) -> model_calls::Summary {
    let lines = tree
        .and_then(|tree| narration::load(tree).ok())
        .map_or(0, |narration| narration.entries.len());
    model_calls::narrate(lines)
}

/// Produce: `youtube ×1 (+web) · sd.cpp ×1 when drawn · translate ×(languages × batches)`.
/// The cue count is unknown at press time, so translate counts the ticked languages and the held cut's batches.
pub fn produce_bill(project: &Project, tree: Option<&layout::Tree>) -> model_calls::Summary {
    let languages = project.produce.translate.len();
    let held = tree
        .and_then(|tree| cut::load(tree).ok())
        .unwrap_or_default();
    let publish = project.publish.clone().unwrap_or_default();
    model_calls::produce(
        &publish.prompt,
        publish.own || !publish.frames.is_empty(),
        held.segs.len(),
        languages,
    )
}

/// No word list is zero, not a guess.
fn seam_count(tree: &layout::Tree) -> usize {
    word_list::load(tree)
        .ok()
        .flatten()
        .map_or(0, |words| joins::seams(&words).len())
}

/// Bare names in the table's order; speech is not one (§4 counts text requests).
pub fn models_of_for_test(summary: model_calls::Summary) -> Option<Vec<&'static str>> {
    let names: Vec<&'static str> = summary
        .calls
        .iter()
        .filter(|call| call.calls > 0 && call.model != "tts")
        .map(|call| call.model)
        .collect();
    (!names.is_empty()).then_some(names)
}
