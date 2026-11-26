//! §07-narrate#3-data's writes from the Narrate page: the two one-line settings and `takes.json`.

use crate::layout::Tree;
use crate::narrate_data;
use crate::ui::narrate_page::NarrateState;

/// The one writer of `narrate/pitch.txt`, with S4's invalidation of the shifted copy. `None` = no folder, or done.
pub fn note_pitch_for_session(semitones: f64) -> Option<String> {
    let tree = crate::ui::window::narrate_session_tree()?;
    crate::voice_ref::invalidate_for_change(&tree, crate::voice_ref::Changed::Pitch);
    // A reason reaches the log rather than the status line, which is about the voice.
    narrate_data::write_pitch(&tree, semitones).err()
}

/// `narrate/takes.json` after either take door, with S4's invalidation. `None` = nothing to write, or done.
pub fn note_takes_for_session(takes: &[(f64, f64)]) -> Option<String> {
    let tree = crate::ui::window::narrate_session_tree()?;
    let voice = crate::ui::narrate_page::read_state().voice;
    let project = crate::project::load(tree.dir()).ok()?;
    if crate::narrate_band_face::tape(&tree, &project, &voice).is_empty()
        && tree.voice_ref_base_wav().exists()
    {
        return Some("the recording behind this voice is gone".to_string());
    }
    crate::voice_ref::invalidate_for_change(&tree, crate::voice_ref::Changed::Takes);
    note_takes(&tree, &voice, takes)
}

/// `narrate/voice.txt` after a pick, with S4's invalidation of the old reference.
pub fn note_voice_for_session(id: &str) -> Result<(), String> {
    let Some(tree) = crate::ui::window::narrate_session_tree() else {
        return Ok(());
    };
    narrate_data::write_voice(&tree, id)?;
    crate::voice_ref::invalidate_for_change(&tree, crate::voice_ref::Changed::Voice);
    Ok(())
}

pub fn load_page(tree: &Tree, line: f64) -> NarrateState {
    let project = crate::project::load(tree.dir()).ok();
    let cut = crate::cut::load(tree).unwrap_or_default();
    let narration = crate::narration::load(tree).unwrap_or_default();
    let clips: Vec<crate::cut::Seg> = cut
        .segs
        .iter()
        .filter(|seg| seg.e > seg.s)
        .cloned()
        .collect();
    let session = if clips.iter().any(|seg| seg.s <= line && line < seg.e) {
        line
    } else {
        clips.first().map(|seg| seg.s).unwrap_or(0.0)
    };
    let mut state = NarrateState {
        entries: narration.entries,
        segs: clips.clone(),
        language: project
            .as_ref()
            .map(|project| project.policy.language.value.clone())
            .unwrap_or_default(),
        session,
        cut_at: crate::cut_play::cut_time(&clips, session).unwrap_or(0.0),
        length: crate::cut_screen::cut_seconds(&cut),
        clips: clips.len(),
        has_cut: !clips.is_empty(),
        narrators: project
            .as_ref()
            .map(|project| {
                project
                    .sources
                    .iter()
                    .map(|source| source.narrator as usize)
                    .max()
                    .unwrap_or(0)
            })
            .unwrap_or(0),
        voice_files: crate::voices::list_wavs(&crate::ui::narrate_voices::voices_folder()),
        voice: project_voice(tree),
        covered_spans: crate::timeline::filmed_runs(&crate::ui::cut_folds::page_recordings()),
        // Whether a line's clip is filmed is asked per line of `covered_spans`; this only turns that answer off.
        recording_covers_clip: true,
        ..NarrateState::default()
    };
    state = seed_from_disk(tree, state);
    crate::ui::narrate_inputs_tally::apply(&mut state, Some(tree));
    state
}

/// `voice.txt`; with none, the narrator Prepare tagged, else no voice: a default nobody stored is not a choice.
pub fn project_voice(tree: &Tree) -> String {
    if tree.voice_txt().is_file() || take_recording_key(tree).is_some() {
        narrate_data::read_voice(tree)
    } else {
        String::new()
    }
}

/// The voice, the slider's shift and the take list come off disk; only a file that exists is copied over.
pub fn seed_from_disk(tree: &Tree, mut state: NarrateState) -> NarrateState {
    if tree.voice_txt().is_file() {
        state.voice = narrate_data::read_voice(tree);
    }
    if tree.pitch_txt().is_file() {
        state.pitch = narrate_data::read_pitch(tree);
    }
    if state.takes.is_empty() {
        state.takes = stored_takes(tree, &state.voice);
    }
    state
}

/// In seconds of the voice's tape ([`crate::narrate_tape::Tape::takes_on`]); empty with no recording or picks.
pub fn stored_takes(tree: &Tree, voice: &str) -> Vec<(f64, f64)> {
    let Ok(project) = crate::project::load(tree.dir()) else {
        return Vec::new();
    };
    let tape = crate::narrate_band_face::tape(tree, &project, voice);
    tape.takes_on(&narrate_data::load_takes(tree).unwrap_or_default())
}

/// Narrator 1's own stem: keyed by recording, so re-tagging a slot never hands one person's takes to another.
pub fn take_recording_key(tree: &Tree) -> Option<String> {
    let project = crate::project::load(tree.dir()).ok()?;
    let source = project.sources.iter().find(|source| source.narrator == 1)?;
    let key = narrate_data::take_base(std::path::Path::new(&source.path));
    (!key.is_empty()).then_some(key)
}

pub fn note_takes(tree: &Tree, voice: &str, takes: &[(f64, f64)]) -> Option<String> {
    let project = crate::project::load(tree.dir()).ok()?;
    let tape = crate::narrate_band_face::tape(tree, &project, voice);
    if tape.is_empty() {
        return None;
    }
    let stored = match narrate_data::load_takes(tree) {
        Ok(stored) => stored,
        Err(why) => return Some(why),
    };
    // "No takes left" has to be true of the seconds outside the cut as well.
    if takes.is_empty() {
        for recording in stored.keys().filter(|base| tape.bases().contains(base)) {
            if let Err(why) = narrate_data::save_takes(tree, recording, &[]) {
                return Some(why);
            }
        }
        return None;
    }
    for (recording, picked) in tape.store(takes, &stored) {
        if let Err(why) = narrate_data::save_takes(tree, &recording, &picked) {
            return Some(why);
        }
    }
    None
}
