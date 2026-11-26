//! F2.3 — Review every cut (▶✂✂): the joins to hear, each one's window, where a review pressed at the red line
//! starts and what it says, all in [`naivepost::cut_review`].

use naivepost::cut::Cut;
use naivepost::cut_review::{self as cut_review, Start, Window};
use naivepost::preview::Player;

use crate::common;
use common::seg;

/// The joins are at 60 and 160, their windows [50,105] and [150,205].
fn three_clips() -> Cut {
    Cut {
        segs: vec![seg(0.0, 60.0), seg(100.0, 160.0), seg(200.0, 260.0)],
        ..Default::default()
    }
}

#[test]
fn f2_3_s1_a_cut_with_one_clip_has_nothing_to_review() {
    assert_eq!(
        cut_review::refused(&Cut::default()),
        Some("nothing to review \u{2014} a cut needs two clips to have a join between them")
    );
    let one = Cut {
        segs: vec![seg(0.0, 60.0)],
        ..Default::default()
    };
    assert_eq!(
        cut_review::refused(&one),
        Some("nothing to review \u{2014} a cut needs two clips to have a join between them")
    );

    let two = Cut {
        segs: vec![seg(0.0, 60.0), seg(100.0, 160.0)],
        ..Default::default()
    };
    assert_eq!(cut_review::refused(&two), None);

    assert_eq!(cut_review::joins(&Cut::default()), 0);
    assert_eq!(cut_review::joins(&one), 0);
    assert_eq!(cut_review::joins(&two), 1);
}

#[test]
fn f2_3_s2_a_join_is_heard_ten_seconds_before_and_five_after_clamped_to_the_clips() {
    // P.policy.reviewPadSeconds, P.policy.reviewAfterSeconds
    assert_eq!(cut_review::REVIEW_PAD_SECONDS, 10.0);
    assert_eq!(cut_review::REVIEW_AFTER_SECONDS, 5.0);

    let two = Cut {
        segs: vec![seg(0.0, 60.0), seg(100.0, 200.0)],
        ..Default::default()
    };
    assert_eq!(
        cut_review::window(&two.segs, 0),
        Window {
            from: 50.0,
            to: 105.0
        }
    );

    let short_after = Cut {
        segs: vec![seg(0.0, 60.0), seg(100.0, 104.0)],
        ..Default::default()
    };
    assert_eq!(cut_review::window(&short_after.segs, 0).to, 104.0);

    // An earlier clip shorter than the pad: what came before it was removed, not shortened.
    let short_before = Cut {
        segs: vec![seg(55.0, 60.0), seg(100.0, 200.0)],
        ..Default::default()
    };
    assert_eq!(cut_review::window(&short_before.segs, 0).from, 55.0);

    let three = three_clips();
    assert_eq!(cut_review::joins(&three), 2);
    assert_eq!(
        cut_review::window(&three.segs, 0),
        Window {
            from: 50.0,
            to: 105.0
        }
    );
    assert_eq!(
        cut_review::window(&three.segs, 1),
        Window {
            from: 150.0,
            to: 205.0
        }
    );
}

#[test]
fn f2_3_s3_the_review_starts_where_the_red_line_stands() {
    // S2: in a window → play on; between windows → the next join's run-up; past the last → the first.
    let cut = three_clips();
    assert_eq!(cut_review::start_from_line(&cut, 70.0), (0, Start::PlayOn));
    assert_eq!(
        cut_review::start_from_line(&cut, 130.0),
        (1, Start::SeekTo(150.0))
    );
    assert_eq!(
        cut_review::start_from_line(&cut, 30.0),
        (0, Start::SeekTo(50.0))
    );
    assert_eq!(
        cut_review::start_from_line(&cut, 300.0),
        (0, Start::SeekTo(50.0)),
        "past the last join: start over"
    );

    // Half-open: a window's own end is the next join's business, its own start is already being heard.
    assert_eq!(cut_review::start_from_line(&cut, 50.0), (0, Start::PlayOn));
    assert_eq!(
        cut_review::start_from_line(&cut, 105.0),
        (1, Start::SeekTo(150.0))
    );
}

#[test]
fn f2_3_s4_the_status_names_the_join_out_of_the_cut() {
    let cut = three_clips();
    assert_eq!(
        cut_review::reviewing_status(&cut, 0),
        "reviewing cut 1 of 2 \u{2014} 10 s before and 5 s after the join at 01:00"
    );
    assert_eq!(
        cut_review::reviewing_status(&cut, 1),
        "reviewing cut 2 of 2 \u{2014} 10 s before and 5 s after the join at 02:40"
    );
}

#[test]
fn f2_3_s5_the_review_waits_seeks_and_finishes() {
    let cut = three_clips();

    let mut review = cut_review::Review {
        join: 0,
        armed: true,
    };
    assert_eq!(
        cut_review::tick(&cut, &mut review, 70.0),
        cut_review::Move::Stay
    );

    let mut review = cut_review::Review {
        join: 0,
        armed: true,
    };
    assert_eq!(
        cut_review::tick(&cut, &mut review, 120.0),
        cut_review::Move::Seek
    );
    assert_eq!(review.join, 1);
    assert!(!review.armed, "join 1's window has not been heard in");

    // A seek still in the air: the player answers the old position for a tick or two, so an unarmed line waits.
    let mut waiting = cut_review::Review {
        join: 1,
        armed: false,
    };
    assert_eq!(
        cut_review::tick(&cut, &mut waiting, 155.0),
        cut_review::Move::Stay
    );
    assert_eq!(waiting.join, 1);

    let mut waiting = cut_review::Review {
        join: 1,
        armed: false,
    };
    assert_eq!(
        cut_review::tick(&cut, &mut waiting, 120.0),
        cut_review::Move::Stay
    );

    // A line found before a window it had already been inside is a hand's doing (S5).
    let mut armed = cut_review::Review {
        join: 0,
        armed: true,
    };
    assert_eq!(
        cut_review::tick(&cut, &mut armed, 30.0),
        cut_review::Move::Lost
    );
    assert_eq!(
        cut_review::LINE_MOVED,
        "the line was moved \u{2014} the cut review is over; ▶✂✂ starts it again"
    );

    let mut last = cut_review::Review {
        join: 1,
        armed: true,
    };
    assert_eq!(
        cut_review::tick(&cut, &mut last, 250.0),
        cut_review::Move::Done
    );
    assert_eq!(cut_review::reviewed_all(&cut), "reviewed all 2 cuts");

    assert_eq!(
        cut_review::start(&cut, 70.0),
        cut_review::Review {
            join: 0,
            armed: true
        }
    );
    assert_eq!(
        cut_review::start(&cut, 130.0),
        cut_review::Review {
            join: 1,
            armed: false
        }
    );
}

#[test]
fn f2_3_s6_a_join_behind_the_line_is_played_into_not_rewound() {
    // S3: "or play on into it if already behind the line": short clips are heard once, not rewound per seam.
    let cut = three_clips();

    assert_eq!(cut_review::start_from_line(&cut, 160.0), (1, Start::PlayOn));
    let mut review = cut_review::start(&cut, 160.0);
    assert_eq!(
        cut_review::tick(&cut, &mut review, 200.0),
        cut_review::Move::Stay
    );

    // Windows [20,45] and [60,85]: a line at 65 is already inside the second one.
    let tight = Cut {
        segs: vec![seg(0.0, 30.0), seg(40.0, 70.0), seg(80.0, 120.0)],
        ..Default::default()
    };
    assert_eq!(
        cut_review::start_from_line(&tight, 65.0),
        (1, Start::PlayOn)
    );
    let mut review = cut_review::Review {
        join: 0,
        armed: true,
    };
    assert_eq!(
        cut_review::tick(&tight, &mut review, 65.0),
        cut_review::Move::Stay
    );
    assert_eq!(review.join, 1);
}

#[test]
fn f2_3_s7_pressing_the_review_button_starts_refuses_and_ends() {
    let two = Cut {
        segs: vec![seg(0.0, 60.0), seg(100.0, 160.0)],
        ..Default::default()
    };

    let mut player = Player {
        playhead: Some(30.0),
        ..Default::default()
    };
    let started = cut_review::pressed(&mut player, &two);
    match &started {
        cut_review::Pressed::Started {
            join,
            seek_to,
            status,
        } => {
            assert_eq!(*join, 0);
            assert_eq!(*seek_to, Some(50.0), "the line was short of the run-up");
            assert_eq!(*status, cut_review::reviewing_status(&two, 0));
        }
        other => panic!("a two-clip cut starts a review, not {other:?}"),
    }
    assert!(player.reviewing && player.cut_only);
    assert!(player.transport.playing && player.transport.started);
    assert_eq!(player.playhead, Some(50.0));

    let one = Cut {
        segs: vec![seg(0.0, 60.0)],
        ..Default::default()
    };
    let mut idle = Player {
        playhead: Some(10.0),
        ..Default::default()
    };
    assert_eq!(
        cut_review::pressed(&mut idle, &one),
        cut_review::Pressed::Refused(
            "nothing to review \u{2014} a cut needs two clips to have a join between them"
        )
    );
    assert!(!idle.reviewing && !idle.cut_only && !idle.transport.playing);

    // Pressed while running: pause, and the review is over; resuming from here is ▶✂'s.
    let mut running = Player {
        reviewing: true,
        cut_only: true,
        transport: naivepost::run::Transport {
            playing: true,
            started: true,
        },
        playhead: Some(70.0),
        volume: None,
        footage_muted: false,
    };
    assert_eq!(
        cut_review::pressed(&mut running, &two),
        cut_review::Pressed::PausedAndEnded {
            status: "pause the cut review"
        }
    );
    assert!(!running.reviewing);
    assert!(!running.transport.playing);
    assert!(
        running.cut_only,
        "the preview stays the cut's; ▶✂ picks it up from here"
    );
}

#[test]
fn f2_3_s8_the_other_two_buttons_switch_over_without_stopping() {
    // Each wears ⏸ only while its own thing runs; pressing another switches the preview without stopping.
    let mut player = Player {
        reviewing: true,
        cut_only: true,
        transport: naivepost::run::Transport {
            playing: true,
            started: true,
        },
        playhead: Some(70.0),
        volume: None,
        footage_muted: false,
    };

    assert!(cut_review::switch_over(&mut player));
    assert!(!player.reviewing);
    assert!(
        player.transport.playing,
        "switching over does not stop anything"
    );
    assert!(player.cut_only, "and it stays on the cut");

    assert!(!cut_review::switch_over(&mut player));

    // ▶ during a review switches to the recording and carries on playing (F2.1's S1), its own doing.
    let mut player = Player {
        reviewing: true,
        cut_only: true,
        transport: naivepost::run::Transport {
            playing: true,
            started: true,
        },
        playhead: Some(70.0),
        volume: None,
        footage_muted: false,
    };
    assert_eq!(
        naivepost::preview::press_recording(&mut player, &[(0.0, 260.0)]),
        naivepost::preview::Press::SwitchedToRecording {
            kept_playing: true,
            started: None
        }
    );
    assert!(!player.reviewing && !player.cut_only && player.transport.playing);
}

// `naivepost::ui::cut_review_play::step`, the core the program's timer calls, given explicit lines: no clock.

/// S3: once the seconds after a join have played, the review seeks to the next join's run-up and says so.
#[test]
fn f2_3_s3_the_review_seeks_to_the_next_join_s_run_up() {
    let cut_ = three_clips();
    let mut review = cut_review::start(&cut_, 70.0);
    assert!(
        review.armed,
        "a line inside the window means play-on, so the review knows it has been there"
    );

    // Nudged up to the window's end (105) rather than ticking a thousand times.
    let outcome = naivepost::ui::cut_review_play::step(&cut_, &mut review, 104.95);
    let Window { from, .. } = cut_review::window(&cut_.segs, 1);
    match outcome {
        naivepost::ui::cut_review_play::Outcome::SeekTo { to, status } => {
            assert_eq!(
                to, from,
                "the seek lands on join 1's run-up, clamped to the clips"
            );
            assert_eq!(
                status,
                cut_review::reviewing_status(&cut_, 1),
                "and names join 2 of 2"
            );
            assert_eq!(review.join, 1, "the review itself moved on");
        }
        other => panic!("past a join's window the review must seek, got {other:?}"),
    }
}

#[test]
fn f2_3_s4_after_the_last_join_the_review_pauses_and_says_reviewed_all() {
    let cut_ = three_clips();
    let mut review = cut_review::start(&cut_, 70.0);
    // Past the last window (join 1 spans 150..205).
    let outcome = naivepost::ui::cut_review_play::step(&cut_, &mut review, 204.95);
    match outcome {
        naivepost::ui::cut_review_play::Outcome::Finished { status } => {
            assert_eq!(
                status,
                cut_review::reviewed_all(&cut_),
                "\"reviewed all 2 cuts\", in its own words"
            );
        }
        other => panic!("past the last join the review must finish, got {other:?}"),
    }
}

/// S5: a line before a window the review had been inside is a hand; before it was ever inside, the review's own
/// seek landing late, and it waits.
#[test]
fn f2_3_s5_a_hand_on_the_line_after_the_review_was_inside_the_window_ends_it() {
    let cut_ = three_clips();

    let mut review = cut_review::start(&cut_, 70.0);
    assert!(matches!(
        naivepost::ui::cut_review_play::step(&cut_, &mut review, 70.0),
        naivepost::ui::cut_review_play::Outcome::Stay
    ));
    match naivepost::ui::cut_review_play::step(&cut_, &mut review, 20.0) {
        naivepost::ui::cut_review_play::Outcome::LineMoved { status } => {
            assert_eq!(
                status,
                cut_review::LINE_MOVED,
                "with the spec's own sentence"
            );
        }
        other => {
            panic!("a line moved back after being inside the window ends the review, got {other:?}")
        }
    }

    let mut fresh = cut_review::start(&cut_, 20.0);
    assert!(
        !fresh.armed,
        "a line short of the window starts unarmed \u{2014} the seek has not landed"
    );
    assert!(
        matches!(
            naivepost::ui::cut_review_play::step(&cut_, &mut fresh, 20.0),
            naivepost::ui::cut_review_play::Outcome::Stay
        ),
        "so the review waits instead of declaring the person changed their mind"
    );
}

/// F2.2 S5 for the review's seek: the next run-up goes to the spare once the window's end is within the preload
/// lead, and only when that run-up lies ahead of the window.
#[test]
fn f2_3_s3_the_next_run_up_is_prerolled_before_the_window_closes() {
    let cut = three_clips();
    let lead = naivepost::preview::PRELOAD_LEAD_SECONDS;
    // Join 0's window is [50, 105]; join 1's run-up is 150.
    let review = cut_review::Review {
        join: 0,
        armed: true,
    };
    assert_eq!(
        cut_review::seek_ahead(&cut, &review, 105.0 - lead),
        Some(150.0)
    );
    assert_eq!(cut_review::seek_ahead(&cut, &review, 104.0), Some(150.0));
    assert_eq!(
        cut_review::seek_ahead(&cut, &review, 105.0 - lead - 0.1),
        None,
        "farther than the lead from the window's end: not yet"
    );
    assert_eq!(
        cut_review::seek_ahead(&cut, &review, 40.0),
        None,
        "short of the window"
    );
    let last = cut_review::Review {
        join: 1,
        armed: true,
    };
    assert_eq!(cut_review::seek_ahead(&cut, &last, 204.0), None);
    let close = Cut {
        segs: vec![seg(0.0, 60.0), seg(70.0, 75.0), seg(100.0, 160.0)],
        ..Default::default()
    };
    // Join 0's window is [50, 75]; join 1's run-up is 70, behind 75.
    assert_eq!(cut_review::seek_ahead(&close, &review, 74.0), None);
}
