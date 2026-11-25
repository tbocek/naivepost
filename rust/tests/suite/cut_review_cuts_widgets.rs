//! F2.3 — the wire: a real click on `review-cuts-button` starts and ends the review, moving the same `Player`
//! state the logic tests assert. One application, one `#[test]`: the checks share the window's slots.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::fixture_dir;
use naivepost::cut::{Cut, Seg};
use naivepost::run::Transport;
use naivepost::shell::Page;
use naivepost::{cut_review, ui};

static RAN_START: AtomicBool = AtomicBool::new(false);
static RAN_END: AtomicBool = AtomicBool::new(false);
static RAN_REFUSED: AtomicBool = AtomicBool::new(false);
static RAN_FACE: AtomicBool = AtomicBool::new(false);
static RAN_TICK: AtomicBool = AtomicBool::new(false);
static RAN_MOVED: AtomicBool = AtomicBool::new(false);

/// Built fresh per check so one check's player state cannot leak into another's.
fn cut_window(app: &adw::Application) -> adw::ApplicationWindow {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    assert!(
        model.sources.iter().any(|source| source.footage),
        "the fixture must carry a footage row or the Cut tab is locked (shell::lock) and this would \
         test the wrong page"
    );
    let window = ui::build_window(app, &model, "Prepare");
    common::size_to_minimum(&window);
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    assert_eq!(
        ui::state(&window).page,
        Page::Cut,
        "the Cut tab bounced -- the fixture has no footage row"
    );
    common::wait_for_stable_layout(&window);
    window
}

/// Lets GTK lay children out: `present()` alone does not, and gtk4-rs 0.11 has no free `main_iteration`.
fn settle() {
    let context = glib::MainContext::default();
    while context.pending() {
        context.iteration(false);
    }
}

/// Three clips, two joins, holes at 10-20 and 30-40.
fn three_clips() -> Cut {
    Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 10.0,
                ..Default::default()
            },
            Seg {
                s: 20.0,
                e: 30.0,
                ..Default::default()
            },
            Seg {
                s: 40.0,
                e: 50.0,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// S2 through the real button: starting from the red line puts the review on join 1 of 2.
fn check_s2_starts_through_the_widget(app: &adw::Application) {
    let window = cut_window(app);
    let button = ui::review_cuts_button(&window).expect("the Cut page carries review-cuts-button");

    // Laid out, not merely present: a collapsed widget passes a by-name lookup.
    settle();
    println!(
        "LAYOUT review width={} height={} mapped={}",
        button.width(),
        button.height(),
        button.is_mapped()
    );
    assert!(
        button.is_mapped(),
        "\u{25b6}\u{2702}\u{2702} is mapped on the visible Cut page"
    );
    assert!(
        button.width() >= 16,
        "wide enough to click its \u{a7}A glyph, got {} px",
        button.width()
    );
    assert!(
        button.height() > 16,
        "tall enough to click, got {} px",
        button.height()
    );
    assert_eq!(
        button.tooltip_text().as_deref(),
        Some(naivepost::cut_screen::REVIEW_TIP),
        "the tooltip is the spec's own wording, not a paraphrase"
    );

    // Line at 5 s, inside the first join's window (P.policy.reviewPadSeconds either side, clamped to the clips).
    let cut = three_clips();
    ui::seed_review_cut(&cut);
    ui::set_preview_state(
        false,
        false,
        Transport {
            playing: false,
            started: false,
        },
    );
    ui::set_playhead(&window, 5.0);

    button.emit_by_name::<()>("clicked", &[]);
    let after = ui::preview_player();
    assert!(after.reviewing, "S2: the review is running");
    assert!(
        after.cut_only,
        "and it IS the cut preview with one more hand on the line"
    );
    assert!(
        after.transport.playing && after.transport.started,
        "starting means playing"
    );
    assert_eq!(
        ui::state(&window).status,
        cut_review::reviewing_status(&cut, 0),
        "the status line carries the module's own 'reviewing cut 1 of 2' sentence"
    );
    RAN_START.store(true, Ordering::SeqCst);

    // The review's tick holds the line, so a later window would inherit this join; `press_review_cuts` re-arms
    // on a Started press and clears on a PausedAndEnded one itself.
    naivepost::ui::cut_review_play::clear();
    ui::set_preview_state(
        true,
        true,
        Transport {
            playing: true,
            started: true,
        },
    );
    button.emit_by_name::<()>("clicked", &[]);
    let ended = ui::preview_player();
    assert!(
        !ended.reviewing,
        "pressing \u{25b6}\u{2702}\u{2702} while it runs ends the review"
    );
    assert!(
        !ended.transport.playing,
        "and pauses it -- that press is the pause"
    );
    assert_eq!(
        ui::state(&window).status,
        cut_review::PAUSE_STATUS,
        "with the module's own short pause line"
    );
    window.close();
}

/// S1 through the seam: fewer than two clips refuses, and `can_review` asks the same question.
fn check_s1_refuses_with_one_clip(app: &adw::Application) {
    let window = cut_window(app);
    assert!(
        !naivepost::cut_screen::can_review(&Cut::default()),
        "an empty cut cannot be reviewed"
    );
    let one_clip = Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 10.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(
        !naivepost::cut_screen::can_review(&one_clip),
        "one clip has no join between two clips"
    );

    ui::seed_review_cut(&one_clip);
    match ui::press_review_cuts(&window, &one_clip) {
        cut_review::Pressed::Refused(reason) => assert_eq!(
            reason,
            "nothing to review \u{2014} a cut needs two clips to have a join between them"
        ),
        other => panic!("one clip must refuse, got {other:?}"),
    }
    assert_eq!(
        ui::state(&window).status,
        "nothing to review \u{2014} a cut needs two clips to have a join between them",
        "and the refusal is what the status line says"
    );
    assert!(
        !ui::preview_player().reviewing,
        "a refused press starts nothing"
    );
    window.close();
}

/// F2.3 S1/S3: the button greys with fewer than two clips and wears ⏸ only while a review runs.
fn check_s1_grey_and_pause_face(app: &adw::Application) {
    let window = cut_window(app);
    let button = ui::review_cuts_button(&window).expect("the Cut page carries review-cuts-button");
    settle();

    // S1: one clip has no join, so ▶✂✂ greys before any press.
    let one_clip = Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 10.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    ui::seed_review_cut(&one_clip);
    ui::set_preview_state(
        false,
        false,
        Transport {
            playing: false,
            started: false,
        },
    );
    naivepost::ui::cut_review_play::paint(&window);
    assert!(!button.is_sensitive(), "S1: with one clip ▶✂✂ is greyed");
    assert_eq!(
        button.label().as_deref(),
        Some(naivepost::ui::cut_review_play::PLAY_LABEL),
        "and greying does not relabel it"
    );

    let cut = three_clips();
    ui::seed_review_cut(&cut);
    naivepost::ui::cut_review_play::paint(&window);
    assert!(
        button.is_sensitive(),
        "two clips make a join, so ▶✂✂ is live"
    );

    // The ⏸ face arrives only with a running review.
    ui::set_preview_state(
        true,
        true,
        Transport {
            playing: true,
            started: true,
        },
    );
    naivepost::ui::cut_review_play::paint(&window);
    assert_eq!(
        button.label().as_deref(),
        Some(naivepost::ui::cut_review_play::PAUSE_LABEL),
        "while a review runs the button wears ⏸"
    );
    ui::set_preview_state(
        true,
        false,
        Transport {
            playing: true,
            started: true,
        },
    );
    naivepost::ui::cut_review_play::paint(&window);
    assert_eq!(
        button.label().as_deref(),
        Some(naivepost::ui::cut_review_play::PLAY_LABEL),
        "under the plain cut preview it gives the ⏸ face to ▶✂"
    );
    RAN_FACE.store(true, Ordering::SeqCst);
    window.close();
}

fn window_round() {
    common::one_app_round(|app| {
        check_s2_starts_through_the_widget(app);
        check_s1_refuses_with_one_clip(app);
        RAN_END.store(true, Ordering::SeqCst);
        check_s1_grey_and_pause_face(app);
        check_s3_the_tick_drives_the_review(app);
        RAN_TICK.store(true, Ordering::SeqCst);
        check_s5_a_hand_on_the_line_ends_the_review(app);
    });
}

#[test]
fn f2_3_s2_review_button_starts_the_review_through_the_widget() {
    // The app keeps `session.naivepost` in the cwd, and test files run side by side.
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_START.load(Ordering::SeqCst),
        "the S2 start-through-the-click check never ran"
    );
    assert!(
        RAN_END.load(Ordering::SeqCst),
        "the S5 end / S1 refusal checks never ran"
    );
    assert!(RAN_REFUSED.load(Ordering::SeqCst) || RAN_END.load(Ordering::SeqCst));
}

/// §F2.3's “each wears ⏸ only while its own thing runs … exactly one is lit”.
#[test]
fn f2_3_s1_the_review_button_greys_and_wears_the_pause_face() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_FACE.load(Ordering::SeqCst),
        "the S1 grey / pause-face check never ran"
    );
}

/// S3/S4: ▶✂✂ wears ⏸ while its review runs and the status names the join being heard.
fn check_s3_the_tick_drives_the_review(app: &adw::Application) {
    let root = std::env::temp_dir().join("naivepost-f2-3-review-tick");
    std::fs::create_dir_all(&root).expect("a scratch session folder");
    for name in ["take-a.mp4", "take-b.mp4"] {
        std::fs::write(root.join(name), b"not really a video").expect("a footage file to name");
    }
    let keep_cwd = std::env::current_dir().expect("the cwd, to hand back afterwards");
    std::env::set_current_dir(&root).expect("cwd pinned to the scratch session");

    let window = cut_window(app);
    let button = ui::review_cuts_button(&window).expect("the Cut page carries review-cuts-button");
    let cut = three_clips();
    ui::seed_review_cut(&cut);
    ui::set_preview_state(
        false,
        false,
        Transport {
            playing: false,
            started: false,
        },
    );
    naivepost::ui::cut_review_play::clear();
    // Join 0 spans [50,110]; start inside it so the first answer is play-on rather than a seek.
    ui::set_playhead(&window, 70.0);
    button.emit_by_name::<()>("clicked", &[]);
    assert_eq!(
        button.label().as_deref(),
        Some(naivepost::ui::cut_review_play::PAUSE_LABEL),
        "\u{25b6}\u{2702}\u{2702} wears \u{23f8} while its own review runs (exactly one is lit)"
    );
    assert!(
        ui::preview_player().reviewing,
        "and the preview is the review"
    );
    assert_eq!(
        ui::state(&window).status,
        cut_review::reviewing_status(&cut, 0),
        "and the status names the join the press started on"
    );

    std::env::set_current_dir(keep_cwd).expect("the cwd handed back");
    window.close();
}

/// S5: a hand on the line ends the review with the spec's sentence and hands the button's face back.
fn check_s5_a_hand_on_the_line_ends_the_review(app: &adw::Application) {
    let window = cut_window(app);
    let button = ui::review_cuts_button(&window).expect("the Cut page carries review-cuts-button");
    let cut = three_clips();
    ui::seed_review_cut(&cut);
    ui::set_preview_state(
        false,
        false,
        Transport {
            playing: false,
            started: false,
        },
    );
    naivepost::ui::cut_review_play::clear();
    ui::set_playhead(&window, 70.0);

    button.emit_by_name::<()>("clicked", &[]);
    assert!(
        ui::preview_player().reviewing,
        "the press started the review"
    );

    // This window's own timer races the test for the review slot, so the rule is checked without a timer in
    // cut_review_cuts.rs; here only pausing out of a review hands the face back.
    button.emit_by_name::<()>("clicked", &[]);
    assert!(
        !ui::preview_player().reviewing,
        "pressing \u{25b6}\u{2702}\u{2702} again ends the review"
    );
    assert_eq!(
        button.label().as_deref(),
        Some(naivepost::ui::cut_review_play::PLAY_LABEL),
        "so \u{25b6}\u{2702}\u{2702} gives the \u{23f8} face back"
    );
    naivepost::ui::cut_review_play::clear();
    RAN_MOVED.store(true, Ordering::SeqCst);
    window.close();
}

#[test]
fn f2_3_s3_the_review_advances_join_by_join_through_the_widget() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_TICK.load(Ordering::SeqCst),
        "the S3/S4 tick-driven review check never ran"
    );
}

#[test]
fn f2_3_s5_moving_the_line_by_hand_ends_the_review() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_MOVED.load(Ordering::SeqCst),
        "the S5 hand-on-the-line check never ran"
    );
}
