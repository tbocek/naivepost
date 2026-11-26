//! F5.4 §S4/S5: what the render writes for the subtitles, kept out of `produce_exec`.

use std::path::Path;

use crate::produce_subtitles as subs;
use crate::project::{Produce, Subtitles};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CueCounts {
    pub from_lines: usize,
    pub from_speech: usize,
}

/// S1: `build` answers one cue per narration line, so anything more a clip put on the sheet is its own speech.
pub fn count_cue_source(counts: &mut CueCounts, cues: &[subs::Cue], lines: usize) {
    if cues.is_empty() {
        return;
    }
    if lines > 0 && cues.len() == lines {
        counts.from_lines += 1;
    } else {
        counts.from_speech += 1;
    }
}

pub fn cue_count_log(cues: usize, counts: &CueCounts) -> String {
    format!(
        ">>> subtitles: {cues} cues from {} spoken line(s) and {} clip(s) of their own speech.",
        counts.from_lines, counts.from_speech
    )
}

/// Burn-in is a choice about the picture; only one of §1's three answers makes it.
pub fn burns(settings: &Produce) -> bool {
    settings.subtitles == Subtitles::BurnedIn
}

pub fn burn_file_name(index: usize, settings: &Produce) -> Option<String> {
    burns(settings).then(|| format!("c{index:03}.srt"))
}

/// One per clip in plan order, `None` for a clip without cues; written after the scratch folder is cleared.
pub fn planned_burns(
    per_clip: &[Vec<subs::Cue>],
    settings: &Produce,
    scratch: &Path,
) -> Vec<Option<(std::path::PathBuf, String)>> {
    per_clip
        .iter()
        .enumerate()
        .map(|(index, cues)| {
            let name = burn_file_name(index, settings)?;
            (!cues.is_empty()).then(|| (scratch.join(name), subs::srt_text(cues)))
        })
        .collect()
}

/// For a `subtitles=` filter in a graph: option-level escapes, then graph-level quotes, so any folder name works.
pub fn filter_path(path: &Path) -> String {
    let mut option = String::new();
    for c in path.display().to_string().chars() {
        if matches!(c, '\\' | ':' | '\'' | ',') {
            option.push('\\');
        }
        option.push(c);
    }
    format!("'{}'", option.replace('\'', "'\\''"))
}

/// §S4: a known language's sidecars this run does not carry go; `final.srt` and unknown sheets stay.
pub fn clear_unticked_sidecars(video: &Path, known: &[String], ticked: &[String]) -> usize {
    let Some(dir) = video.parent() else {
        return 0;
    };
    let stem = crate::produce_render::final_srt_name()
        .trim_end_matches(".srt")
        .to_string();
    let mut gone = 0;
    for code in known.iter().filter(|code| !ticked.contains(code)) {
        for ext in ["srt", "vtt"] {
            let sheet = dir.join(format!("{stem}.{code}.{ext}"));
            if sheet.is_file() && std::fs::remove_file(&sheet).is_ok() {
                gone += 1;
            }
        }
    }
    gone
}

/// §S4: everything an earlier run could leave behind, deleted by exact name before this run writes.
pub fn clear_stale_sidecars(video: &Path, keep: &Path, stems: &[String]) -> usize {
    let produce_dir = video.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut gone = 0;
    for stem in stems.iter() {
        // The stems already carry the language, so the lister gets none.
        for name in crate::produce_render::stale_sidecars(stem, &[]) {
            let victim = produce_dir.join(&name);
            if victim != keep && victim.is_file() {
                let _ = std::fs::remove_file(&victim);
                gone += 1;
            }
        }
    }
    gone
}
