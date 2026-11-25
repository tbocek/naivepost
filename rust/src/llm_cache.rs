//! §09 §6 — the reply cache under `cache/llm/<step>/`: the key, what may be stored, and who caches.
//! [`crate::fix_transcripts::block_key`] keeps its own 16-char hash (F1.8 S3).

use serde_json::{json, Value};

use crate::layout::Tree;
use sha2::{Digest, Sha256};

/// §6's list in its order, model id and thinking flag last: a missing field makes a stale answer look fresh.
#[derive(Debug, Clone)]
pub struct Request<'a> {
    /// Sections cut per §8; an edited prompt misses.
    pub system: &'a str,
    pub user: &'a str,
    pub state: &'a str,
    pub speech: &'a str,
    pub context: &'a str,
    /// One part each, positional: the frame in slot 2 changing is a different question.
    pub images: Vec<String>,
    /// Which pooled draw (the retake pool asks one question N times); `None` if not pooled.
    pub run_index: Option<u32>,
    pub model: &'a str,
    pub thinking: bool,
}

/// The exact values [`key`] hashes; apart from it so "nothing to key on" differs from an odd key.
pub fn parts(request: &Request) -> Vec<Value> {
    let mut out = vec![
        json!(request.system),
        json!(request.user),
        json!(request.state),
        json!(request.speech),
        json!(request.context),
    ];
    for image in &request.images {
        out.push(json!(image));
    }
    // A `null` part, not a skipped one: `Some(0)` and `None` must not collide.
    out.push(match request.run_index {
        Some(index) => json!(index),
        None => Value::Null,
    });
    out.push(json!(request.model));
    out.push(json!(request.thinking));
    out
}

/// Hex sha256 over each part's JSON and a NUL, so no split of one text across parts collides; `None` for no
/// parts or a part JSON refuses (NaN), and then nothing is read or stored.
pub fn key(parts: &[Value]) -> Option<String> {
    if parts.is_empty() {
        return None;
    }
    let mut hasher = Sha256::new();
    for part in parts {
        let bytes = serde_json::to_vec(part).ok()?;
        hasher.update(&bytes);
        hasher.update([0u8]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    Some(hex)
}

/// An empty reply never is: it would turn a step that could still be answered into a permanent "nothing".
pub fn usable(reply: &str) -> bool {
    !reply.trim().is_empty()
}

/// `Failed` carries a log sentence: an unwritable cache makes a slower step, never a failed one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stored {
    Written,
    RefusedEmpty,
    RefusedNoKey,
    Failed(String),
}

/// An unreadable file is a miss, so the step asks again.
pub fn read(tree: &Tree, step: &str, parts: &[Value]) -> Option<String> {
    let key = key(parts)?;
    std::fs::read_to_string(tree.cache_llm(step, &key)).ok()
}

/// For jobs whose digest has no field in [`Request`] (describe folds its frames in); a name `key` never makes misses.
pub fn read_at(tree: &Tree, step: &str, key: &str) -> Option<String> {
    std::fs::read_to_string(tree.cache_llm(step, key)).ok()
}

/// With §6's store rules: an empty reply is never written.
pub fn store_at(tree: &Tree, step: &str, key: &str, reply: &str) -> Stored {
    if !usable(reply) {
        return Stored::RefusedEmpty;
    }
    write_at(tree, step, key, reply)
}

fn write_at(tree: &Tree, step: &str, key: &str, reply: &str) -> Stored {
    let path = tree.cache_llm(step, key);
    if let Some(parent) = path.parent() {
        if let Err(err) = std::fs::create_dir_all(parent) {
            return Stored::Failed(format!("{}: {err}", parent.display()));
        }
    }
    match std::fs::write(&path, reply) {
        Ok(()) => Stored::Written,
        Err(err) => Stored::Failed(format!("{}: {err}", path.display())),
    }
}

/// Nothing touches the filesystem unless keyable and usable.
pub fn store(tree: &Tree, step: &str, parts: &[Value], reply: &str) -> Stored {
    let Some(key) = key(parts) else {
        return Stored::RefusedNoKey;
    };
    if !usable(reply) {
        return Stored::RefusedEmpty;
    }
    write_at(tree, step, &key, reply)
}

/// The five §6 names (describe, transcript, textedit, retake, translate); cut, narration, upload text and the
/// thumbnail must answer afresh.
pub fn uses_cache(job: crate::roles::Job) -> bool {
    matches!(
        job,
        crate::roles::Job::Describe
            | crate::roles::Job::CleanTranscript
            | crate::roles::Job::Joins
            | crate::roles::Job::Retakes
            | crate::roles::Job::Subtitles
    )
}

/// §6's first irregularity: the gap-filling second call is never cached.
pub fn gap_fill_caches(second_call: bool) -> bool {
    !second_call
}

/// The reconstructed numbered text, so a replayed batch fits [`crate::produce_subtitles::merge`] unparsed.
pub fn translate_store_value(reconstructed: &str, _reply: &str) -> String {
    reconstructed.to_string()
}
