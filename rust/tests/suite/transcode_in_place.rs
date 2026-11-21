//! 08 F5.7 ↻ Transcode: the video is encoded again onto itself. ffmpeg refuses to write onto its own input, so
//! the encode goes to a sibling that replaces the video only when it succeeded.

use naivepost::produce_presses::{self as presses, Legs};
use naivepost::produce_runs as runs;
use std::path::Path;

fn legs(encode: presses::RunArgv) -> Legs {
    Legs {
        has_cut: Box::new(|| true),
        has_video: Box::new(|| true),
        has_picture: Box::new(|| true),
        rendering: Box::new(|| false),
        words_of: Box::new(|_| Vec::new()),
        instruction: Box::new(String::new),
        print: Box::new(|_, _| Ok(())),
        encode,
        copy: Box::new(|_| Ok(())),
        jpeg_sizes: Box::new(|_| vec![1]),
        was_stopped: Box::new(|| false),
        clear_own: Box::new(|| Ok(())),
        count_prints: false,
    }
}

/// The argv's output: the last argument, as ffmpeg reads it.
fn output(args: &[String]) -> String {
    args.last().cloned().unwrap_or_default()
}

fn video_in(tag: &str) -> String {
    let dir = crate::common::temp_dir_created(tag);
    let video = dir.join("final.mp4");
    std::fs::write(&video, b"old").unwrap();
    video.display().to_string()
}

#[test]
fn the_scratch_keeps_the_container() {
    assert_eq!(
        runs::transcode_scratch("produce/final.mp4"),
        "produce/final.transcoding.mp4"
    );
    assert_eq!(
        runs::transcode_scratch("produce/final.webm"),
        "produce/final.transcoding.webm"
    );
}

#[test]
fn an_encode_onto_itself_replaces_the_video_once_it_succeeds() {
    let video = video_in("transcode-ok");
    let seen = video.clone();
    let legs = legs(Box::new(move |args| {
        let to = output(args);
        assert_ne!(
            to, seen,
            "ffmpeg is never asked to write onto its own input"
        );
        assert!(args.iter().any(|arg| arg == &seen), "it reads the video");
        std::fs::write(&to, b"new").map_err(|why| why.to_string())
    }));
    let out = presses::press_transcode(&video, &video, &Default::default(), &legs, |_| {});
    assert_eq!(out.error, None, "{out:?}");
    assert_eq!(out.status, runs::transcode_finished(&video));
    assert_eq!(std::fs::read(&video).unwrap(), b"new");
    assert!(
        !Path::new(&runs::transcode_scratch(&video)).exists(),
        "no scratch left behind"
    );
}

#[test]
fn a_failed_encode_leaves_the_video_as_it_was() {
    let video = video_in("transcode-fails");
    let legs = legs(Box::new(|args| {
        std::fs::write(output(args), b"half").unwrap();
        Err("ffmpeg exited 1".to_string())
    }));
    let out = presses::press_transcode(&video, &video, &Default::default(), &legs, |_| {});
    assert!(out.error.is_some());
    assert_eq!(std::fs::read(&video).unwrap(), b"old");
    assert!(
        !Path::new(&runs::transcode_scratch(&video)).exists(),
        "the half-written scratch is removed"
    );
}

/// ↻ with no video on disk is refused before ffmpeg is asked (first rewrite: ffmpeg ran on a missing file and the
/// press said the transcode failed).
#[test]
fn a_press_with_no_video_is_refused() {
    let dir = crate::common::temp_dir_created("transcode-none");
    let video = dir.join("final.mp4").display().to_string();
    let asked = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = asked.clone();
    let legs = legs(Box::new(move |_| {
        seen.set(true);
        Ok(())
    }));
    let out = presses::press_transcode(&video, &video, &Default::default(), &legs, |_| {});
    assert_eq!(out.status, runs::TRANSCODE_NO_VIDEO);
    assert!(!asked.get(), "ffmpeg was never asked");
}

/// ↻ keeps every track: two subtitle languages in, two out, with their tags (first rewrite: ffmpeg's default pick
/// kept the first subtitle stream only). Runs the real ffmpeg on a one-second file.
#[test]
fn a_transcode_keeps_every_subtitle_track() {
    let dir = crate::common::temp_dir_created("transcode-tracks");
    let srt = |name: &str, text: &str| {
        let path = dir.join(name);
        std::fs::write(&path, format!("1\n00:00:00,000 --> 00:00:00,800\n{text}\n")).unwrap();
        path.display().to_string()
    };
    let (en, de) = (srt("en.srt", "hello"), srt("de.srt", "hallo"));
    let source = dir.join("final.mp4").display().to_string();
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=64x36:d=1",
        ])
        .args(["-f", "lavfi", "-t", "1", "-i", "anullsrc=r=48000:cl=stereo"])
        .args(["-i", &en, "-i", &de])
        .args(["-map", "0:v", "-map", "1:a", "-map", "2:s", "-map", "3:s"])
        .args(["-c:v", "libx264", "-c:a", "aac", "-c:s", "mov_text"])
        .args([
            "-metadata:s:s:0",
            "language=eng",
            "-metadata:s:s:1",
            "language=deu",
        ])
        .arg(&source)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the two-track video was made");
    let out = dir.join("again.mp4").display().to_string();
    let args = runs::transcode_args(&source, &out, &Default::default());
    let ran = std::process::Command::new(&args[0])
        .args(&args[1..])
        .stderr(std::process::Stdio::null())
        .status()
        .expect("ffmpeg runs");
    assert!(ran.success(), "the transcode ran: {args:?}");
    let probe = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "s",
            "-show_entries",
            "stream_tags=language",
        ])
        .args(["-of", "csv=p=0", &out])
        .output()
        .expect("ffprobe runs");
    let langs = String::from_utf8_lossy(&probe.stdout).to_string();
    let found: Vec<&str> = langs
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    assert_eq!(
        found,
        vec!["eng", "deu"],
        "both subtitle tracks, in order, tagged: {langs:?}"
    );
}
