//! F3.9 Captions proposed by the model through the page: the pass's door (asked by `run_after_cut`) reaches
//! `naivepost::cut_captions` and lands on the cut, lane and status line. Replies are fed in; no model is dialled.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::Fx;
use naivepost::cut_captions::{self, Call};
use naivepost::tools::clips::CAPTION_MIN_SECONDS; // P.policy.captionMinSeconds
use naivepost::ui;

use crate::common;
use common::{cut_page, settle, status_text};

static RAN_CLICK_PLACES: AtomicBool = AtomicBool::new(false);
static RAN_REJECTED_WHOLE_REPLY: AtomicBool = AtomicBool::new(false);
static RAN_SKIPPED_IS_SAID: AtomicBool = AtomicBool::new(false);
static RAN_GATE_REFUSES: AtomicBool = AtomicBool::new(false);
static RAN_PARAMS_PINNED: AtomicBool = AtomicBool::new(false);
static RAN_UNDO_TAKES_PASS: AtomicBool = AtomicBool::new(false);

fn batch_of_three() -> Vec<(u32, f64)> {
    vec![(1, 10.0), (2, 10.0), (3, 10.0)]
}

/// Kept runs 0-10, 15-25, 30-40, apart so the pass sees three clips (touching segments are one run).
fn three_kept_clips() -> naivepost::cut::Cut {
    let mut cut_ = common::three_clips_cut();
    for (seg, start) in cut_.segs.iter_mut().zip([0.0, 15.0, 30.0]) {
        seg.s = start;
        seg.e = start + 10.0;
    }
    cut_
}

fn captions_round(app: &adw::Application) {
    // (1) S5/S6: with nothing proposed the pass places nothing, and says so.
    let window = cut_page(app, &three_kept_clips());
    // Captions are off unless the context asks (P.policy.captionsPass).
    naivepost::ui::window_policy::write_policy_field(
        "captionsPass",
        "on",
        "this test",
        naivepost::project::Origin::User,
    );
    let before = ui::window_preview::newest_review_cut().fx.len();
    let started = ui::run_captions_pass(&window);
    settle();
    assert_eq!(
        ui::window_preview::newest_review_cut().fx.len(),
        before,
        "with no proposal from the model no caption is invented into the cut"
    );
    assert!(!started.contains("off"), "the pass ran, got {started}");
    assert!(
        status_text(&window).contains("caption"),
        "the status says what the pass did, got {:?}",
        status_text(&window)
    );
    RAN_CLICK_PLACES.store(true, Ordering::SeqCst);
    window.close();
    settle();

    // (2) S5: a scripted reply lands through the same route, on the lane and in the cut.
    let window = cut_page(app, &three_kept_clips());
    naivepost::ui::window_policy::write_policy_field(
        "captionsPass",
        "on",
        "this test",
        naivepost::project::Origin::User,
    );
    let good = vec![
        Call {
            clip: 1,
            start: 1.0,
            end: 3.0,
            text: "the reveal".into(),
        },
        // Under the floor (P.policy.captionMinSeconds): skipped silently while its neighbour lands.
        Call {
            clip: 2,
            start: 0.0,
            end: CAPTION_MIN_SECONDS - 0.1,
            text: "too short".into(),
        },
        Call {
            clip: 3,
            start: 0.0,
            end: 2.0,
            text: "".into(),
        },
    ];
    let said = ui::run_captions_pass_with_reply(
        &window,
        &[ui::CaptionBatch {
            clips: batch_of_three(),
            calls: good,
        }],
    );
    let fx: Vec<Fx> = ui::window_preview::newest_review_cut().fx.clone();
    assert_eq!(
        fx.len(),
        1,
        "only the caption that cleared the floor landed, got {fx:?}"
    );
    assert_eq!(
        said, "1 caption(s) placed",
        "the pass counts what it placed, got {said}"
    );
    assert_eq!(fx[0].kind, "text", "a caption is a text effect");
    assert_eq!(
        fx[0].t, 1.0,
        "clip 1 starts at session second 0, so the offset IS the second"
    );
    assert_eq!(fx[0].dur, 2.0, "the clamped span is the length");
    // S5's fade: min(0.3, d/4) -- 2.0/4 = 0.5, so the cap 0.3 wins.
    assert_eq!(
        fx[0].trans,
        cut_captions::fade(2.0),
        "fade in is the module's own number"
    );
    assert_eq!(fx[0].tout, 0.3, "fades are 0.3 for a 2 s caption");
    assert!(
        common::effects_on_band(&window).contains(&0),
        "the placed caption stands on the band's effects lane"
    );
    RAN_REJECTED_WHOLE_REPLY.store(true, Ordering::SeqCst);
    window.close();
    settle();

    // (3) S4: a clip outside the batch loses the whole reply, retried once, then skipped.
    let window = cut_page(app, &three_kept_clips());
    naivepost::ui::window_policy::write_policy_field(
        "captionsPass",
        "on",
        "this test",
        naivepost::project::Origin::User,
    );
    let bad = vec![
        Call {
            clip: 1,
            start: 1.0,
            end: 3.0,
            text: "would have been fine".into(),
        },
        Call {
            clip: 9,
            start: 0.0,
            end: 2.0,
            text: "outside the batch".into(),
        },
    ];
    let said = ui::run_captions_pass_with_reply(
        &window,
        &[ui::CaptionBatch {
            clips: batch_of_three(),
            calls: bad,
        }],
    );
    assert_eq!(
        ui::window_preview::newest_review_cut().fx.len(),
        0,
        "the valid caption went down with the invalid one -- a batch is one answer"
    );
    assert!(
        said.contains("!!! captions: clips 1\u{2013}3 skipped"),
        "§F3.9's own skip sentence names the range, got {said}"
    );
    assert!(
        said.contains("the cut stands without them"),
        "and says nothing else was lost, got {said}"
    );
    let log = ui::window_logs();
    assert!(
        log.iter()
            .any(|line| line.contains("clip 9 is not one of the clips given (1 to 3)")),
        "the rejection reason reached the log, got {log:?}"
    );
    assert!(cut_captions::retries(1), "one rejection owes one retry");
    assert!(!cut_captions::retries(2), "two rejections owe nothing more");
    RAN_SKIPPED_IS_SAID.store(true, Ordering::SeqCst);
    window.close();
    settle();

    // (4) captionsPass off makes the pass refuse and place nothing.
    let window = cut_page(app, &three_kept_clips());
    naivepost::ui::window_policy::write_policy_field(
        "captionsPass",
        "on",
        "this test",
        naivepost::project::Origin::User,
    );
    ui::set_captions_pass_for_test(false);
    let refused = ui::run_captions_pass(&window);
    assert!(
        refused.contains("off"),
        "the pass itself refuses, got {refused}"
    );
    assert_eq!(
        ui::window_preview::newest_review_cut().fx.len(),
        0,
        "and places nothing"
    );
    // And back on: the gate follows the field both ways, so the refusal is never sticky.
    ui::set_captions_pass_for_test(true);
    let reopened = ui::run_captions_pass(&window);
    assert!(
        !reopened.contains("off"),
        "switching the policy back on lets the pass run again, got {reopened}"
    );
    RAN_GATE_REFUSES.store(true, Ordering::SeqCst);
    window.close();
    settle();

    // (5) ↶ takes the whole pass back.
    let window = cut_page(app, &three_kept_clips());
    naivepost::ui::window_policy::write_policy_field(
        "captionsPass",
        "on",
        "this test",
        naivepost::project::Origin::User,
    );
    let placed = vec![
        Call {
            clip: 1,
            start: 1.0,
            end: 3.0,
            text: "first line".into(),
        },
        Call {
            clip: 2,
            start: 0.0,
            end: 4.0,
            text: "second line".into(),
        },
    ];
    let said = ui::run_captions_pass_with_reply(
        &window,
        &[ui::CaptionBatch {
            clips: batch_of_three(),
            calls: placed,
        }],
    );
    assert_eq!(said, "2 caption(s) placed", "both landed, got {said}");
    assert_eq!(ui::window_preview::newest_review_cut().fx.len(), 2);
    ui::press_undo(&window);
    settle();
    assert_eq!(
        ui::window_preview::newest_review_cut().fx.len(),
        0,
        "one ↶ undoes the whole pass -- it went through record_edit, not seed_review_cut"
    );
    RAN_UNDO_TAKES_PASS.store(true, Ordering::SeqCst);
    window.close();
    settle();

    // (6) P.machine.captionBatch: five clips per request, a short final batch.
    assert_eq!(cut_captions::BATCH, 5, "// P.machine.captionBatch");
    assert_eq!(
        crate::common::params::family("P.machine.captionBatch"),
        crate::common::params::Family::Machine
    );
    let ranges = cut_captions::batches(12);
    assert_eq!(
        ranges.len(),
        3,
        "twelve clips are three requests, got {ranges:?}"
    );
    assert_eq!(ranges[0], (1, 5), "the first request carries five clips");
    assert_eq!(ranges[2], (11, 12), "the last is the short one");
    assert_eq!(
        cut_captions::batches(0).len(),
        0,
        "nothing to caption asks nothing"
    );
    // Read from `params::cut()`: `find` searches Prepare's rows only.
    assert_eq!(
        CAPTION_MIN_SECONDS, 0.3,
        "// P.policy.captionMinSeconds -- the value params.rs points at"
    );
    let row = crate::common::params::cut()
        .into_iter()
        .find(|param| param.id == "P.policy.captionMinSeconds")
        .expect("the Cut rows carry the caption floor");
    assert_eq!(row.spelled, "0.3", "§10 spells it 0.3, got {}", row.spelled);
    assert_eq!(
        row.from, "tools::clips::CAPTION_MIN_SECONDS",
        "and reads it from the tool's own constant, so pass and tool cannot disagree"
    );
    RAN_PARAMS_PINNED.store(true, Ordering::SeqCst);
}

#[test]
fn f3_9_widget_the_captions_pass_door_places_what_it_is_answered() {
    // Pin cwd before anything builds: the press resolves the project from the working directory.
    let root = std::env::temp_dir().join(format!("np-captions-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp root created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(captions_round);
        app.run_with_args::<&str>(&[]);
    });

    assert!(
        RAN_CLICK_PLACES.load(Ordering::SeqCst),
        "S5 run-through-the-door never ran"
    );
    assert!(
        RAN_REJECTED_WHOLE_REPLY.load(Ordering::SeqCst),
        "S5 placement never ran"
    );
    assert!(
        RAN_SKIPPED_IS_SAID.load(Ordering::SeqCst),
        "S4 reject/retry/skip never ran"
    );
    assert!(
        RAN_GATE_REFUSES.load(Ordering::SeqCst),
        "the gate never ran"
    );
    assert!(
        RAN_UNDO_TAKES_PASS.load(Ordering::SeqCst),
        "the undo of the pass never ran"
    );
    assert!(
        RAN_PARAMS_PINNED.load(Ordering::SeqCst),
        "the parameter pins never ran"
    );
}
