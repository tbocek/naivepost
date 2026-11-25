//! §07-narrate#6-details-confirmed (`Inputs tooltip`): the Narrate row's per-file breakdown.

use crate::narrate_details;
use crate::narrate_rewrite;
use crate::narrate_run;
use crate::ui::narrate_page::NarrateState;

pub fn tooltip(tree: Option<&crate::layout::Tree>, s: &NarrateState) -> String {
    let Some(tree) = tree else {
        return String::new();
    };
    // The cut off disk, not the state's mirror: the tooltip names `cut/cut.json`.
    let cut = crate::cut::load(tree).unwrap_or_default();
    let clips: Vec<(f64, f64)> = cut.segs.iter().map(|seg| (seg.s, seg.e)).collect();
    let seconds = crate::cut_screen::cut_seconds(&cut);
    let narration = crate::narration::Narration {
        entries: s.entries.clone(),
        silent: silent_of(tree),
    };
    let unwritten = narrate_rewrite::indexes_without_line(&clips, &narration)
        .iter()
        .filter(|index| !narration.is_silent(clips[**index].0, clips[**index].1))
        .count();
    let off_cut = narrate_run::lines_off_cut(&clips, &narration);
    let stale = narrate_details::stale_mark(unwritten, off_cut);
    let transcript_lines = crate::textfmt::read_session(&tree.session_tsv())
        .unwrap_or_default()
        .len();
    let context = crate::project::load(tree.dir())
        .map(|opened| opened.context)
        .unwrap_or_default();
    // Only a voice that speaks: captions-only and an unset picker have nothing to name (§6).
    let voice = if s.voice.is_empty() || narrate_run::voice_is_captions_only(&s.voice) {
        None
    } else {
        Some((s.voice.as_str(), s.pitch))
    };
    narrate_details::inputs_tooltip(
        clips.len(),
        seconds,
        &stale,
        transcript_lines,
        &context,
        voice,
    )
}

/// Read from the saved narration: §6 counts silence as the person's decision, so the file is asked.
fn silent_of(tree: &crate::layout::Tree) -> Vec<crate::narration::Silent> {
    crate::narration::load(tree)
        .map(|saved| saved.silent)
        .unwrap_or_default()
}
