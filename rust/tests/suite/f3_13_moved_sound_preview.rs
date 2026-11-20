//! F3.13 in the preview: a shifted camera's sound is MOVED, played by a second, sound-only pipeline of the same file
//! from picture − delay, on the picture pipeline's clock. The first build set playbin's `av-offset`, which can only
//! delay a stream from the seek point on: after every seek and at every scene a sound moved later started with
//! seconds of silence, because the sound from before the seek point was never decoded.
//!
//! Read from both real pipelines (a playbin over a real clip): after ▶ and after a seek both play and the sound
//! pipeline stands at the picture's second less the delay; a pause holds both; a resume plays both in step again;
//! where no shift covers the second there is no second pipeline and the picture's own sound is heard again.
//! Needs GStreamer with `playbin` and `gtk4paintablesink` (the dev container installs both).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use adw::prelude::*;
use naivepost::play_shift;
use naivepost::ui;

use crate::common;

const A: &str = "2026-10-18 19-21-52";

fn project(root: &Path) -> PathBuf {
    let dir = root.join("shift.naivepost");
    std::fs::create_dir_all(dir.join("sources")).unwrap();
    let made = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=160x90:rate=25:duration=24",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=24",
            "-shortest",
        ])
        .arg(dir.join("sources").join(format!("{A}.mkv")))
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the test clip was written");
    std::fs::write(
        dir.join("naivepost.json"),
        format!(
            r#"{{"sources": [{{"path": "project:sources/{A}.mkv", "footage": true, "narrator": 0, "sepvoice": false, "tracks": []}}]}}"#
        ),
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("cut")).unwrap();
    // Two scenes of the one camera; a +2 s shift on the rest of the first scene, from 4 s to its end at 12 s.
    std::fs::write(
        dir.join("cut/cut.json"),
        r#"{"segs": [{"s": 0.0, "e": 12.0}, {"s": 12.0, "e": 24.0}],
            "fx": [{"kind": "audioshift", "t": 4.0, "dur": 1.0, "delay": 2.0, "reach": "rest"}]}"#,
    )
    .unwrap();
    std::fs::write(dir.join("cut/line.json"), r#"{"t": 6.0}"#).unwrap();
    dir
}

fn wait_for(mut done: impl FnMut() -> bool, limit: Duration) -> bool {
    let started = Instant::now();
    while started.elapsed() < limit {
        if done() {
            return true;
        }
        common::settle();
        std::thread::sleep(Duration::from_millis(20));
    }
    done()
}

fn playing(state: Option<(gstreamer::State, gstreamer::State)>) -> bool {
    state.is_some_and(|(current, pending)| {
        current == gstreamer::State::Playing && pending == gstreamer::State::VoidPending
    })
}

/// The picture's file second and the moved sound's, read as close together as two queries can be.
fn both() -> (Option<f64>, Option<f64>) {
    let picture = naivepost::play_built_in::position();
    let sound = play_shift::sound_position_for_test();
    (picture, sound)
}

/// Wait until both pipelines play and the sound stands `delay` behind the picture (within 0.15 s), held there for
/// several reads in a row; fail with what they DO say.
fn in_step(delay: f64, what: &str) {
    let mut seen = Vec::new();
    let mut good = 0;
    let ok = wait_for(
        || {
            let pair = both();
            let state = play_shift::sound_state_for_test();
            seen.push((pair, state));
            let fine = naivepost::play_built_in::playing()
                && playing(state)
                && matches!(pair, (Some(p), Some(s)) if p > 0.3 && ((p - delay) - s).abs() < 0.15);
            good = if fine { good + 1 } else { 0 };
            good >= 5
        },
        Duration::from_secs(8),
    );
    let tail: Vec<_> = seen.iter().rev().take(6).collect();
    assert!(
        ok,
        "{what}: the sound pipeline never played {delay} s behind the picture: {tail:?}"
    );
}

#[test]
fn f3_13_the_moved_sound_plays_from_a_second_pipeline_in_step_with_the_picture() {
    common::pin_private_cwd();
    let root = common::temp_dir("moved-sound");
    let dir = project(&root);
    common::one_app_round(move |app| {
        let loaded = naivepost::project::load(&dir).expect("the project loads");
        let window = ui::window::build_window_at(app, &loaded, "Cut", &dir);
        window.present();
        common::settle();
        assert!(
            naivepost::play_built_in::available(),
            "the built-in player plays here"
        );

        // ▶ at 6 s, inside the shift (4–12 s): the sound is the file's 4 s, from the first moment on.
        assert!(
            ui::cut_record_play::play_in_preview(&window, 6.0, true),
            "▶ plays"
        );
        in_step(2.0, "after ▶ at 6 s");
        // 2026-11-20: the shift moves the PICTURE (the default): the player reads the file 2 s ahead of the session
        // clock, and the moved sound (picture − 2 s) is the session's own second — no jump at a cut to this camera.
        let ahead = || {
            let picture = naivepost::play_built_in::position()?;
            let session = ui::cut_record_play::video_second()?;
            Some(picture - session)
        };
        let led = wait_for(
            || ahead().is_some_and(|a| (a - 2.0).abs() < 0.15),
            Duration::from_secs(4),
        );
        assert!(
            led,
            "the picture reads 2 s ahead of the session second: {:?}",
            ahead()
        );
        let sound_on_clock = play_shift::sound_position_for_test()
            .zip(ui::cut_record_play::video_second())
            .is_some_and(|(sound, session)| (sound - session).abs() < 0.2);
        assert!(
            sound_on_clock,
            "the sound plays the session's own second: sound {:?}, session {:?}",
            play_shift::sound_position_for_test(),
            ui::cut_record_play::video_second()
        );
        assert_eq!(
            play_shift::picture_muted_for_test(),
            Some(true),
            "the picture's own sound is silenced"
        );
        // Silenced in the app's own filter, never with playbin's `mute`: that one reaches the sound server, which
        // remembers it for the app, and the moved sound's own pipeline then came up muted (silent on 10-interview).
        assert!(
            !play_shift::any_mute_for_test(),
            "no pipeline is muted with `mute` while the moved sound plays"
        );
        assert!(naivepost::play_built_in::picture_quiet());
        assert!(play_shift::sound_file_for_test().is_some_and(|f| f.ends_with(&format!("{A}.mkv"))));
        assert_eq!(
            play_shift::sound_volume_for_test(),
            naivepost::play_built_in::volume_for_test(),
            "the moved sound plays at the picture's volume"
        );

        // A seek to 9 s: both land and play in step again, no gap of the delay's length.
        assert!(
            ui::cut_record_play::play_in_preview(&window, 9.0, true),
            "the seek plays"
        );
        in_step(2.0, "after a seek to 9 s");

        // ⏸ holds both.
        naivepost::play_back::halt();
        let paused = wait_for(
            || {
                !naivepost::play_built_in::playing()
                    && play_shift::sound_state_for_test()
                        .is_some_and(|(current, _)| current == gstreamer::State::Paused)
            },
            Duration::from_secs(4),
        );
        assert!(
            paused,
            "a pause holds the sound too: {:?}",
            play_shift::sound_state_for_test()
        );
        // ▶ on: both play in step from where they were held.
        assert!(naivepost::play_built_in::resume(), "resumed");
        in_step(2.0, "after a resume");

        // A sound moved earlier: the sound pipeline stands ahead of the picture.
        play_shift::set_sound_shift(-1.5);
        in_step(-1.5, "with −1.5 s");

        // At 14 s no shift covers the second: no second pipeline, the picture's own sound back.
        assert!(
            ui::cut_record_play::play_in_preview(&window, 14.0, true),
            "plays at 14 s"
        );
        let back = wait_for(
            || {
                play_shift::sound_state_for_test().is_none()
                    && play_shift::picture_muted_for_test() == Some(false)
            },
            Duration::from_secs(4),
        );
        assert!(
            back,
            "outside the shift the moved sound is gone and the picture's own is heard"
        );
        assert!(
            !naivepost::play_built_in::picture_quiet(),
            "the picture's own sound is back"
        );
        // The other choice: a shift that moves the SOUND leaves the picture on the session clock and plays the sound
        // 2 s behind it, as the first build did.
        let mut sound_moves =
            naivepost::cut::load(&naivepost::layout::Tree::new(&dir).expect("tree")).expect("cut");
        sound_moves.fx[0].moves = naivepost::fx_audio_shift::MOVES_SOUND.into();
        ui::seed_review_cut(&sound_moves);
        assert!(
            ui::cut_record_play::play_in_preview(&window, 6.0, true),
            "plays at 6 s"
        );
        in_step(2.0, "the sound moved");
        let level = wait_for(
            || ahead().is_some_and(|a| a.abs() < 0.15),
            Duration::from_secs(4),
        );
        assert!(level, "the picture on the session clock: {:?}", ahead());
        naivepost::play_back::halt();
        naivepost::play_built_in::stop();
        common::settle();
        assert!(
            play_shift::sound_state_for_test().is_none(),
            "stop lets the sound pipeline go"
        );
    });
}
