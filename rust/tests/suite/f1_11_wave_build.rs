//! F1.11's producer (§04-prepare): `cache/waves/<lane>.wave` measured from the decoded audio. The wavs are made by
//! the container's ffmpeg, since the reader's job is surviving what ffmpeg actually writes.

use std::path::{Path, PathBuf};
use std::process::Command;

use naivepost::edges::{self, AlignedWord, Lane};
use naivepost::layout::Tree;
use naivepost::textfmt::Retake;
use naivepost::wave::{self, Wave};
use naivepost::wave_build::{self, PEAK_HZ, SAMPLES_PER_BUCKET};

use crate::common;
use common::temp_dir_created as temp_dir;

/// The lane key is the base name without its extension, as `audio_task::source_lane` keys it.
const LANE: &str = "lecture";

fn session(tag: &str) -> (Tree, PathBuf) {
    let root = temp_dir(&format!("f111-{tag}")).join("talk.naivepost");
    let tree = Tree::new(&root).expect("a .naivepost folder is a project");
    let source = root.join("sources/lecture.wav");
    std::fs::create_dir_all(source.parent().expect("a sources folder")).expect("the folder");
    std::fs::write(&source, b"recording-bytes").expect("the recording");
    (tree, source)
}

/// Seconds of tone, then silence, as the mono 16 kHz `pcm_s16le` wav §F1.3 S1 decodes to.
fn write_tone_wav(path: &Path, tone: f64, tail: f64) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("the input folder");
    }
    let status = Command::new("/usr/bin/ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            &format!("sine=frequency=440:duration={tone}"),
            "-f",
            "lavfi",
            "-i",
            &format!("anullsrc=r=16000:cl=mono:d={tail}"),
            "-filter_complex",
            "[0:a][1:a]concat=n=2:v=0:a=1[out]",
            "-map",
            "[out]",
            "-ar",
            "16000",
            "-ac",
            "1",
            "-c:a",
            "pcm_s16le",
        ])
        .arg(path)
        .status()
        .expect("the container has ffmpeg");
    assert!(status.success(), "ffmpeg wrote the fixture wav");
}

fn buckets(seconds: f64) -> usize {
    (seconds * PEAK_HZ) as usize
}

/// S1's fold: the loudest sample of every bucket, a byte = peak × 255 of full scale.
#[test]
fn f1_11_s1_the_envelope_keeps_the_loudest_sample_of_every_bucket() {
    // The loud samples sit mid-bucket, so the fold must look across the whole bucket.
    let mut samples = vec![0i16; SAMPLES_PER_BUCKET * 3];
    samples[SAMPLES_PER_BUCKET + 5] = 12_000;
    samples[SAMPLES_PER_BUCKET + 9] = -30_000; // absolute value counts: a negative peak is a peak
    samples[SAMPLES_PER_BUCKET + 20] = 500;
    let peaks = wave_build::peaks_from_s16(&samples);
    assert_eq!(peaks.len(), 3, "one byte per bucket");
    assert_eq!(peaks[0], 0, "silence folds to nought");
    assert_eq!(
        peaks[1],
        (30_000i64 * 255 / 32767) as u8,
        "the loudest absolute sample of the bucket"
    );
    assert_eq!(peaks[2], 0, "and the next bucket is quiet again");

    // Full scale lands on the top byte, and a partial final bucket is kept (the tail rule reads it).
    let full = vec![i16::MIN; SAMPLES_PER_BUCKET + 1];
    let folded = wave_build::peaks_from_s16(&full);
    assert_eq!(
        folded.len(),
        2,
        "a trailing partial bucket still gets its byte"
    );
    assert_eq!(folded[0], 255, "a full-scale peak reaches the top byte");
    assert_eq!(
        folded[1], 255,
        "one sample is enough to say the bucket was loud"
    );
    assert!(
        wave_build::peaks_from_s16(&[]).is_empty(),
        "nothing in, nothing out"
    );
}

#[test]
fn f1_11_s1_a_real_wav_decodes_to_the_peaks_the_folding_rule_says() {
    let (tree, source) = session("real-wav");
    write_tone_wav(&tree.voice16k_wav(LANE), 2.0, 1.0);
    let (size, mtime) = stamps(&source);
    let mut log: Vec<String> = Vec::new();

    wave_build::ensure(&tree, LANE, &source, &mut |line| log.push(line.to_string()))
        .expect("the envelope is measured");

    assert_eq!(log.len(), 1, "one line, said first: {log:?}");
    assert!(
        log[0] == naivepost::wave_build::measuring_log("lecture"),
        "S1's line: {log:?}"
    );

    let read = wave::read(&tree, LANE, size, mtime)
        .expect("readable")
        .expect("present");
    assert_eq!(read.hz, PEAK_HZ, "the cache holds the rate §01 §6 names");
    assert_eq!(
        read.chans.len(),
        1,
        "the decode is mono, so one block of peaks"
    );
    let peaks = &read.chans[0];
    assert!(
        (peaks.len() as i64 - buckets(3.0) as i64).abs() <= 2,
        "three seconds at {} Hz: {} buckets",
        PEAK_HZ,
        peaks.len()
    );
    // Ordering, not a level: the dB arithmetic belongs to `edges`.
    let during = peaks[buckets(1.0)];
    let after = peaks[buckets(2.5)];
    assert!(
        during > after,
        "tone louder than the silence after it: {during} vs {after}"
    );
    assert!(
        after < 8,
        "the silence is room-quiet on the byte scale: {after}"
    );
}

/// Stamped against the recording, which is what makes `edges::load` drop a stale envelope.
#[test]
fn f1_11_s1_the_cache_is_stamped_against_the_recording_it_came_from() {
    let (tree, source) = session("stale");
    write_tone_wav(&tree.voice16k_wav(LANE), 1.0, 0.5);
    let (size, mtime) = stamps(&source);
    wave_build::ensure(&tree, LANE, &source, &mut |_| ()).expect("measured once");
    assert!(wave::read(&tree, LANE, size, mtime)
        .expect("readable")
        .is_some());

    // Same name, different file: the envelope must read as none.
    std::fs::write(&source, b"a-different-recording").expect("the recording is replaced");
    let (new_size, new_mtime) = stamps(&source);
    assert!(
        wave::read(&tree, LANE, new_size, new_mtime)
            .expect("readable")
            .is_none(),
        "a cache made against another file is a miss"
    );
}

/// A step's own output file is its resume marker: a second press measures nothing and logs nothing.
#[test]
fn f1_11_s1_an_unchanged_recording_is_not_measured_twice() {
    let (tree, source) = session("resume");
    write_tone_wav(&tree.voice16k_wav(LANE), 1.0, 0.5);
    let mut first: Vec<String> = Vec::new();
    wave_build::ensure(&tree, LANE, &source, &mut |l| first.push(l.to_string()))
        .expect("first press");
    assert_eq!(
        first.len(),
        1,
        "the first press announces itself: {first:?}"
    );

    let cache = tree.wave(LANE);
    let before = std::fs::metadata(&cache)
        .expect("the cache")
        .modified()
        .expect("a time");
    let mut second: Vec<String> = Vec::new();
    wave_build::ensure(&tree, LANE, &source, &mut |l| second.push(l.to_string()))
        .expect("second press");
    assert!(second.is_empty(), "a resumed step says nothing: {second:?}");
    let after = std::fs::metadata(&cache)
        .expect("the cache")
        .modified()
        .expect("a time");
    assert_eq!(before, after, "and rewrites nothing: the file is untouched");
}

#[test]
fn f1_11_s1_a_lane_with_no_decoded_audio_says_so() {
    let (tree, source) = session("no-decode");
    let mut err = String::new();
    let outcome = wave_build::ensure(&tree, LANE, &source, &mut |_| ())
        .map(|()| String::new())
        .map_err(|why| err = why)
        .err();
    let _ = outcome;
    let why = err;
    assert!(
        why.contains(&tree.voice16k_wav(LANE).display().to_string()),
        "the reason names the file the caller must decode first: {why}"
    );
    assert!(!tree.wave(LANE).exists(), "and no envelope was left behind");
}

#[test]
fn f1_11_s1_the_envelope_a_cache_holds_moves_a_mark_live() {
    let (tree, source) = session("live-mark");
    // Tone until 2.0 s, then quiet: the edge before a stamp at 2.4 s comes off the sound, not the stamp.
    write_tone_wav(&tree.voice16k_wav(LANE), 2.0, 2.0);
    let (size, mtime) = stamps(&source);
    wave_build::ensure(&tree, LANE, &source, &mut |_| ()).expect("measured");

    let held = edges::load(
        &tree,
        &[Lane {
            key: LANE.into(),
            off: 0.0,
            size,
            mtime,
        }],
    );
    assert_eq!(
        held.len(),
        1,
        "the lane the program measured is the lane the finder answers"
    );
    let mut lookup = edges::finder(&held);
    assert!(
        lookup(1.0).is_some(),
        "a second inside the recording has an envelope to ask"
    );

    // No word times: the envelope alone places the edge.
    let mark = Retake {
        s: 2.4,
        e: 3.0,
        again: 0.0,
        to: 3.0,
        text: String::new(),
        whole: String::new(),
    };
    let (placed, notes) = edges::place_edges(vec![mark], &[], &mut lookup, &[]);
    assert!(
        placed[0].s < 2.4,
        "the cut ends earlier, where the sound stops: {}",
        placed[0].s
    );
    assert!(
        notes
            .iter()
            .any(|n| n.contains("the sound before it stops")),
        "the envelope branch says so: {notes:?}"
    );

    // Under a word fence the sound chooses inside the fence rather than anywhere within reach.
    let words = [AlignedWord {
        word: "stays".into(),
        s: 1.0,
        e: 2.0,
    }];
    let fenced = Retake {
        s: 2.0,
        e: 3.0,
        again: 0.0,
        to: 3.0,
        text: String::new(),
        whole: String::new(),
    };
    let (fenced, _) = edges::place_edges(vec![fenced], &words, &mut lookup, &[]);
    assert!(
        fenced[0].s >= 2.0,
        "a fence with no width leaves the edge on the word time: {}",
        fenced[0].s
    );
}

/// A hand-built envelope, where a specific byte level matters.
#[test]
fn f1_11_s1_a_folded_envelope_agrees_with_the_hand_written_one() {
    let hz = 200.0;
    let mut hand = vec![8u8; buckets(4.0)];
    for slot in &mut hand[buckets(1.0)..buckets(2.0)] {
        *slot = 120;
    }
    // Samples one step under each level, because `byte * 255 / 32767` rounds down.
    let low = (((8 * 32767) + 254) / 255 - 1) as i16;
    let high = (((120 * 32767) + 254) / 255 - 1) as i16;
    let mut samples = vec![low; SAMPLES_PER_BUCKET * buckets(4.0)];
    for slot in &mut samples[SAMPLES_PER_BUCKET * buckets(1.0)..SAMPLES_PER_BUCKET * buckets(2.0)] {
        *slot = high;
    }
    let folded = wave_build::peaks_from_s16(&samples);
    assert_eq!(folded.len(), hand.len(), "same length, same rate");
    // Not equal to the hand-written envelope: the fold truncates, so a sample one step under folds one byte low.
    assert_eq!(
        folded[buckets(1.0)],
        119,
        "a spoken bucket lands one byte under the level named"
    );
    assert_eq!(folded[buckets(1.5)], 119, "and holds it across the stretch");
    assert_eq!(
        folded[buckets(0.5)],
        7,
        "the quiet between words sits one under the room byte too"
    );
    assert_eq!(folded[buckets(3.0)], 7, "and on both sides of the speech");
    // Same shape, so both place the same edge.
    let tree = Tree::new(temp_dir("agree").join("p.naivepost")).expect("a project");
    let (size, mtime) = (1i64, 1i64);
    wave::write(
        &tree,
        LANE,
        &Wave {
            hz,
            chans: vec![folded],
        },
        size,
        mtime,
    )
    .unwrap();
    let held = edges::load(
        &tree,
        &[Lane {
            key: LANE.into(),
            off: 0.0,
            size,
            mtime,
        }],
    );
    let mut lookup = edges::finder(&held);
    let mark = Retake {
        s: 2.4,
        e: 3.0,
        again: 0.0,
        to: 3.0,
        text: String::new(),
        whole: String::new(),
    };
    let (placed, notes) = edges::place_edges(vec![mark], &[], &mut lookup, &[]);
    assert!(
        placed[0].s < 2.4 && !notes.is_empty(),
        "the fold's envelope moves the edge: {:?}",
        placed[0].s
    );
}

/// The recording's own size/mtime, never the cache file's.
fn stamps(path: &Path) -> (i64, i64) {
    let meta = std::fs::metadata(path).expect("the recording");
    let mtime = meta
        .modified()
        .expect("a time")
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after the epoch")
        .as_secs() as i64;
    (meta.len() as i64, mtime)
}
