//! F1.3 S1 — the decode every other Prepare step reads: `voice16k.wav`, mono 16 kHz, a real wav so ffprobe reads
//! the take's length off its header.

use std::path::{Path, PathBuf};

use crate::layout::Tree;
use crate::separate_media;
use crate::transcribe;

/// The rate is [`transcribe::SAMPLE_RATE`], not a literal: a drifted rate would shift every word time silently.
pub fn decode_plan() -> Vec<String> {
    vec![
        "-vn".into(),
        // On the recording's own clock: a late sound track keeps its lead as silence, so sample 0 is second 0.
        "-af".into(),
        CLOCK_FILTER.into(),
        "-ar".into(),
        transcribe::SAMPLE_RATE.to_string(),
        "-ac".into(),
        "1".into(),
        "-c:a".into(),
        "pcm_s16le".into(),
    ]
}

pub const CLOCK_FILTER: &str = "aresample=async=1:first_pts=0";

/// Marks a decode on the recording's own clock ([`CLOCK_FILTER`]); one without it is moved over by [`ensure`].
pub fn clock_mark(tree: &Tree, lane: &str) -> PathBuf {
    tree.voice16k_wav(lane).with_file_name("voice16k.clock")
}

const MOST_LEAD_SAMPLES: usize = transcribe::SAMPLE_RATE as usize;

/// Existence is the marker, not size (an empty recording decodes to a header-only wav).
pub fn already_decoded(tree: &Tree, lane: &str) -> bool {
    tree.voice16k_wav(lane).exists()
}

pub fn decode(
    configured_ffmpeg: &str,
    source: &Path,
    out: &Path,
    log: &mut impl FnMut(&str),
) -> Result<(), String> {
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|err| format!("{}: {err}", parent.display()))?;
    }
    let mut args: Vec<String> = vec![
        "-y".to_string(),
        "-i".to_string(),
        source.display().to_string(),
    ];
    args.extend(decode_plan());
    args.push(out.display().to_string());
    let owned: Vec<&str> = args.iter().map(String::as_str).collect();
    crate::subprocess::run(&separate_media::program(configured_ffmpeg), &owned, log)
        .map_err(|err| format!("{}: {err}", out.display()))?;
    if out.exists() {
        return Ok(());
    }
    Err(format!("{}: the decode produced nothing", out.display()))
}

/// `lane` is the row's own lane, not the file's stem on disk.
pub fn ensure(
    tree: &Tree,
    lane: &str,
    source: &Path,
    configured_ffmpeg: &str,
    log: &mut impl FnMut(&str),
) -> Result<PathBuf, String> {
    let out = tree.voice16k_wav(lane);
    let mark = clock_mark(tree, lane);
    if already_decoded(tree, lane) && mark.exists() {
        return Ok(out);
    }
    if !source.exists() {
        return Err(format!(
            "{}: the recording named by the row is not there",
            source.display()
        ));
    }
    if already_decoded(tree, lane) {
        // A move that cannot be made keeps the older decode and is tried again next time: Prepare carries on.
        if let Err(why) = move_to_the_recordings_clock(tree, lane, source, configured_ffmpeg, log) {
            let fresh = out.with_file_name("voice16k.clock.wav");
            let _ = std::fs::remove_file(&fresh).or_else(|_| std::fs::remove_dir_all(&fresh));
            log(&format!(
                "!!! [{lane}] could not decode again on the recording's own clock -- the older decode stays, its times \
                 21 ms or so ahead of the file: {why}"
            ));
            return Ok(out);
        }
    } else {
        decode(configured_ffmpeg, source, &out, log)?;
    }
    std::fs::write(&mark, "the recording's own clock\n")
        .map_err(|err| format!("{}: {err}", mark.display()))?;
    Ok(out)
}

/// An older decode (before [`CLOCK_FILTER`]) is made again and every time on it moves later by the new lead; a
/// lead negative or over a second is no lead: those times are thrown away and made again.
fn move_to_the_recordings_clock(
    tree: &Tree,
    lane: &str,
    source: &Path,
    configured_ffmpeg: &str,
    log: &mut impl FnMut(&str),
) -> Result<(), String> {
    let out = tree.voice16k_wav(lane);
    let fresh = out.with_file_name("voice16k.clock.wav");
    decode(configured_ffmpeg, source, &fresh, log)?;
    let old = crate::wave_build::read_wav_samples(&out)?.len();
    let new = crate::wave_build::read_wav_samples(&fresh)?.len();
    let lead = new as i64 - old as i64;
    if (0..=MOST_LEAD_SAMPLES as i64).contains(&lead) {
        if lead > 0 {
            shift_times(tree, lane, lead as u64, &moving_journal(tree, lane))?;
        }
        log(&moved_log(lane, lead as u64));
    } else {
        for path in [
            tree.words_json(lane),
            tree.words_aligned_json(lane),
            tree.turns_json(lane),
            tree.asrchunks_json(lane),
        ] {
            let _ = std::fs::remove_file(path);
        }
        log(&format!(
            "!!! [{lane}] decoded again on the recording's own clock, but it is {lead} samples off the old decode -- \
             its speech is transcribed again"
        ));
    }
    std::fs::rename(&fresh, &out).map_err(|err| format!("{}: {err}", out.display()))?;
    let _ = std::fs::remove_file(moving_journal(tree, lane));
    // Made again from the new file: the envelope by `wave_build::ensure` right after, the word list by the merge.
    let _ = std::fs::remove_file(tree.wave(lane));
    let _ = std::fs::remove_file(tree.session_word_list_json());
    Ok(())
}

pub fn moved_log(lane: &str, lead: u64) -> String {
    format!(
        ">>> [{lane}] decoded again on the recording's own clock: its sound starts {:.1} ms after the picture, so its word times move that much later",
        lead as f64 * 1000.0 / transcribe::SAMPLE_RATE as f64
    )
}

/// The lead, then each file already moved: a retry after a failure moves only the files not named.
pub fn moving_journal(tree: &Tree, lane: &str) -> PathBuf {
    tree.voice16k_wav(lane).with_file_name("voice16k.moving")
}

fn shift_times(tree: &Tree, lane: &str, lead: u64, journal: &Path) -> Result<(), String> {
    use crate::requests;
    let held = std::fs::read_to_string(journal).unwrap_or_default();
    let mut lines = held.lines();
    let mut done: Vec<String> = match lines.next() {
        Some(first) if first.trim() == lead.to_string() => {
            lines.map(|line| line.trim().to_string()).collect()
        }
        _ => {
            std::fs::write(journal, format!("{lead}\n"))
                .map_err(|err| format!("{}: {err}", journal.display()))?;
            Vec::new()
        }
    };
    let mut step =
        |name: &str, shift: &mut dyn FnMut() -> Result<(), String>| -> Result<(), String> {
            if done.iter().any(|held| held == name) {
                return Ok(());
            }
            shift()?;
            done.push(name.to_string());
            let mut text = format!("{lead}\n");
            for held in &done {
                text.push_str(held);
                text.push('\n');
            }
            std::fs::write(journal, text).map_err(|err| format!("{}: {err}", journal.display()))
        };
    let later = |w: &mut requests::Word| {
        w.start_sample += lead;
        w.end_sample += lead;
    };
    step("words", &mut || {
        if let Some(mut doc) = requests::read_words(tree, lane)? {
            doc.words.iter_mut().for_each(later);
            requests::write_words(tree, lane, &doc)?;
        }
        Ok(())
    })?;
    step("aligned", &mut || {
        if let Some(mut doc) = requests::read_aligned(tree, lane)? {
            doc.words.iter_mut().for_each(later);
            requests::write_aligned(tree, lane, &doc)?;
        }
        Ok(())
    })?;
    step("turns", &mut || {
        if tree.turns_json(lane).exists() {
            let mut turns = requests::read_turns(tree, lane)?;
            for turn in &mut turns {
                turn.start_sample += lead;
                turn.end_sample += lead;
            }
            requests::write_turns(tree, lane, &turns)?;
        }
        Ok(())
    })?;
    let seconds = lead as f64 / transcribe::SAMPLE_RATE as f64;
    step("chunks", &mut || {
        if tree.asrchunks_json(lane).exists() {
            let mut chunks = requests::read_chunks(tree, lane)?;
            for chunk in &mut chunks {
                // The first piece still starts at the file's first sample: the lead is silence, and it belongs to it.
                if chunk.s > 0.0 {
                    chunk.s += seconds;
                }
                chunk.e += seconds;
            }
            requests::write_chunks(tree, lane, &chunks)?;
        }
        Ok(())
    })?;
    step("fixed", &mut || {
        let fixed = tree.transcript_fixed_tsv(lane);
        if fixed.exists() {
            let mut lines = crate::textfmt::read_lines(&fixed)?;
            for line in &mut lines {
                line.start += seconds;
                line.end += seconds;
            }
            crate::textfmt::write_lines(&lines, &fixed)?;
        }
        Ok(())
    })
}
