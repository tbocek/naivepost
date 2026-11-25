//! §F4.6 / §A.7: what the take band is drawn across, and when it shows at all. The band follows the recording
//! the project tagged, not the built reference on disk (§F4.6 S4 deletes that on every take change).

use std::path::{Path, PathBuf};

use crate::layout;
use crate::narrate_screen;
use crate::project::Project;
use crate::voice_ref;

/// §F4.6 S1: captions have none; a narrator slot needs a source tagged with it; else a voices-folder file.
pub fn recording_exists(tree: &layout::Tree, project: &Project, voice: &str) -> bool {
    recording_path(tree, project, voice).is_some_and(|path| path.is_file())
}

/// The tape's length, else the built reference's length; `None` when there is neither.
pub fn band_seconds(tree: &layout::Tree, project: &Project, voice: &str) -> Option<f64> {
    let length = tape(tree, project, voice).length();
    if length > 0.0 && length.is_finite() {
        return Some(length);
    }
    crate::ui::narrate_band::recording_seconds()
}

thread_local! {
    /// Probed once per (path, size, mtime), not on every paint.
    static LENGTHS: std::cell::RefCell<std::collections::HashMap<(PathBuf, u64, i64), Option<f64>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn probe_cached(path: &Path) -> Option<f64> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |at| at.as_secs() as i64);
    let key = (path.to_path_buf(), meta.len(), mtime);
    if let Some(known) = LENGTHS.with(|lengths| lengths.borrow().get(&key).copied()) {
        return known;
    }
    let seconds = probe_seconds(path);
    LENGTHS.with(|lengths| lengths.borrow_mut().insert(key, seconds));
    seconds
}

pub fn recording_path(tree: &layout::Tree, project: &Project, voice: &str) -> Option<PathBuf> {
    if voice == narrate_screen::CAPTIONS || voice.is_empty() {
        return None;
    }
    if let Some(slot) = crate::narrate_rules::narrator_slot(voice) {
        let source = project
            .sources
            .iter()
            .find(|source| source.narrator == slot as u32)?;
        return Some(layout::resolve(tree.dir(), tree.dir(), &source.path));
    }
    voices_candidate(voice)
}

/// The voices folder's file for an id; a bare stem means its `.wav`.
fn voices_candidate(voice: &str) -> Option<PathBuf> {
    let folder = crate::ui::narrate_voices::voices_folder();
    let named = if voice.ends_with(".wav") {
        voice.to_string()
    } else {
        format!("{voice}.wav")
    };
    Some(folder.join(named))
}

/// A narrator slot's kept stretches across its tagged recordings; any other voice is its file whole.
pub fn tape(tree: &layout::Tree, project: &Project, voice: &str) -> crate::narrate_tape::Tape {
    if let Some(slot) = crate::narrate_rules::narrator_slot(voice) {
        let narrated: Vec<(String, PathBuf)> = project
            .sources
            .iter()
            .filter(|source| source.narrator == slot as u32)
            .map(|source| {
                let file = layout::resolve(tree.dir(), tree.dir(), &source.path);
                (crate::narrate_data::take_base(&file), file)
            })
            .collect();
        let cut = crate::cut::load(tree).unwrap_or_default();
        let kept = crate::narrate_tape::kept(&cut, &crate::ui::page_recordings(), &narrated);
        if !kept.is_empty() {
            return kept;
        }
    }
    // A file ffprobe cannot measure is still the recording: one open-ended stretch.
    match recording_path(tree, project, voice).filter(|path| path.is_file()) {
        Some(file) => {
            let seconds = probe_cached(&file).unwrap_or(f64::INFINITY);
            crate::narrate_tape::whole(file, seconds)
        }
        None => crate::narrate_tape::Tape::default(),
    }
}

/// Silent on failure: `None`, so the page draws no band rather than guessed seconds.
fn probe_seconds(path: &Path) -> Option<f64> {
    if let Some(seconds) = wav_seconds(path) {
        return Some(seconds);
    }
    let configured = crate::settings::from_environment()
        .map(|paths| crate::settings::read(&paths).unwrap_or_default().ffmpeg)
        .unwrap_or_default();
    let seconds = crate::run_stages::probe_duration(&configured, path, &mut |line| {
        crate::ui::window::log_line(line)
    })
    .ok()?;
    (seconds > 0.0).then_some(seconds)
}

fn wav_seconds(path: &Path) -> Option<f64> {
    Some(voice_ref::wav_seconds(path)?.max(0.1))
}
