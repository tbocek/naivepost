//! The narration on disk: `narrate/narration.json` (spec/01-project-and-files.md §4).

use std::fs;

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use crate::cut::is_zero_f64;
use crate::cut::is_zero_i32;
use crate::layout;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    /// The clip's bounds, copied verbatim from the cut (§4).
    pub s: f64,
    pub e: f64,
    /// Seconds from the clip's start on the recording's own clock, rate ignored ([`output_seconds`]).
    #[serde(skip_serializing_if = "is_zero_f64", default)]
    pub at: f64,
    /// `""` is a line deleted on purpose: still an entry, so a rebuild does not bring it back as a blank to fill.
    pub text: String,
    pub emotion: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pos: String,
    #[serde(skip_serializing_if = "is_zero_i32", default)]
    pub roll: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Silent {
    pub s: f64,
    pub e: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Narration {
    // Always written: `"entries": []` says every clip was heard and nothing was to be said.
    pub entries: Vec<Entry>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub silent: Vec<Silent>,
}

/// The performer and blend this build speaks with; in the cache key so an older take is never served as current.
const TTS_PREFIX: &str = "25e0.85";

/// Adds nothing to the cache key, so takes made before the voice picker still match.
const OWN_VOICE: &str = "own";

/// The key after the prefix: `[roll#][voice|]text|emotion`, each salt once and in this order.
fn key_body(entry: &Entry, voice: Option<&str>, emotion: &str) -> String {
    let mut body = format!("{}|{}", entry.text, emotion);
    if let Some(voice) = voice.filter(|v| *v != OWN_VOICE && *v != "narrator1") {
        body = format!("{voice}|{body}");
    }
    if entry.roll > 0 {
        // A line never re-rolled keeps the key it already had.
        body = format!("{}#{body}", entry.roll);
    }
    body
}

impl Narration {
    pub fn sort(&mut self) {
        sort_entries(&mut self.entries);
    }

    pub fn is_silent(&self, s: f64, e: f64) -> bool {
        self.silent.iter().any(|q| q.s == s && q.e == e)
    }

    /// Its last line was deleted and none added since; ▶ Write-and-speak never writes into it (12 §3.24).
    pub fn left_silent(&self, s: f64, e: f64) -> bool {
        self.is_silent(s, e) && !self.has_line(s, e)
    }

    pub fn has_line(&self, s: f64, e: f64) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.s == s && entry.e == e)
    }
}

/// `at` divided by the clip's rate, so a line stays on its picture at any speed (§4).
/// A rate of 0 or less (a still frame) leaves `at` as it is.
pub fn output_seconds(at: f64, rate: f64) -> f64 {
    if rate <= 0.0 {
        return at;
    }
    at / rate
}

/// The name of one take: everything that decides how this line comes back (§4).
pub fn tts_key(entry: &Entry, voice: Option<&str>, emotion_vector: Option<[f64; 8]>) -> String {
    let emotion = match emotion_vector {
        Some(vector) => format_vector(&vector),
        None => entry.emotion.clone(),
    };
    // The prefix stays first, so an older take is unreachable however the rest is salted.
    format!("{}|{}", TTS_PREFIX, key_body(entry, voice, &emotion))
}

pub fn key_for(entry: &Entry, voice: Option<&str>) -> String {
    tts_key(
        entry,
        voice,
        crate::narrate_tts::emotion_vector(&entry.emotion),
    )
}

fn format_vector(vector: &[f64; 8]) -> String {
    vector
        .iter()
        .map(|v| {
            let rounded = (v * 1000.0).round() / 1000.0;
            if rounded == 0.0 {
                return "0".to_string();
            }
            format!("{rounded}")
        })
        .collect::<Vec<_>>()
        .join(",")
}

pub fn tts_file(key: &str) -> String {
    let digest = Sha1::digest(key.as_bytes());
    let mut hex = String::with_capacity(16);
    for byte in &digest[..8] {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

pub fn tts_seed(key: &str) -> u32 {
    let digest = Sha1::digest(key.as_bytes());
    u32::from_be_bytes([digest[8], digest[9], digest[10], digest[11]])
}

/// Lines in playing order: by clip, then by placement within it.
pub fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by(|a, b| a.s.total_cmp(&b.s).then(a.at.total_cmp(&b.at)));
}

/// Every entry with words; a blank line is a deliberate silence.
pub fn lines_to_speak(entries: &[Entry]) -> Vec<Entry> {
    entries
        .iter()
        .filter(|entry| !entry.text.trim().is_empty() && entry.pos.is_empty())
        .cloned()
        .collect()
}

pub fn has_lines(entries: &[Entry]) -> bool {
    entries.iter().any(|entry| !entry.text.trim().is_empty())
}

/// Read `narrate/narration.json`; no file is a narration with no entries.
pub fn load(tree: &layout::Tree) -> Result<Narration, String> {
    let file = tree.narration_json();
    let text = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Narration::default()),
        Err(err) => return Err(format!("{}: {err}", file.display())),
    };
    let mut narration: Narration =
        serde_json::from_str(&text).map_err(|err| format!("{}: {err}", file.display()))?;
    // A hand-edited file may be out of playing order.
    narration.sort();
    Ok(narration)
}

pub fn save_held(held: &Narration, tree: &layout::Tree) -> Result<(), String> {
    let mut record = held.clone();
    record.silent = load(tree)?.silent;
    save(&record, tree)
}

/// The one function that writes `narration.json` (§4).
pub fn save(narration: &Narration, tree: &layout::Tree) -> Result<(), String> {
    let mut sorted = narration.clone();
    sorted.sort();
    let text = serde_json::to_string_pretty(&sorted).map_err(|err| err.to_string())?;
    let file = tree.narration_json();
    let rel = file
        .strip_prefix(tree.dir())
        .unwrap_or(std::path::Path::new("narrate/narration.json"));
    tree.write_file(rel, text.as_bytes())
}
