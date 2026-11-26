// §06-effects §3 Flows, the wire: each pass, started through the door `run_after_cut` calls, dials the settings'
// address and lands its answer on the review cut; a pass switched off refuses and never phones.

use crate::suite::captions_wire_harness as wire;

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::Fx;
use naivepost::ui;
use serde_json::json;

use crate::common;
use common::{cut_page, release_last_window, settle, wait_until};

use wire::{add_captions_json, add_effects_json, point_at, set_speeds_json, FakeLlm};

static RAN_CAPTIONS: AtomicBool = AtomicBool::new(false);
static RAN_SPEEDS: AtomicBool = AtomicBool::new(false);
static RAN_DECORATIONS: AtomicBool = AtomicBool::new(false);
static RAN_OFF_GATE: AtomicBool = AtomicBool::new(false);

/// The pass's effects on the review cut by §06 kind: the state `run_after_cut` counts and the render reads.
fn placed_of_kind(kind: &str) -> Vec<Fx> {
    ui::window_preview::newest_review_cut()
        .fx
        .iter()
        .filter(|fx| fx.kind == kind)
        .cloned()
        .collect()
}

/// The `set_clip_speed` calls §3.7's tool row spells: a prose `{"speeds": […]}` document is no answer.
fn speeds_json(speeds: &[(u32, f64)]) -> String {
    set_speeds_json(speeds)
}

/// The `add_effect` CALLS §3.7's tool row spells for this job, in the same answering shape.
fn effects_json(entries: &[serde_json::Value]) -> String {
    add_effects_json(entries)
}

/// Start one pass through its door and wait for the effect kind on the fx list: the reply comes from another thread.
fn wait_for_kind(window: &adw::ApplicationWindow, run: RunPass, kind: &str) -> Vec<Fx> {
    run(window);
    let mut landed: Vec<Fx> = Vec::new();
    wait_until(
        &format!("a {kind} effect placed by the {kind} pass"),
        || {
            landed = placed_of_kind(kind);
            !landed.is_empty()
        },
    );
    landed
}

type RunPass = fn(&adw::ApplicationWindow) -> String;

fn round(app: &adw::Application) {
    // ✐ Captions: clip 1 at +1..+3 (clip-relative, §F3.9) lands as t = 1.0, dur = 2.0.
    let llm = FakeLlm::start(vec![add_captions_json(&[(1, 1.0, 3.0, "the reveal")])]);
    point_at(&llm.url());
    let window = cut_page(app, &common::three_clips_cut());
    // Captions are off unless the context asks (P.policy.captionsPass); this page asks for them.
    naivepost::ui::window_policy::write_policy_field(
        "captionsPass",
        "on",
        "this test",
        naivepost::project::Origin::User,
    );
    assert!(
        placed_of_kind("text").is_empty(),
        "the seeded cut holds no caption to confuse the count"
    );
    let captions = wait_for_kind(&window, ui::run_captions_pass, "text");
    assert_eq!(
        captions.len(),
        1,
        "the answered caption landed: {captions:?}"
    );
    assert_eq!(
        (captions[0].t, captions[0].dur, captions[0].text.as_str()),
        (1.0, 2.0, "the reveal")
    );
    let seen = llm.next_seen();
    assert_eq!(
        (seen.method.as_str(), seen.path.as_str()),
        ("POST", "/v1/chat/completions")
    );
    assert!(
        seen.body.contains("add_caption"),
        "the captions tool was offered: the body names it"
    );
    wait_until("the captions pass's line in the window log", || {
        log_said(|line| line.contains("caption"))
    });
    RAN_CAPTIONS.store(true, Ordering::SeqCst);
    window.close();
    settle();

    // ⏩ Speeds: clip 2 at rate 2.0 covers the whole clip, in session seconds.
    let llm = FakeLlm::start(vec![speeds_json(&[(2, 2.0)])]);
    point_at(&llm.url());
    let window = cut_page(app, &common::three_clips_cut());
    naivepost::ui::window_policy::write_policy_field(
        "captionsPass",
        "on",
        "this test",
        naivepost::project::Origin::User,
    );
    let speeds = wait_for_kind(&window, ui::run_speeds_pass, "speed");
    assert_eq!(
        speeds.len(),
        1,
        "the answered rate became one speed effect: {speeds:?}"
    );
    assert_eq!(
        (speeds[0].t, speeds[0].dur, speeds[0].rate),
        (10.0, 10.0, 2.0),
        "over clip 2, at the answered rate"
    );
    assert!(
        llm.next_seen().body.contains("set_clip_speed"),
        "the speeds tool was offered"
    );
    wait_until("the speed pass's line in the window log", || {
        log_said(|line| line.contains("speed"))
    });
    RAN_SPEEDS.store(true, Ordering::SeqCst);
    window.close();
    settle();

    // ✨ Decorations: the answer names only the span; §F3.11 keeps the box the app's own (centred, `ZOOM_HEIGHT`).
    let llm = FakeLlm::start(vec![effects_json(&[
        json!({"clip": 2, "kind": "zoom", "start": 1.0, "end": 4.0}),
    ])]);
    point_at(&llm.url());
    let window = cut_page(app, &common::three_clips_cut());
    naivepost::ui::window_policy::write_policy_field(
        "captionsPass",
        "on",
        "this test",
        naivepost::project::Origin::User,
    );
    let zooms = wait_for_kind(&window, ui::run_effects_pass, "zoom");
    assert_eq!(
        zooms.len(),
        1,
        "the answered zoom became one lane effect: {zooms:?}"
    );
    assert_eq!(
        (zooms[0].t, zooms[0].dur),
        (11.0, 3.0),
        "the answered span, in session seconds"
    );
    assert_eq!(
        (zooms[0].cx, zooms[0].cy),
        (Some(0.5), Some(0.5)),
        "centred: this pass sends no box"
    );
    assert_eq!(
        zooms[0].hf,
        Some(naivepost::cut_effects_pass::ZOOM_HEIGHT),
        "at 60 % of the frame height"
    );
    assert_eq!(
        (zooms[0].trans, zooms[0].tout),
        (1.0, 1.0),
        "glides min(1, d/3) with d = 3"
    );
    assert!(
        llm.next_seen().body.contains("add_effect"),
        "the decoration tool was offered"
    );
    RAN_DECORATIONS.store(true, Ordering::SeqCst);
    window.close();
    settle();

    // A pass the policy switched off, one window per switch: the refusal and the order filter are one predicate.
    struct Gate {
        set: fn(bool),
        run: fn(&adw::ApplicationWindow) -> String,
        kind: &'static str,
        says: &'static str,
    }
    let gates = [
        Gate {
            set: ui::set_captions_pass_for_test,
            run: ui::run_captions_pass,
            kind: "text",
            says: "captions",
        },
        Gate {
            set: ui::set_speeds_pass_for_test,
            run: ui::run_speeds_pass,
            kind: "speed",
            says: "speed",
        },
        Gate {
            set: ui::set_decorations_pass_for_test,
            run: ui::run_effects_pass,
            kind: "zoom",
            says: "decoration",
        },
    ];
    for gate in gates {
        // A live answer waits behind each gate, so "nothing changed" is about the switch.
        let llm = FakeLlm::start(vec![match gate.kind {
            "text" => add_captions_json(&[(1, 1.0, 3.0, "would have landed")]),
            "speed" => speeds_json(&[(1, 2.0)]),
            _ => effects_json(&[json!({"clip": 1, "kind": "zoom", "start": 1.0, "end": 4.0})]),
        }]);
        point_at(&llm.url());
        let window = cut_page(app, &common::three_clips_cut());
        naivepost::ui::window_policy::write_policy_field(
            "captionsPass",
            "on",
            "this test",
            naivepost::project::Origin::User,
        );
        (gate.set)(false);
        assert_eq!(
            ui::window_preview::newest_review_cut().fx.len(),
            0,
            "the seeded cut holds nothing to begin with"
        );
        let refused = (gate.run)(&window);
        assert!(
            refused.contains("off"),
            "{} off makes the pass refuse, got {refused}",
            gate.says
        );
        assert_eq!(
            ui::window_preview::newest_review_cut().fx.len(),
            0,
            "and a pass that is off places nothing"
        );
        assert!(
            placed_of_kind(gate.kind).is_empty(),
            "no {} landed while off",
            gate.kind
        );
        // Nothing was dialled: an off pass that phoned would leave a request behind.
        assert!(
            llm.seen_within(std::time::Duration::from_millis(250))
                .is_none(),
            "an off pass never dials the model -- it is not called and told to return nothing"
        );
        // Back on: the refusal is never sticky.
        (gate.set)(true);
        let reopened = (gate.run)(&window);
        assert!(
            !reopened.contains("off"),
            "{} back on lets the pass run again, got {reopened}",
            gate.says
        );
        window.close();
        settle();
    }
    RAN_OFF_GATE.store(true, Ordering::SeqCst);
    release_last_window();
}

#[test]
fn sec_06_effects_3_flows_s3_the_pass_doors_place_through_the_state_the_lane_reads() {
    pin_scenario_env("flows-wired");
    run_app_once(round);
    assert!(
        RAN_CAPTIONS.load(Ordering::SeqCst),
        "the ✐ Captions stage never ran"
    );
    assert!(
        RAN_SPEEDS.load(Ordering::SeqCst),
        "the ⏩ Speeds stage never ran"
    );
    assert!(
        RAN_DECORATIONS.load(Ordering::SeqCst),
        "the ✨ Decorations stage never ran"
    );
    assert!(
        RAN_OFF_GATE.load(Ordering::SeqCst),
        "the pass-off gate stage never ran"
    );
}

/// Any window-log line matching `says`, scoped by the pass's word rather than the shared status line.
fn log_said(says: impl Fn(&str) -> bool) -> bool {
    ui::window_logs().iter().any(|line| says(line))
}

/// Pin cwd, settings and data under one temp root: passes resolve the session from cwd, the address from settings.
fn pin_scenario_env(tag: &str) {
    let root = std::env::temp_dir().join(format!("np-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("config")).expect("scenario config folder");
    std::fs::create_dir_all(root.join("data")).expect("scenario data folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario root");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
    }
    let paths =
        naivepost::settings::from_environment().expect("settings folder from the pinned env");
    let mut conf = naivepost::settings::Conf::default();
    conf.model = "flows-model".to_string();
    naivepost::settings::save(&paths, &conf).expect("settings written");
}

fn run_app_once(round: fn(&adw::Application)) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(round);
        app.run_with_args::<&str>(&[]);
    });
}
