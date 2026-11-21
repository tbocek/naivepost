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
