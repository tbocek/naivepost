// F3.10 Speeds over the live wire, through `run_speeds_pass` (the door `run_after_cut` walks): the pass dials the
// address the settings hold, a loopback fake answers over HTTP, its rates land on the cut, a refusal reaches the
// status line, and one ↶ takes it back.

use crate::suite::captions_wire_harness as wire;

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{Cut, Fx};
use naivepost::ui;

use crate::common;
use common::{cut_page, release_last_window, settle, status_text};

use wire::{point_at, set_speeds_json, FakeLlm};

static RAN_LIVE_CLICK: AtomicBool = AtomicBool::new(false);
static RAN_REFUSED_SAID: AtomicBool = AtomicBool::new(false);
static RAN_UNDO: AtomicBool = AtomicBool::new(false);

/// Clips 1–3 at 0–10, 10–20 and 20–30, so every second the pass writes is checkable by hand.
fn three_clips_captioned_on_clip2() -> Cut {
    let mut cut_ = common::three_clips_cut();
    cut_.fx.push(Fx {
        kind: "text".to_string(),
        t: 11.0,
        dur: 4.0,
        text: "a line already there".to_string(),
        ..Default::default()
    });
    cut_
}

fn speeds_json(speeds: &[(u32, f64)]) -> String {
    set_speeds_json(speeds)
}

/// F3.10 has no control: this is the door `cut_suggest_passes::run_after_cut` walks.
fn press_speeds(window: &adw::ApplicationWindow) {
    let _ = ui::run_speeds_pass(window);
    settle();
}

fn speeds() -> Vec<Fx> {
    ui::window_preview::newest_review_cut()
        .fx
        .iter()
        .filter(|fx| fx.kind == "speed")
        .cloned()
        .collect()
}

fn round(app: &adw::Application) {
    // (1) The pass dials, and the rate it answers with lands on the cut.
    let llm = FakeLlm::start(vec![speeds_json(&[(2, 1.5)])]);
    point_at(&llm.url());
    let window = cut_page(app, &common::three_clips_cut());
    press_speeds(&window);

    let placed = speeds();
    assert_eq!(
        placed.len(),
        1,
        "the answered rate became one speed effect, got {placed:?}"
    );
    // The effect covers the whole of clip 2 (10 s from second 10) at the rate the tool reported.
    assert_eq!(placed[0].t, 10.0, "over clip 2's own start");
    assert_eq!(placed[0].dur, 10.0, "covering the whole clip");
    assert_eq!(placed[0].rate, 1.5, "at the rate the answer asked for");
    let said = status_text(&window);
    assert!(
        said.contains("run fast"),
        "the status says what the pass did, got {said:?}"
    );
    let seen = llm.next_seen();
    assert_eq!(seen.method, "POST", "a chat call is a POST");
    assert_eq!(seen.path, "/v1/chat/completions", "on the LLM's chat path");
    assert!(
        seen.body.contains("set_clip_speed"),
        "with this job's tool offered"
    );
    RAN_LIVE_CLICK.store(true, Ordering::SeqCst);
    window.close();
    settle();

    // (2) A refused rate is said. A fresh fake, or stage 1's cached answer would answer it.
    let llm = FakeLlm::start(vec![speeds_json(&[(2, 2.0)])]);
    point_at(&llm.url());
    let window = cut_page(app, &three_clips_captioned_on_clip2());
    let before = ui::window_preview::newest_review_cut().fx.len();
    press_speeds(&window);

    assert_eq!(
        ui::window_preview::newest_review_cut().fx.len(),
        before,
        "a fast rate over a captioned clip adds nothing -- the caption is the only new effect there"
    );
    assert!(
        speeds().is_empty(),
        "no speed landed over the captioned clip, got {:?}",
        speeds()
    );
    let said = status_text(&window);
    assert!(
        said.contains("cannot be sped up"),
        "§F3.10 S2: the refusal is said on the status line, got {said:?}"
    );
    RAN_REFUSED_SAID.store(true, Ordering::SeqCst);
    window.close();
    settle();

    // (3) One ↶ takes the placed speed back.
    let llm = FakeLlm::start(vec![speeds_json(&[(2, 1.5)])]);
    point_at(&llm.url());
    let window = cut_page(app, &common::three_clips_cut());
    press_speeds(&window);
    assert_eq!(speeds().len(), 1, "the pass placed one speed to undo");
    ui::press_undo(&window);
    settle();
    assert!(
        speeds().is_empty(),
        "one ↶ undoes the whole pass -- it went through record_edit, not seed_review_cut"
    );
    RAN_UNDO.store(true, Ordering::SeqCst);
    window.close();
    settle();
    release_last_window();
}

#[test]
fn f3_10_the_speeds_pass_door_dials_the_live_ask() {
    // Pin cwd before anything builds, or the pass writes `rust/session.naivepost/`; the settings folder goes with it.
    let root = std::env::temp_dir().join(format!("np-speeds-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("config")).expect("scenario folders created");
    std::fs::create_dir_all(root.join("data")).expect("scenario folders created");
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
    }
    let paths =
        naivepost::settings::from_environment().expect("settings folder from the pinned env");
    let mut conf = naivepost::settings::Conf::default();
    conf.model = "speeds-model".to_string();
    naivepost::settings::save(&paths, &conf).expect("settings written");

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(round);
        app.run_with_args::<&str>(&[]);
    });

    assert!(
        RAN_LIVE_CLICK.load(Ordering::SeqCst),
        "the live pass run never ran"
    );
    assert!(
        RAN_REFUSED_SAID.load(Ordering::SeqCst),
        "the refused-rate stage never ran"
    );
    assert!(
        RAN_UNDO.load(Ordering::SeqCst),
        "the undo of the live pass never ran"
    );
}
