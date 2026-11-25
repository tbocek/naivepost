//! P.policy.narrationRewrite — which clips the one narration call covers.

use crate::narration::Narration;

pub fn clips_to_write(
    rewrite: bool,
    clips: &[(f64, f64)],
    narration: &Narration,
) -> Vec<(f64, f64)> {
    clips
        .iter()
        .copied()
        .filter(|(start, end)| !narration.left_silent(*start, *end))
        .filter(|(start, end)| rewrite || !narration.has_line(*start, *end))
        .collect()
}

/// The `<why>` of F4.1 S3's `>>> narrate: <why> — writing N clip(s), …` log line.
pub fn why(
    rewrite: bool,
    clips_without_line: &[usize],
    total_clips: usize,
    entries: usize,
    lines_off_cut: usize,
) -> String {
    if rewrite {
        return "rewriting every line".to_string();
    }
    // Nothing written anywhere is the head of the flow, not a missing clip.
    if entries == 0 || total_clips == 0 {
        return "there is no narration yet".to_string();
    }
    if lines_off_cut > 0 {
        return "the narration has lines for clips the cut no longer has".to_string();
    }
    match clips_without_line.first() {
        Some(index) => format!(
            "clip {} has no narration \u{2014} it is new, or the cut moved under it",
            index + 1
        ),
        None => "every clip already has a line".to_string(),
    }
}

/// 0-based indexes of the clips with no line.
pub fn indexes_without_line(clips: &[(f64, f64)], narration: &Narration) -> Vec<usize> {
    clips
        .iter()
        .enumerate()
        .filter(|(_, (start, end))| !narration.has_line(*start, *end))
        .filter(|(_, (start, end))| !narration.left_silent(*start, *end))
        .map(|(index, _)| index)
        .collect()
}

/// F4.1 S3's whole log line; owns the frame so the wording of `<why>` cannot drift from it.
pub fn log_line(reason: &str, clips: usize) -> String {
    if clips == 0 {
        return format!(
            ">>> narrate: {reason} \u{2014} nothing to write, speaking the lines there"
        );
    }
    format!(
        ">>> narrate: {reason} \u{2014} writing {clips} clip(s), one LLM call, then speaking them"
    )
}
