//! F1.11's missing half: the producer of `cache/waves/<lane>.wave`.

use std::path::Path;

use crate::layout::Tree;
use crate::transcribe;
use crate::wave::{self, Wave};

pub const PEAK_HZ: f64 = 200.0;

pub const SAMPLES_PER_BUCKET: usize = (transcribe::SAMPLE_RATE as usize) / (PEAK_HZ as usize);

fn peak_byte(top: i32) -> u8 {
    (((top as i64 * 255) / 32767).min(255)) as u8
}

pub fn peaks_from_s16(samples: &[i16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() / SAMPLES_PER_BUCKET + 1);
    for bucket in samples.chunks(SAMPLES_PER_BUCKET) {
        let top = bucket
            .iter()
            .map(|s| (s.unsigned_abs()) as i32)
            .max()
            .unwrap_or(0);
        out.push(peak_byte(top));
    }
    out
}

/// Where a recording's own loud level is put before its envelope is read for a cut edge or a silence.
pub const LEVEL_TARGET: f64 = 200.0;
/// The most a quiet recording is raised (36 dB): beyond it the "speech" is the room.
pub const LEVEL_GAIN_MAX: f64 = 64.0;

/// How much to raise a recording so its loud moments sit at [`LEVEL_TARGET`], never under 1 (a loud recording
/// is left as it is). The loud level is the 98th percentile of its 5 ms peaks, and at least an eighth of the
/// loudest one, so a recording that is mostly silence is still measured by what is said in it.
pub fn level_gain(tops: &[i32]) -> f64 {
    if tops.is_empty() {
        return 1.0;
    }
    let mut sorted = tops.to_vec();
    sorted.sort_unstable();
    let loud = sorted[(sorted.len() * 98 / 100).min(sorted.len() - 1)];
    let loudest = *sorted.last().unwrap_or(&0);
    let reference = f64::from(loud.max(loudest / 8).max(1));
    (LEVEL_TARGET * 32767.0 / 255.0 / reference).clamp(1.0, LEVEL_GAIN_MAX)
}

/// The envelope of these samples with the recording brought to its own level: what every rule that asks "is
/// this sound or quiet" reads. The thresholds were set on recordings that peak near full scale; a recording
/// made 30 dB lower fell under them whole (10-htlc, 2026-11-13: speech at 6 of 255, the floor at 8, so no word's
/// tail was ever found and the cut stood on the aligner's early end, "eingesetzt werd").
pub fn levelled_peaks_from_s16(samples: &[i16]) -> Vec<u8> {
    let tops: Vec<i32> = samples
        .chunks(SAMPLES_PER_BUCKET)
        .map(|bucket| {
            bucket
                .iter()
                .map(|s| i32::from(s.unsigned_abs()))
                .max()
                .unwrap_or(0)
        })
        .collect();
    let gain = level_gain(&tops);
    tops.iter()
        .map(|top| peak_byte((f64::from(*top) * gain).min(32767.0) as i32))
        .collect()
}

/// The same for an envelope already stored in bytes, where the samples are not at hand: coarser (a quiet
/// recording holds few distinct values), but on its own level.
pub fn levelled_peaks(peaks: &[u8]) -> Vec<u8> {
    let tops: Vec<i32> = peaks
        .iter()
        .map(|peak| i32::from(*peak) * 32767 / 255)
        .collect();
    let gain = level_gain(&tops);
    if gain <= 1.0 {
        return peaks.to_vec();
    }
    tops.iter()
        .map(|top| peak_byte((f64::from(*top) * gain).min(32767.0) as i32))
        .collect()
}

/// Where the preview puts a recording's loud level, as a share of full scale (about -10 dB): under
/// [`LEVEL_TARGET`] by enough that what is louder than the speech's usual peaks has room. The player has no
/// limiter, and Produce, which has one, goes about 8 dB further.
pub const PREVIEW_LEVEL: f64 = 0.3;

/// How much louder the Cut preview plays a recording so a quiet one is heard at a normal level (05 F2.5 S6a):
/// its loud level ([`level_gain`]'s measure, the speech and not the odd peak) brought to [`PREVIEW_LEVEL`], never
/// under 1. Measured on the speech so that the recordings of one session, made at one level, are raised alike;
/// held to each one's loudest peak instead, 34 recordings of one lecture came out between 2.6 and 7.8 times.
pub fn preview_gain(peaks: &[u8]) -> f64 {
    if peaks.iter().all(|peak| *peak == 0) {
        return 1.0;
    }
    let tops: Vec<i32> = peaks
        .iter()
        .map(|peak| i32::from(*peak) * 32767 / 255)
        .collect();
    (level_gain(&tops) * PREVIEW_LEVEL * 255.0 / LEVEL_TARGET).max(1.0)
}

/// The s16 samples of the wav [`crate::decode_audio`] wrote (`pcm_s16le`, mono, 16 kHz).
pub fn read_wav_samples(path: &Path) -> Result<Vec<i16>, String> {
    let bytes = std::fs::read(path).map_err(|err| format!("{}: {err}", path.display()))?;
    let why = |what: &str| format!("{}: {what}", path.display());
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(why("not a RIFF/WAVE file"));
    }
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let tag = &bytes[at..at + 4];
        // Chunk length is little-endian and padded to an even count; the data itself stops at the length.
        let len = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]])
            as usize;
        let body = at + 8;
        let end = body + len;
        if end > bytes.len() {
            return Err(why("a chunk runs past the end of the file"));
        }
        if tag == b"data" {
            let body = &bytes[body..end];
            if body.len() % 2 != 0 {
                return Err(why(
                    "an odd number of bytes where s16 samples were expected",
                ));
            }
            return Ok(body
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
                .collect());
        }
        // Even-padded step, and never zero: a malformed length must not spin here.
        at += 8 + len + (len % 2);
    }
    Err(why("no data chunk -- nothing was decoded into it"))
}

/// `count` s16 samples of the same wav from sample `from` on, read in place: a seek, not the whole file. Fewer where the
/// file ends first. F1.11's hiss rule reads a few hundred milliseconds around one edge this way.
pub fn read_wav_span(path: &Path, from: usize, count: usize) -> Result<Vec<i16>, String> {
    use std::io::{Read, Seek, SeekFrom};
    let why = |what: String| format!("{}: {what}", path.display());
    let mut file = std::fs::File::open(path).map_err(|err| why(err.to_string()))?;
    let mut head = [0u8; 12];
    file.read_exact(&mut head)
        .map_err(|err| why(err.to_string()))?;
    if &head[..4] != b"RIFF" || &head[8..12] != b"WAVE" {
        return Err(why("not a RIFF/WAVE file".into()));
    }
    loop {
        let mut chunk = [0u8; 8];
        file.read_exact(&mut chunk)
            .map_err(|_| why("no data chunk -- nothing was decoded into it".into()))?;
        let len = u64::from(u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]));
        if &chunk[..4] == b"data" {
            let have = (len / 2) as usize;
            let from = from.min(have);
            let count = count.min(have - from);
            file.seek(SeekFrom::Current(from as i64 * 2))
                .map_err(|err| why(err.to_string()))?;
            let mut bytes = vec![0u8; count * 2];
            file.read_exact(&mut bytes)
                .map_err(|err| why(err.to_string()))?;
            return Ok(bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
                .collect());
        }
        file.seek(SeekFrom::Current((len + len % 2) as i64))
            .map_err(|err| why(err.to_string()))?;
    }
}

/// [`stamp`] of a source as the project stores its path (`project:` resolves inside the project). This is what
/// [`crate::wave::read`] checks a cache header against, so it is never taken from the cache file itself.
pub(crate) fn stamp_of_stored(tree: &crate::layout::Tree, stored: &str) -> Option<(i64, i64)> {
    let path = match stored.strip_prefix("project:") {
        Some(rel) => tree.dir().join(rel),
        None => std::path::PathBuf::from(stored),
    };
    stamp(&path).ok()
}

pub(crate) fn stamp(recording: &Path) -> Result<(i64, i64), String> {
    let meta =
        std::fs::metadata(recording).map_err(|err| format!("{}: {err}", recording.display()))?;
    let mtime = meta
        .modified()
        .map_err(|err| format!("{}: no modification time ({err})", recording.display()))?
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|err| {
            format!(
                "{}: modification time before the epoch ({err})",
                recording.display()
            )
        })?
        .as_secs() as i64;
    Ok((meta.len() as i64, mtime))
}

/// The line said when a recording's envelope is measured.
pub fn measuring_log(lane: &str) -> String {
    format!(">>> [{lane}] measuring the sound's envelope")
}

/// Measure one lane's envelope into `cache/waves/<lane>.wave`, unless it is already there.
pub fn ensure(
    tree: &Tree,
    lane: &str,
    source: &Path,
    log: &mut impl FnMut(&str),
) -> Result<(), String> {
    let (size, mtime) = stamp(source)?;
    if let Ok(Some(_)) = wave::read(tree, lane, size, mtime) {
        return Ok(());
    }
    let decoded = tree.voice16k_wav(lane);
    // A recording's own line, so the log pane folds it with the stage's other per-recording lines: said as a stage
    // line it broke every fold, and each recording's five speech lines showed again after it (11-news, 2026-11-21).
    log(&measuring_log(lane));
    let samples = read_wav_samples(&decoded)?;
    let peaks = peaks_from_s16(&samples);
    if peaks.is_empty() {
        return Err(format!(
            "{}: the decoded audio holds no samples",
            decoded.display()
        ));
    }
    let wave = Wave {
        hz: PEAK_HZ,
        chans: vec![peaks],
    };
    wave::write(tree, lane, &wave, size, mtime)
}
