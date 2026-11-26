//! Probing a file for the duration its header lacks (§03-shell#8), decoded once per path + size + mtime.

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key {
    pub path: String,
    pub size: i64,
    pub mtime: i64,
}

pub fn key(path: &str, size: i64, mtime: i64) -> Key {
    Key {
        path: path.to_string(),
        size,
        mtime,
    }
}

/// How a duration was arrived at: a 40-minute decode should say so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Header,
    Decoded,
}

/// The header's answer wins; only a header without one pays for a decode.
pub fn duration(
    path: &str,
    header: Option<f64>,
    decoded: Option<f64>,
) -> Result<(f64, Source), String> {
    if let Some(secs) = header {
        return Ok((secs, Source::Header));
    }
    if let Some(secs) = decoded {
        return Ok((secs, Source::Decoded));
    }
    Err(format!(
        "{path}: no duration in the header and nothing to decode it from"
    ))
}

/// In memory: re-measuring is cheap, and a cache file would outlive the recording it describes.
#[derive(Debug, Default)]
pub struct Cache {
    durations: HashMap<Key, f64>,
}

impl Cache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn lookup(&self, key: &Key) -> Option<f64> {
        self.durations.get(key).copied()
    }

    pub fn store(&mut self, key: Key, secs: f64) {
        self.durations.insert(key, secs);
    }
}
