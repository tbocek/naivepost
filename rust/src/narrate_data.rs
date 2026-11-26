//! §07-narrate#3-data: the other files in `narrate/` (previous record, voice, pitch, takes, reference wavs, sample
//! names); `narration.json` itself is [`crate::narration`].

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use crate::layout::Tree;
use crate::narrate_screen::{clamp_pitch, TAKE_MIN_SECONDS};
use crate::narration::Narration;

/// Copied before a run overwrites the record; `Ok(false)` when there is no record yet.
pub fn keep_previous(tree: &Tree) -> Result<bool, String> {
    let from = tree.narration_json();
    let bytes = match fs::read(&from) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(format!("{}: {err}", from.display())),
    };
    let to = tree.narration_prev_json();
    fs::write(&to, bytes).map_err(|err| format!("{}: {err}", to.display()))?;
    Ok(true)
}

/// `None` when absent or unparsable, which must not fail the run.
pub fn previous(tree: &Tree) -> Option<Narration> {
    let text = fs::read_to_string(tree.narration_prev_json()).ok()?;
    serde_json::from_str(&text).ok()
}

/// `narration.json` if readable, else [`previous`], so a corrupt file is not overwritten; missing is a fresh session.
pub fn load_or_previous(tree: &Tree) -> Result<(Narration, bool), String> {
    if let Ok(record) = crate::narration::load(tree) {
        return Ok((record, false));
    }
    previous(tree).map(|record| (record, true)).ok_or_else(|| {
        format!(
            "{} cannot be read and neither can {}",
            tree.narration_json().display(),
            tree.narration_prev_json().display()
        )
    })
}

pub const OWN_VOICE: &str = "own";

/// Trimmed; missing or blank reads [`OWN_VOICE`]. Kept in the project: the describe and transcript workers read it.
pub fn read_voice(tree: &Tree) -> String {
    match fs::read_to_string(tree.voice_txt()) {
        Ok(text) => {
            let id = text.trim();
            if id.is_empty() {
                OWN_VOICE.to_string()
            } else {
                id.to_string()
            }
        }
        Err(_) => OWN_VOICE.to_string(),
    }
}

pub fn write_voice(tree: &Tree, id: &str) -> Result<(), String> {
    let rel = relative(tree, &tree.voice_txt());
    tree.write_file(&rel, id.as_bytes())
}

/// Semitones the reference is shifted by, read clamped to P.eng.pitchRangeSemitones; missing or unparsable is 0.0.
pub fn read_pitch(tree: &Tree) -> f64 {
    match fs::read_to_string(tree.pitch_txt()) {
        Ok(text) => match text.trim().parse::<f64>() {
            Ok(semitones) => clamp_pitch(semitones),
            Err(_) => 0.0,
        },
        Err(_) => 0.0,
    }
}

/// One decimal: the slider's step and a rubberband shift's resolution.
pub fn write_pitch(tree: &Tree, semitones: f64) -> Result<(), String> {
    let rel = relative(tree, &tree.pitch_txt());
    tree.write_file(&rel, format!("{semitones:.1}").as_bytes())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Take {
    pub s: f64,
    pub e: f64,
}

/// Keyed by recording, not narrator slot; missing is an empty map.
pub fn load_takes(tree: &Tree) -> Result<BTreeMap<String, Vec<Take>>, String> {
    let file = tree.takes_json();
    match fs::read_to_string(&file) {
        Ok(text) => serde_json::from_str(&text).map_err(|err| format!("{}: {err}", file.display())),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(err) => Err(format!("{}: {err}", file.display())),
    }
}

/// [`clean_takes`] first; the key goes when nothing survives.
pub fn save_takes(tree: &Tree, recording: &str, takes: &[Take]) -> Result<(), String> {
    let mut all = load_takes(tree)?;
    let cleaned = clean_takes(takes);
    if cleaned.is_empty() {
        all.remove(recording);
    } else {
        all.insert(recording.to_string(), cleaned);
    }
    let text = serde_json::to_string_pretty(&all).map_err(|err| err.to_string())?;
    let rel = relative(tree, &tree.takes_json());
    tree.write_file(&rel, text.as_bytes())
}

/// The recording's file stem, so re-tagging a slot never hands one person's takes to another (§07).
pub fn take_base(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Sorted, ≥ [`TAKE_MIN_SECONDS`], starting ≥ 0; overlapping or touching takes are merged, not rejected.
pub fn clean_takes(takes: &[Take]) -> Vec<Take> {
    let mut kept: Vec<Take> = takes
        .iter()
        .filter(|take| take.e - take.s >= TAKE_MIN_SECONDS && take.s >= 0.0)
        .copied()
        .collect();
    kept.sort_by(|a, b| a.s.total_cmp(&b.s));
    let mut out: Vec<Take> = Vec::with_capacity(kept.len());
    for take in kept {
        match out.last_mut() {
            Some(last) if take.s <= last.e => last.e = last.e.max(take.e),
            _ => out.push(take),
        }
    }
    out
}

/// Above 48 kHz ffmpeg writes `WAVE_FORMAT_EXTENSIBLE`, which the audio server refuses (`loudnorm` outputs 192 kHz).
pub const REF_SAMPLE_RATE: &str = "48000";

/// §10 `P.eng.refLoudness`: single-pass, tight LRA for one speaker across takes from different minutes.
pub const REF_LOUDNESS: &str = "loudnorm=I=-16:TP=-1.5:LRA=7";

pub fn reference_part(tree: &Tree, index: usize) -> PathBuf {
    tree.reference_dir().join(format!("ref_part_{index}.wav"))
}

pub fn reference_list(tree: &Tree) -> PathBuf {
    tree.reference_dir().join("ref_parts.txt")
}

/// Shared by voice, pitch and takes: drop the built reference; the base stays when `keep_base`. Returns how many went.
pub fn drop_reference(tree: &Tree, keep_base: bool) -> usize {
    REFERENCE_TURN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let mut dropped = 0;
    if remove_if_there(&tree.voice_ref_wav()) {
        dropped += 1;
    }
    if !keep_base && remove_if_there(&tree.voice_ref_base_wav()) {
        dropped += 1;
    }
    dropped
}

static REFERENCE_TURN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn reference_turn() -> u64 {
    REFERENCE_TURN.load(std::sync::atomic::Ordering::SeqCst)
}

fn remove_if_there(path: &Path) -> bool {
    match fs::remove_file(path) {
        Ok(()) => true,
        // A directory or a permission refusal is still there: not counted.
        Err(_) => false,
    }
}

/// The first 6 bytes of the key's SHA-1 as hex (`narration::tts_file` uses 8, so this is its own copy).
pub fn sample_hex(key: &str) -> String {
    let digest = Sha1::digest(key.as_bytes());
    let mut hex = String::with_capacity(12);
    for byte in &digest[..6] {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

pub fn sample_path(tree: &Tree, voice: &str, key: &str) -> PathBuf {
    tree.sample_wav(voice, &sample_hex(key))
}

fn relative(tree: &Tree, path: &Path) -> PathBuf {
    path.strip_prefix(tree.dir())
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(path.file_name().unwrap_or_default()))
}
