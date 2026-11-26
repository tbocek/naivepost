//! The waveform cache of 01 §6: `cache/waves/<lane>.wave`, magic `AWV4`, a header naming the recording it was
//! made from, then the peak bytes.

use std::path::Path;

use crate::layout;

/// Changes with the layout, so an old cache is not read rather than misread.
pub const MAGIC: &[u8; 4] = b"AWV4";

/// After the magic: `chans` u8, `hz` u16, `count` u32, `size` i64, `mtime` i64, little-endian, unpadded.
pub const HEADER_LEN: usize = 1 + 2 + 4 + 8 + 8;

/// A lane's peaks: one equal-length block of bytes per channel.
#[derive(Debug, Clone, PartialEq)]
pub struct Wave {
    /// Peaks per second; the header keeps whole hertz (u16), so the writer rounds before it gets here.
    pub hz: f64,
    pub chans: Vec<Vec<u8>>,
}

pub fn encode(wave: &Wave, size: i64, mtime: i64) -> Result<Vec<u8>, String> {
    let count = match wave.chans.first() {
        None => return Err("a wave with no channels has nothing to cache".to_string()),
        Some(first) => first.len(),
    };
    if wave.chans.iter().any(|c| c.len() != count) {
        return Err("a wave's channels must hold the same number of peaks".to_string());
    }
    if count > u32::MAX as usize {
        return Err(format!("{} peaks is past what the header holds", count));
    }
    if wave.hz < 1.0 || wave.hz > f64::from(u16::MAX) {
        return Err(format!(
            "{} peaks per second does not fit the header",
            wave.hz
        ));
    }

    let mut out = Vec::with_capacity(HEADER_LEN + wave.chans.len() * count);
    out.extend_from_slice(MAGIC);
    out.push(wave.chans.len() as u8);
    out.extend_from_slice(&(wave.hz as u16).to_le_bytes());
    out.extend_from_slice(&(count as u32).to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&mtime.to_le_bytes());
    for chan in &wave.chans {
        out.extend_from_slice(chan);
    }
    Ok(out)
}

pub fn decode(bytes: &[u8], size: i64, mtime: i64) -> Option<Wave> {
    if bytes.len() < MAGIC.len() + HEADER_LEN || &bytes[..MAGIC.len()] != MAGIC {
        return None;
    }
    let head = &bytes[MAGIC.len()..MAGIC.len() + HEADER_LEN];
    let chans = head[0];
    // A u16 at 1, not at 2: the header is packed.
    let hz = u16::from_le_bytes([head[1], head[2]]);
    let count = u32::from_le_bytes(head[3..7].try_into().ok()?) as usize;
    let stored_size = i64::from_le_bytes(head[7..15].try_into().ok()?);
    let stored_mtime = i64::from_le_bytes(head[15..23].try_into().ok()?);

    if chans == 0 || chans > 2 || hz == 0 {
        return None;
    }
    if stored_size != size || stored_mtime != mtime {
        return None;
    }
    let body = &bytes[MAGIC.len() + HEADER_LEN..];
    // Exactly `chans` blocks: shorter was cut off mid-write, longer is a format this reader does not know.
    if body.len() != usize::from(chans) * count {
        return None;
    }
    let chans = if count == 0 {
        vec![Vec::new(); usize::from(chans)]
    } else {
        body.chunks(count).map(<[u8]>::to_vec).collect()
    };
    Some(Wave {
        hz: f64::from(hz),
        chans,
    })
}

pub fn write(
    tree: &layout::Tree,
    lane: &str,
    wave: &Wave,
    size: i64,
    mtime: i64,
) -> Result<(), String> {
    let bytes = encode(wave, size, mtime)?;
    let path = tree.wave(lane);
    let rel = relative(&path, tree.dir());
    tree.write_file(&rel, &bytes)
}

/// `None` when there is no cache or it does not apply to the recording drawn now.
pub fn read(
    tree: &layout::Tree,
    lane: &str,
    size: i64,
    mtime: i64,
) -> Result<Option<Wave>, String> {
    let path = tree.wave(lane);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("{}: {err}", path.display())),
    };
    Ok(decode(&bytes, size, mtime))
}

fn relative(path: &Path, dir: &Path) -> std::path::PathBuf {
    path.strip_prefix(dir).unwrap_or(path).to_path_buf()
}
