// F2.14 §S3 through the wire: one real click on ▶ leaves the walked-back scenes on the page, writes them where a
// re-open reads them, keeps a hand-placed card, logs §S3's two `>>>` lines, and gives it all back in one ↶.
// One scenario per binary: GTK allows one `adw::Application::run_with_args` per process.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{Cut, Fx, Seg};
use naivepost::project::Origin;
use naivepost::shell::Page;
use naivepost::ui;
use naivepost::ui::cut_suggest_land;

use crate::suite::_f2_14_press_fixture as press_fixture;
use press_fixture::{point_llm_at, retake, tool_turn, Fixture};

use crate::common;
use common::{settle, status_text};

use crate::suite::captions_wire_harness as harness;

static RAN_LANDED: AtomicBool = AtomicBool::new(false);
static RAN_UNDO: AtomicBool = AtomicBool::new(false);
static RAN_LOG: AtomicBool = AtomicBool::new(false);

/// A spliced card past every scene the model stamps, so it cannot be confused with landed footage.
fn hand_placed_card() -> Seg {
    Seg {
        s: 100.0,
        e: 100.0,
        ins: "assets/tier.svg".to_string(),
        dur: 4.0,
        ..Default::default()
    }
}

/// A zoom at 10–14 s, inside the 4–18 s scene the correction places: §S3's clamp keeps it for the second `>>>` line.
fn kept_zoom() -> Fx {
    Fx {
        kind: "zoom".to_string(),
        t: 10.0,
        dur: 4.0,
        ..Default::default()
    }
}

fn base_cut() -> Cut {
    Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 60.0,
                cam: 0,
                ..Default::default()
            },
            hand_placed_card(),
        ],
        fx: vec![kept_zoom()],
        ..Default::default()
    }
}

fn round(app: &adw::Application) {
    let f = Fixture::fresh("s3-land")
        .with_timeline()
        // Past every word, so §S1 passes while §S3's mark removal has nothing to take out.
        .with_marks(&[retake(50.0, 51.0)])
        // The walk-back snaps every edge to a word edge: 4.0/18.0 and 24.0/38.0 survive; the 30.5 s slip is repaired.
        .with_words(&[
            ("point", 4.0),
            ("mid", 10.0),
            ("here", 17.0),
            ("next", 25.0),
            ("end", 38.0),
        ]);
    // Two asks: the first plan is refused (a 0.5 s scene is under `cutpass::MIN_SCENE_SECONDS`), the second passes.
    let llm = harness::FakeLlm::start(vec![
        tool_turn(&[
            (
                "add_segment",
                serde_json::json!({ "start": 4.0, "end": 18.0, "why": "the point" }),
            ),
            (
                "add_segment",
                serde_json::json!({ "start": 30.0, "end": 30.5, "why": "a slip" }),
            ),
            ("finish_cut", serde_json::json!({})),
        ]),
        tool_turn(&[
            ("remove_segment", serde_json::json!({ "start": 30.0 })),
            ("remove_segment", serde_json::json!({ "start": 4.0 })),
            (
                "add_segment",
                serde_json::json!({ "start": 3.0, "end": 19.0, "why": "the point" }),
            ),
            (
                "add_segment",
                serde_json::json!({ "start": 24.0, "end": 40.0, "why": "the second" }),
            ),
            ("finish_cut", serde_json::json!({})),
        ]),
    ]);
    point_llm_at(&llm.url());
    cut_suggest_land::point_session_at(Some(f.tree.clone()));

    let window = ui::build_window(app, &f.project, "Prepare");
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    let base = base_cut();
    ui::seed_review_cut(&base);
    // The page opened on the cut it was seeded with: without this ↶ answers with nothing.
    ui::reopen_history_on(&base);
    ui::window_policy::write_policy_field("cutMode", "model", "this test", Origin::User);
    settle();

    let before = std::fs::read(f.tree.cut_json()).is_ok();
    let logs_before = ui::window_logs().len();

    ui::play_button(&window)
        .expect("the run bar has a ▶")
        .emit_by_name::<()>("clicked", &[]);
    // Suggest asks on a worker (§03-shell §1): the press lands when it answers.
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(60)),
        "the suggest workers answered"
    );
    settle();

    let seen = llm.drain();
    assert!(
        seen.len() >= 2,
        "the press telephoned the server: {} request(s)",
        seen.len()
    );

    // §S3: the page holds the walked-back scenes.
    let on_screen = ui::window_preview::newest_review_cut();
    let footage: Vec<&Seg> = on_screen
        .segs
        .iter()
        .filter(|seg| !seg.is_insert())
        .collect();
    assert_eq!(
        footage.len(),
        2,
        "the two scenes the corrected plan placed are on the page: {:?}",
        on_screen.segs
    );
    assert!(
        footage.iter().all(|seg| seg.s < seg.e),
        "each landed scene is footage, not a stamp: {:?}",
        on_screen.segs
    );
    let typed = [3.0_f64, 19.0, 24.0, 40.0, 4.0, 18.0, 30.0, 30.5];
    assert!(
        footage
            .iter()
            .flat_map(|seg| [seg.s, seg.e])
            .any(|edge| !typed.iter().any(|t| (edge - t).abs() < 0.001)),
        "the walk-back moved an edge off the model's number: {:?}",
        on_screen.segs
    );
    assert!(
        on_screen
            .segs
            .iter()
            .any(|seg| seg.is_insert() && (seg.s - 100.0).abs() < 0.001),
        "the hand-placed card survived the suggestion: {:?}",
        on_screen.segs
    );
    RAN_LANDED.store(true, Ordering::SeqCst);

    // §S3's persist: a re-open reads exactly what the page shows.
    let saved = naivepost::cut::load(&f.tree).expect("the suggestion was persisted");
    assert_ne!(
        saved.segs,
        base.segs,
        "cut.json was rewritten by the suggestion{}",
        if before {
            ""
        } else {
            " (there was none to rewrite)"
        }
    );
    assert_eq!(
        saved.segs, on_screen.segs,
        "the written cut holds the walked-back scenes, so a re-open shows the suggestion"
    );
    assert_eq!(
        saved.fx, on_screen.fx,
        "the effects the walk-back clamped are the effects on disk: {:?}",
        saved.fx
    );
    assert!(
        !on_screen.fx.is_empty(),
        "the zoom inside the kept footage survived the clamp, so §S3's effect count is not a zero: {:?}",
        saved.fx
    );

    // §S3's two log lines, printed by the press.
    let logs: Vec<String> = ui::window_logs()[logs_before..].to_vec();
    assert!(
        logs.iter()
            .any(|line| line.starts_with(">>> suggested ") && line.contains(" segments, ")),
        "§S3's first line reached the log through the press: {logs:?}"
    );
    assert!(
        logs.iter().any(|line| {
            line.starts_with(">>> \u{2026}and ")
                && line.contains("effect(s): the speeds, the captions and the decorations")
        }),
        "§S3's second line reached the log through the press: {logs:?}"
    );
    assert!(
        status_text(&window).contains("segments"),
        "the status row carries the suggestion's sentence: {:?}",
        status_text(&window)
    );
    RAN_LOG.store(true, Ordering::SeqCst);

    // §S3's one ↶: one step for the scenes and their effects together.
    let first = ui::press_undo(&window);
    settle();
    let after_first = ui::window_preview::newest_review_cut();
    let back = after_first.clone();
    assert!(
        !first.contains("nothing to undo"),
        "the suggestion left a step to take back: {first}"
    );
    assert!(
        back.segs
            .iter()
            .any(|seg| !seg.is_insert() && (seg.s - 0.0).abs() < 0.001 && (seg.e - 60.0).abs() < 0.001),
        "undoing the suggestion brings the footage the page opened with back on screen: {after_first:?} -> {:?}",
        back.segs
    );
    assert!(
        back.segs
            .iter()
            .all(|seg| seg.is_insert() || (seg.s - 0.0).abs() < 0.001),
        "every suggested scene went in those steps, not just one of them: {:?}",
        back.segs
    );
    assert!(
        back.segs
            .iter()
            .any(|seg| seg.is_insert() && (seg.s - 100.0).abs() < 0.001),
        "the hand-placed card is still there after the undo: {:?}",
        back.segs
    );
    RAN_UNDO.store(true, Ordering::SeqCst);

    cut_suggest_land::point_session_at(None);
    window.close();
}

#[test]
fn f2_14_s3_the_page_press_lands_the_walk_back_and_persists() {
    one_round();
    assert!(
        RAN_LANDED.load(Ordering::SeqCst),
        "the landing check never ran"
    );
}

#[test]
fn f2_14_s3_the_two_log_lines_print_from_the_press() {
    one_round();
    assert!(
        RAN_LOG.load(Ordering::SeqCst),
        "the log-line check never ran"
    );
}

#[test]
fn f2_14_s3_one_undo_takes_the_suggestion_back() {
    one_round();
    assert!(RAN_UNDO.load(Ordering::SeqCst), "the undo check never ran");
}

/// GTK allows one application loop and `#[test]`s run in parallel, so one round runs the three checks in order, the ↶
/// last.
fn one_round() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            round(app);
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
}
