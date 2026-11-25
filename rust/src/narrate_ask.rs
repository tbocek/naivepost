//! F4.2's live seam: the gather-and-drive half of what ▶ does when nothing is scripted.

use crate::cut::{self, Seg};
use crate::layout::Tree;
use crate::narrate_data;
use crate::narrate_run::Written;

pub fn run(
    tree: &Tree,
    project: &crate::project::Project,
    bounds: &[(f64, f64)],
    progress: &mut dyn FnMut(u32, u32),
) -> Result<Vec<Written>, String> {
    let cut_ = cut::load(tree).unwrap_or_default();
    let segs: Vec<Seg> = bounds
        .iter()
        .filter_map(|(start, end)| {
            cut_.segs
                .iter()
                .find(|seg| (seg.s - start).abs() < 1e-6 && (seg.e - end).abs() < 1e-6)
                .cloned()
        })
        .collect();
    let rows = crate::textfmt::read_session(&tree.session_tsv()).unwrap_or_default();
    let voice = narrate_data::read_voice(tree);
    let narrator = crate::sources::narrator_of(project, 1).unwrap_or("");
    let paths = crate::settings::from_environment().ok_or_else(|| {
        format!(
            "{}/narrate: no settings folder to read the address from",
            crate::narrate_live::STEP
        )
    })?;
    // Both wordings are the shipped prompt plus the profile's section for the step (`prompt_text`).
    let read_prompt = |key: &str| {
        let shipped = crate::prompts::shipped_text(key).unwrap_or_default();
        crate::settings::prompt_text(&paths, key, &shipped).unwrap_or(shipped)
    };
    let request = crate::narrate_call::request_for_clips(
        tree,
        project,
        &voice,
        &read_prompt("narrate"),
        &read_prompt("system"),
        &segs,
    );
    let cancelled = crate::cancel_leg::cancel_check_now();
    // §12 #22/#27: a tool round names its clips, so lines match by clip number, in any order.
    crate::narrate_call::drive_by_clips(
        &segs,
        |attempt, thinking| {
            crate::narrate_live::ask_round(
                tree, &request, &segs, &rows, narrator, attempt, thinking, &cancelled,
            )
        },
        // §F4.2: progress = written clips / clips, so the run bar moves per clip.
        progress,
        // §12 #23: a refusal names the clips whose lines will not fit, measured by the page's mirror.
        |written| unfitted_clips(&segs, &cut_.fx, written),
        crate::ui::window::log_line,
    )
}

pub fn unfitted_clips(segs: &[Seg], fx: &[crate::cut::Fx], written: &[Written]) -> Vec<u32> {
    let mut bad: Vec<u32> = Vec::new();
    for (number, seg) in segs.iter().enumerate() {
        let mine: Vec<&Written> = written
            .iter()
            .filter(|line| (line.start - seg.s).abs() < 1e-6 && (line.end - seg.e).abs() < 1e-6)
            .collect();
        if mine.is_empty() {
            continue;
        }

        let lines: Vec<(usize, f64, f64)> = mine
            .iter()
            .enumerate()
            .map(|(index, line)| {
                (
                    index,
                    line.at,
                    crate::narrate_screen::page_speech_seconds(
                        line.text.chars().count(),
                        crate::narrate_screen::SPEECH_CHARS_PER_SECOND,
                    ),
                )
            })
            .collect();
        let fit = crate::narrate_screen::fit_through_speeds(seg, fx, &lines);
        if matches!(fit, crate::narrate_screen::Fit::Overruns { .. }) {
            bad.push(number as u32 + 1);
        }
    }
    bad
}
