//! F2.1 — Play the recording (▶): one press switches back from a cut preview, pauses, or starts at the red line;
//! the rules in [`naivepost::preview`] need no window, player or recording.

use naivepost::preview::{self as preview, Player, Press};
use naivepost::run::Transport;

#[test]
fn f2_1_s1_pressing_play_while_the_cut_is_previewed_switches_back_to_the_recording() {
    let runs = [(0.0, 60.0)];

    let mut player = Player {
        cut_only: true,
        playhead: Some(30.0),
        ..Default::default()
    };
    // Paused, the switch also starts the recording from the line, in one press.
    assert_eq!(
        preview::press_recording(&mut player, &runs),
        Press::SwitchedToRecording {
            kept_playing: false,
            started: Some(30.0)
        }
    );
    assert!(!player.cut_only, "the preview is the recording now");
    assert!(
        player.transport.playing,
        "and it plays, from the line, in the same press"
    );
    assert_eq!(
        preview::RECORDING_STATUS,
        "preview is the recording again \u{2014} everything plays, cuts and all"
    );

    // A review previews the cut too.
    let mut reviewing = Player {
        reviewing: true,
        playhead: Some(30.0),
        ..Default::default()
    };
    assert_eq!(
        preview::press_recording(&mut reviewing, &runs),
        Press::SwitchedToRecording {
            kept_playing: false,
            started: Some(30.0)
        }
    );
    assert!(!reviewing.reviewing);

    let mut running = Player {
        cut_only: true,
        reviewing: false,
        transport: Transport {
            playing: true,
            started: true,
        },
        playhead: Some(30.0),
        volume: None,
        footage_muted: false,
    };
    assert_eq!(
        preview::press_recording(&mut running, &runs),
        Press::SwitchedToRecording {
            kept_playing: true,
            started: None
        }
    );
    assert!(running.transport.playing, "the switch carries on playing");
    assert!(!running.cut_only);

    assert_eq!(running.playhead, Some(30.0));
}

#[test]
fn f2_1_s2_the_button_toggles_and_plays_from_the_red_line() {
    let runs = [(0.0, 60.0)];
    let mut player = Player {
        playhead: Some(12.5),
        ..Default::default()
    };

    assert_eq!(
        preview::press_recording(&mut player, &runs),
        Press::Playing { from: 12.5 }
    );
    assert!(player.transport.playing && player.transport.started);

    // `started` stays: the preview is the run bar's business until ⏹.
    assert_eq!(preview::press_recording(&mut player, &runs), Press::Paused);
    assert!(!player.transport.playing);
    assert!(player.transport.started);
    assert!(
        player.transport.cued(),
        "a paused preview still has something to resume"
    );

    assert_eq!(
        preview::press_recording(&mut player, &runs),
        Press::Playing { from: 12.5 }
    );

    // No red line yet: the first thing filmed is where the recording starts.
    let mut fresh = Player::default();
    assert_eq!(
        preview::press_recording(&mut fresh, &[(5.0, 60.0)]),
        Press::Playing { from: 5.0 }
    );
    assert_eq!(fresh.playhead, Some(5.0));

    let mut empty = Player::default();
    assert_eq!(preview::press_recording(&mut empty, &[]), Press::NoFootage);
    assert!(!empty.transport.playing);
    assert_eq!(empty.playhead, None, "no line was invented to play from");
}

#[test]
fn f2_1_s4_running_into_a_fold_opens_it_and_says_so() {
    let playing = |at: f64| Player {
        transport: Transport {
            playing: true,
            started: true,
        },
        playhead: Some(at),
        ..Default::default()
    };

    let mut folds = vec![[20.0, 30.0]];
    assert_eq!(
        preview::walk_fold(&playing(22.0), &mut folds),
        Some("unfolded 00:20 \u{2014} \u{25b6} ran into it".to_string())
    );
    assert!(folds.is_empty(), "the fold is gone, not merely skipped");

    let mut folds = vec![[20.0, 30.0]];
    assert_eq!(preview::walk_fold(&playing(10.0), &mut folds), None);
    assert_eq!(folds, vec![[20.0, 30.0]]);

    let mut folds = vec![[20.0, 30.0]];
    let paused = Player {
        playhead: Some(22.0),
        ..Default::default()
    };
    assert_eq!(preview::walk_fold(&paused, &mut folds), None);
    assert_eq!(folds, vec![[20.0, 30.0]]);

    // §B: "▶✂ never enters one" — a fold is the person's own choice of what not to look at.
    let mut folds = vec![[20.0, 30.0]];
    let cut_preview = Player {
        cut_only: true,
        playhead: Some(22.0),
        ..playing(22.0)
    };
    assert_eq!(preview::walk_fold(&cut_preview, &mut folds), None);
    assert_eq!(folds, vec![[20.0, 30.0]]);

    let mut folds = vec![[20.0, 30.0]];
    assert_eq!(preview::walk_fold(&Player::default(), &mut folds), None);
    assert_eq!(folds.len(), 1);
}

#[test]
fn f2_1_s5_at_a_recordings_end_the_line_walks_on() {
    // §D's order: "another camera rolling at this second, else the next recording start".
    let gap = [(0.0, 60.0), (65.0, 90.0)];
    assert_eq!(
        preview::walk_on(&gap, 60.0),
        Some(65.0),
        "the next recording's start"
    );

    // Two cameras: where one stops the other is still rolling, so the line stays and the player re-cues.
    let two_cameras = [(0.0, 60.0), (0.0, 45.0)];
    assert_eq!(preview::walk_on(&two_cameras, 30.0), Some(30.0));

    // Past the last recording §D's gap rule pauses, which is F2.2's.
    let one = [(0.0, 60.0)];
    assert_eq!(preview::walk_on(&one, 60.0), None);
    assert_eq!(preview::walk_on(&[], 0.0), None);

    assert_eq!(preview::walk_on(&gap, 30.0), Some(30.0));
}
