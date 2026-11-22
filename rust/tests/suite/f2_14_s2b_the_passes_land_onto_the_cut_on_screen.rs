// F2.14 "Where it runs": the passes after a suggestion ask on a worker, each over the cut the one before it
// left, and the person may go on editing while they do (the sync check alone took 80 s on an interview).
//
// spec/05-cut.md §F2.14: each pass lands as what it did — the effects it placed, and for the sync check the camera's
// shifts it replaced — onto the cut on screen, so an edit made while they ran stands; with the suggestion they were
// asked over taken back, nothing they proposed is placed, and the status says so. First rewrite: each pass landed the
// whole cut it had walked, taken right after the suggestion landed, so a scene trimmed meanwhile came back untrimmed
// and a suggestion taken back with ↶ came back with the passes.
//
// The wire, in both arms: a real ▶ on the Cut page over a fake LLM that answers the captions pass with one caption,
// an edit made while that pass is still out, and what the page shows once it has answered. The words arm lands its
// cut inside the click, so the edit right after the click is made before the passes can land; the model's arm lands
// its cut when the model answers, so the edit waits for that and the fake answers the pass a second later.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{Cut, Fx, History, Seg};
use naivepost::cut_suggest_passes;
use naivepost::cut_trim::Border;
use naivepost::project::Origin;
use naivepost::shell::Page;
use naivepost::ui;
use naivepost::ui::cut_suggest_land;

use crate::suite::_f2_14_press_fixture as press_fixture;
use press_fixture::{point_llm_at, retake, tool_turn, words_cut, Fixture};

use crate::common;
use common::{cut_button, settle, status_text, wait_until};

#[allow(clippy::duplicate_mod)]
#[path = "captions_wire_harness.rs"]
mod harness;

static RAN: AtomicBool = AtomicBool::new(false);

/// The captions pass's answer: one caption early in clip 1, closed by `finish`.
fn one_caption() -> String {
    harness::add_captions_json(&[(1, 0.2, 1.0, "Hello there")])
}

/// The cut model's answer, as `f2_14_s2b_the_passes_run_after_the_cut.rs` gives it.
fn good_plan() -> String {
    tool_turn(&[
        (
            "add_segment",
            serde_json::json!({ "start": 4.0, "end": 18.0, "why": "the point" }),
        ),
        (
            "add_segment",
            serde_json::json!({ "start": 24.0, "end": 38.0, "why": "the second" }),
        ),
        ("finish_cut", serde_json::json!({})),
    ])
}

fn captions(cut: &Cut) -> usize {
    cut.fx.iter().filter(|fx| fx.kind == "text").count()
}

/// A window on the Cut page over `f`, its cut `base`, cutting in `mode` with only the captions pass on.
fn page(app: &adw::Application, f: &Fixture, base: &Cut, mode: &str) -> adw::ApplicationWindow {
    cut_suggest_land::point_session_at(Some(f.tree.clone()));
    let window = ui::build_window(app, &f.project, "Prepare");
    // The fixture's User Context is one this window never derived from, so Cut's ▶ would ask the policy first
    // (F0.7's second door) and spend a scripted reply on it; this test is about the suggestion, so the policy answers nothing.
    ui::set_policy_sender_for_tests(|_req, _refusals| Vec::new());
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    ui::seed_review_cut(base);
    ui::reopen_history_on(base);
    ui::window_policy::write_policy_field("cutMode", mode, "this test", Origin::User);
    ui::window_policy::write_policy_field("captionsPass", "on", "this test", Origin::User);
    ui::window_policy::write_policy_field("speedPass", "off", "this test", Origin::User);
    ui::window_policy::write_policy_field("decorationsPass", "off", "this test", Origin::User);
    settle();
    window
}

fn press(window: &adw::ApplicationWindow) {
    ui::play_button(window)
        .expect("the run bar has a ▶")
        .emit_by_name::<()>("clicked", &[]);
}

/// The person trims the last footage scene's end by a second, through the band's own trim door.
fn trim_last_scene(window: &adw::ApplicationWindow) -> Cut {
    let on_screen = ui::window_preview::newest_review_cut();
    let (index, scene) = on_screen
        .segs
        .iter()
        .enumerate()
        .rfind(|(_, seg)| seg.ins.is_empty())
        .expect("the suggestion left footage");
    assert!(scene.e - scene.s > 2.5, "room to trim: {scene:?}");
    ui::press_trim_border(window, index, Border::End, scene.e - 1.0);
    let trimmed = ui::window_preview::newest_review_cut();
    assert_ne!(trimmed.segs, on_screen.segs, "the trim took");
    trimmed
}

fn wait_for_the_passes() {
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(60)),
        "the passes answered"
    );
    settle();
}

fn footage(cut: &Cut) -> Vec<(f64, f64)> {
    cut.segs
        .iter()
        .filter(|seg: &&Seg| seg.ins.is_empty())
        .map(|seg| (seg.s, seg.e))
        .collect()
}

fn words_fixture(tag: &str) -> Fixture {
    Fixture::fresh(tag)
        .with_timeline()
        .with_words(&[
            ("hello", 2.0),
            ("there", 6.0),
            ("half", 20.0),
            ("end", 26.0),
        ])
        .with_marks(&[retake(4.0, 5.0)])
}

/// Words arm: a trim made while the captions pass is out stands, and the caption lands onto it.
fn words_trim_stands(app: &adw::Application) {
    let f = words_fixture("passes-onto-trim");
    // The captions pass answers a second late, so the trim below is made while it is out.
    let llm = harness::FakeLlm::start_slow(vec![one_caption()], std::time::Duration::from_secs(1));
    point_llm_at(&llm.url());
    let window = page(app, &f, &words_cut(), "words");
    press(&window);
    // The words cut is read off the recordings on a worker; it lands, and the passes go out after it.
    wait_until("the words cut landed", || {
        footage(&ui::window_preview::newest_review_cut()) != footage(&words_cut())
    });
    let suggested = ui::window_preview::newest_review_cut();
    assert_eq!(captions(&suggested), 0, "nothing captioned yet");
    let trimmed = trim_last_scene(&window);
    wait_for_the_passes();
    let after = ui::window_preview::newest_review_cut();
    assert_eq!(
        footage(&after),
        footage(&trimmed),
        "the trim made while the passes ran stands"
    );
    assert_eq!(
        captions(&after),
        1,
        "and the caption the pass placed is on it: {:?}",
        after.fx
    );
    // One ↶ takes the pass back and leaves the trim.
    ui::press_undo(&window);
    settle();
    let back = ui::window_preview::newest_review_cut();
    assert_eq!(footage(&back), footage(&trimmed), "↶ takes the pass back");
    assert_eq!(captions(&back), 0);
    cut_suggest_land::point_session_at(None);
    window.close();
}

/// Words arm: the suggestion taken back with ↶ while the passes ran stays taken back, and ↷ can still bring it.
fn words_undo_stays_undone(app: &adw::Application) {
    let f = words_fixture("passes-onto-undo");
    let llm = harness::FakeLlm::start_slow(vec![one_caption()], std::time::Duration::from_secs(1));
    point_llm_at(&llm.url());
    let base = words_cut();
    let window = page(app, &f, &base, "words");
    press(&window);
    wait_until("the words cut landed", || {
        footage(&ui::window_preview::newest_review_cut()) != footage(&base)
    });
    let suggested = ui::window_preview::newest_review_cut();
    assert_ne!(footage(&suggested), footage(&base), "the words cut landed");
    ui::press_undo(&window);
    assert_eq!(
        footage(&ui::window_preview::newest_review_cut()),
        footage(&base),
        "↶ took the suggestion back"
    );
    wait_for_the_passes();
    let after = ui::window_preview::newest_review_cut();
    assert_eq!(
        footage(&after),
        footage(&base),
        "the undone suggestion does not come back with the passes"
    );
    assert_eq!(captions(&after), 0, "and nothing they proposed is placed");
    let said = status_text(&window);
    assert!(
        said.contains("taken back"),
        "the status says why nothing landed: {said:?}"
    );
    // The suggestion is still the step ↷ brings back: nothing landed over it to throw the branch away.
    cut_button(&window, "redo-button").emit_clicked();
    settle();
    assert_eq!(
        footage(&ui::window_preview::newest_review_cut()),
        footage(&suggested),
        "↷ still brings the suggestion back"
    );
    cut_suggest_land::point_session_at(None);
    window.close();
}

/// Model arm: the same rule, through the landing the model's answer reaches.
fn model_trim_stands(app: &adw::Application) {
    let f = Fixture::fresh("passes-onto-model")
        .with_timeline()
        .with_marks(&[retake(50.0, 51.0)])
        .with_words(&[
            ("point", 4.0),
            ("mid", 10.0),
            ("here", 17.0),
            ("next", 25.0),
            ("end", 38.0),
        ]);
    // The cut call gets the plan, every later ask (the captions pass) the caption, each a second late.
    let llm = harness::FakeLlm::start_slow(
        vec![good_plan(), one_caption()],
        std::time::Duration::from_secs(1),
    );
    point_llm_at(&llm.url());
    let base = press_fixture::one_scene_cut();
    let window = page(app, &f, &base, "model");
    press(&window);
    wait_until("the model's cut landed", || {
        footage(&ui::window_preview::newest_review_cut()) != footage(&base)
    });
    let trimmed = trim_last_scene(&window);
    wait_for_the_passes();
    let after = ui::window_preview::newest_review_cut();
    assert_eq!(
        footage(&after),
        footage(&trimmed),
        "the trim made while the passes ran stands"
    );
    assert_eq!(
        captions(&after),
        1,
        "and the caption the pass placed is on it: {:?}",
        after.fx
    );
    cut_suggest_land::point_session_at(None);
    window.close();
}

fn round(app: &adw::Application) {
    words_trim_stands(app);
    words_undo_stays_undone(app);
    model_trim_stands(app);
}

// --- The rule under the wire, without a window ------------------------------------------------------------------

fn scene(s: f64, e: f64, cam: i32) -> Seg {
    Seg {
        s,
        e,
        cam,
        ..Default::default()
    }
}

fn effect(kind: &str, t: f64) -> Fx {
    Fx {
        kind: kind.to_string(),
        t,
        dur: 2.0,
        text: if kind == "text" {
            "Hello".to_string()
        } else {
            String::new()
        },
        ..Default::default()
    }
}

/// An audio shift on camera row `cam`, from `t` on, as F3.13 places one.
fn shift(cam: i32, t: f64, delay: f64) -> Fx {
    Fx {
        kind: naivepost::fx_audio_shift::KIND.to_string(),
        t,
        dur: naivepost::fx_audio_shift::MARK_SECONDS,
        delay,
        reach: naivepost::fx_audio_shift::REACH_ON.to_string(),
        cam,
        ..Default::default()
    }
}

fn shifts_on(cut: &Cut, cam: i32) -> Vec<f64> {
    cut.fx
        .iter()
        .filter(|fx| naivepost::fx_audio_shift::is_shift(fx) && fx.cam == cam)
        .map(|fx| fx.delay)
        .collect()
}

/// A pass that placed effects (captions, speeds, decorations) lands them onto the cut on screen: a trim made
/// meanwhile stands, and an effect the person took out meanwhile stays out.
#[test]
fn f2_14_s2b_a_pass_lands_what_it_placed_onto_the_cut_on_screen() {
    let over = Cut {
        segs: vec![scene(0.0, 20.0, 0), scene(30.0, 50.0, 0)],
        fx: vec![effect("zoom", 2.0)],
        ..Default::default()
    };
    let mut left = over.clone();
    left.fx.push(effect("text", 31.0));
    // While the pass ran: the second scene trimmed, the suggestion's zoom taken out.
    let screen = Cut {
        segs: vec![scene(0.0, 20.0, 0), scene(30.0, 45.0, 0)],
        ..Default::default()
    };
    let landed = cut_suggest_passes::onto(&screen, &over, &left)
        .expect("nothing the pass placed was touched by hand");
    assert_eq!(landed.segs, screen.segs, "the trim stands");
    assert_eq!(
        landed.fx,
        vec![effect("text", 31.0)],
        "the caption lands, and the zoom taken out by hand stays out"
    );
    // With nothing done meanwhile the pass lands exactly as it walked.
    assert_eq!(
        cut_suggest_passes::onto(&over, &over, &left),
        Ok(left.clone())
    );
}

/// The sync check replaces one camera's shifts: it lands only on the shifts it measured against, and says so in one
/// sentence when the person changed that camera's shift while it ran.
#[test]
fn f2_14_s2b_the_sync_check_replaces_only_the_shifts_it_found() {
    let over = Cut {
        segs: vec![scene(0.0, 20.0, 0), scene(20.0, 40.0, 1)],
        fx: vec![shift(1, 0.0, 0.3), effect("zoom", 2.0)],
        ..Default::default()
    };
    let left = naivepost::sync_check::corrected(&over, 1, 1.2);
    // A trim elsewhere: the shift is replaced, the trim stands.
    let trimmed = Cut {
        segs: vec![scene(0.0, 15.0, 0), scene(20.0, 40.0, 1)],
        ..over.clone()
    };
    let landed = cut_suggest_passes::onto(&trimmed, &over, &left).expect("no shift touched");
    assert_eq!(landed.segs, trimmed.segs, "the trim stands");
    assert_eq!(
        shifts_on(&landed, 1),
        vec![1.2],
        "camera 2's shift is the measured one"
    );
    assert!(landed.fx.contains(&effect("zoom", 2.0)), "{:?}", landed.fx);
    // Camera 2's shift stepped by hand meanwhile: the person's shift stands and the check is not placed.
    let mut stepped = over.clone();
    stepped.fx[0].delay = 0.8;
    let refused = cut_suggest_passes::onto(&stepped, &over, &left)
        .expect_err("a shift set by hand is not overwritten");
    assert!(refused.contains("camera 2"), "{refused}");
    // A shift ADDED on that camera meanwhile is a change to it too.
    let mut added = over.clone();
    added.fx.push(shift(1, 10.0, 0.5));
    assert!(cut_suggest_passes::onto(&added, &over, &left).is_err());
    // Another camera's shift is not this one's: the check lands.
    let mut other = over.clone();
    other.fx.push(shift(0, 0.0, 0.5));
    let landed_other =
        cut_suggest_passes::onto(&other, &over, &left).expect("camera 1 is not checked");
    assert_eq!(shifts_on(&landed_other, 0), vec![0.5]);
    assert_eq!(shifts_on(&landed_other, 1), vec![1.2]);
}

/// The step a suggestion landed as stands while it is on screen or under the edits on screen: ↶ past it, or a new
/// edit after ↶, and it does not; ↷ brings it back. The same cut reached again is another step.
#[test]
fn f2_14_s2b_a_step_stands_while_the_cut_on_screen_grew_from_it() {
    let opened = Cut {
        segs: vec![scene(0.0, 10.0, 0)],
        ..Default::default()
    };
    let suggested = Cut {
        segs: vec![scene(2.0, 8.0, 0)],
        ..Default::default()
    };
    let trimmed = Cut {
        segs: vec![scene(2.0, 7.0, 0)],
        ..Default::default()
    };
    let mut history = History::open(&opened);
    history.note_change(&suggested);
    let mark = history.mark();
    assert!(history.stands_on(mark));
    history.note_change(&trimmed);
    assert!(history.stands_on(mark), "an edit on top of it");
    let trim_step = history.mark();
    history.amend(&suggested);
    assert_eq!(
        history.mark(),
        trim_step,
        "a drag's later moves are the same step"
    );
    assert!(history.stands_on(mark));
    history.undo();
    history.undo();
    assert!(!history.stands_on(mark), "↶ past it");
    history.redo();
    assert!(history.stands_on(mark), "↷ brings it back");
    history.undo();
    history.note_change(&trimmed);
    assert!(!history.stands_on(mark), "a new edit after ↶ threw it away");
    // ▶ twice over the same footage, then ↶ the second: the first suggestion's step stands, the second's does not.
    let mut twice = History::open(&opened);
    twice.note_change(&suggested);
    let first = twice.mark();
    let mut captioned = suggested.clone();
    captioned.fx.push(effect("text", 3.0));
    twice.note_change(&captioned);
    twice.note_change(&suggested);
    let second = twice.mark();
    twice.undo();
    assert!(twice.stands_on(first));
    assert!(
        !twice.stands_on(second),
        "the same cut reached again is another step"
    );
    // A history opened afresh (another project) never claims a step of the one before.
    assert!(!History::open(&suggested).stands_on(mark));
}

#[test]
fn f2_14_s2b_the_passes_land_onto_the_cut_on_screen() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            round(app);
            RAN.store(true, Ordering::SeqCst);
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
    assert!(
        RAN.load(Ordering::SeqCst),
        "the round never ran inside activate"
    );
}
