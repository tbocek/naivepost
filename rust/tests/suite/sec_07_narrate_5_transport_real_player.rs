//! §07-narrate preview transport through its real buttons and the built-in player, asserted on the page and on
//! the media (F4.5 S1/S4/S6). Needs GStreamer with `playbin` and `gtk4paintablesink`.

use std::process::Command;
use std::time::Duration;

use crate::common;

/// The default `gst-play-1.0` plays from the second asked (still sounding a moment later), ffplay gets its flags.
#[test]
fn sec_07_narrate_5_the_voice_player_is_spoken_to_in_its_own_flags() {
    let root = common::temp_dir_created("voice-player-flags");
    let wav = root.join("tone.wav");
    let made = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=4",
        ])
        .arg(&wav)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the tone was written");
    let gst = naivepost::narrate_preview_leg::audio_argv(
        "gst-play-1.0",
        &wav.to_string_lossy(),
        1.0,
        Some(3.0),
        0.5,
    );
    let mut child = Command::new("gst-play-1.0")
        .args(&gst)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("gst-play-1.0 starts");
    std::thread::sleep(Duration::from_millis(800));
    let still = child.try_wait().expect("try_wait").is_none();
    let _ = child.kill();
    let out = child.wait_with_output().expect("reaped");
    assert!(
        still,
        "gst-play-1.0 plays the file with {gst:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let ff = naivepost::narrate_preview_leg::audio_argv(
        "/usr/bin/ffplay",
        "tone.wav",
        1.0,
        Some(3.0),
        0.5,
    );
    assert_eq!(
        ff,
        [
            "-nodisp",
            "-autoexit",
            "-loglevel",
            "quiet",
            "-volume",
            "50",
            "-ss",
            "1.000",
            "-t",
            "2.000",
            "-i",
            "tone.wav"
        ],
        "ffplay gets ffplay's flags"
    );
}
