// F3.11 Decorations over the live wire, through `run_effects_pass` (the door `run_after_cut` walks): the pass dials a
// loopback fake over HTTP, its decoration lands with the app's defaults, a skipped line is said, and one ↶ takes the
// pass back.

use crate::suite::captions_wire_harness as wire;

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{Cut, Fx};
use naivepost::ui;
use serde_json::json;

use crate::common;
use common::{cut_page, release_last_window, settle, status_text};

use wire::{add_effects_json, point_at, FakeLlm};

static RAN_LIVE_CLICK: AtomicBool = AtomicBool::new(false);
static RAN_SKIP_SAID: AtomicBool = AtomicBool::new(false);
static RAN_UNDO: AtomicBool = AtomicBool::new(false);

/// The EFFECTS document (`prompts/system.md`'s `effects` row) in the chat envelope a real server answers with.
fn effects_json(entries: &[serde_json::Value]) -> String {
    add_effects_json(entries)
}

fn fx_entry(clip: u32, kind: &str, start: f64, end: f64, gain: Option<f64>) -> serde_json::Value {
    let mut entry = json!({"clip": clip, "kind": kind, "start": start, "end": end});
    if let Some(gain) = gain {
        entry
            .as_object_mut()
            .expect("object")
            .insert("gain".into(), json!(gain));
    }
    entry
}

/// Captions over clips 1 and 3 give this stage its own cache key (the clip brief is in the user message), away from
/// where its decoration lands.
fn three_clips_captioned() -> Cut {
    let mut cut_ = common::three_clips_cut();
    for (t, words) in [(1.0, "a line already there"), (21.0, "another line kept")] {
        cut_.fx.push(Fx {
            kind: "text".to_string(),
            t,
            dur: 4.0,
            text: words.to_string(),
            ..Default::default()
        });
    }
    cut_
}

/// F3.11 has no control: this is the door `cut_suggest_passes::run_after_cut` walks.
fn press_decorations(window: &adw::ApplicationWindow) {
    let _ = ui::run_effects_pass(window);
    settle();
}

/// Filtered by kind, keeping the stage's own fixture effect out of the count.
fn placed_of_kind(kind: &str) -> Vec<Fx> {
    ui::window_preview::newest_review_cut()
        .fx
        .iter()
        .filter(|fx| fx.kind == kind)
        .cloned()
        .collect()
}

fn round(app: &adw::Application) {
    // (1) The pass dials, and the decoration it answers with lands on the cut.
    let llm = FakeLlm::start(vec![effects_json(&[fx_entry(2, "zoom", 1.0, 4.0, None)])]);
    point_at(&llm.url());
    let window = cut_page(app, &common::three_clips_cut());
    assert!(
        placed_of_kind("zoom").is_empty() && placed_of_kind("volume").is_empty(),
        "the seeded cut holds no decoration to confuse the count with"
    );
    press_decorations(&window);

    let landed = placed_of_kind("zoom");
    assert_eq!(
        landed.len(),
        1,
        "the answered zoom became one lane effect, got {landed:?}"
    );
    // Written in session seconds: clip 2's start plus the answer's +1..+4.
    assert_eq!(
        (landed[0].kind.as_str(), landed[0].t, landed[0].dur),
        ("zoom", 11.0, 3.0),
        "the zoom covers the answered span"
    );
    // And with the app's defaults, not the tool's report: centred at 60 % height, glides min(1, d/3) → 1 s here.
    assert_eq!(
        (landed[0].cx, landed[0].cy),
        (Some(0.5), Some(0.5)),
        "centred: this pass sends no box"
    );
    assert_eq!(
        landed[0].hf,
        Some(naivepost::cut_effects_pass::ZOOM_HEIGHT),
        "at 60 % of the frame height"
    );
    assert_eq!(
        (landed[0].trans, landed[0].tout),
        (1.0, 1.0),
        "glides min(1, d/3) with d = 3"
    );
    let said = status_text(&window);
    assert!(
        said.contains(">>> effects: 1 decoration(s)"),
        "the status says what the pass did, got {said:?}"
    );
    let seen = llm.next_seen();
    assert_eq!(seen.method, "POST", "a chat call is a POST");
    assert_eq!(seen.path, "/v1/chat/completions", "on the LLM's chat path");
    assert!(
        seen.body.contains("add_effect"),
        "with this job's tool offered"
    );
    RAN_LIVE_CLICK.store(true, Ordering::SeqCst);
    window.close();
    settle();

    // (2) A skipped line is said and nothing lands for it; a fresh fake and address prove this stage dialled again.
    let llm = FakeLlm::start(vec![effects_json(&[
        fx_entry(1, "blur", 1.0, 4.0, None),
        fx_entry(3, "volume", 2.0, 6.0, Some(0.0)),
    ])]);
    point_at(&llm.url());
    // The volume aimed at clip 3 still lands: §F3.11 refuses only a fast rate over words.
    let window = cut_page(app, &three_clips_captioned());
    press_decorations(&window);

    assert!(
        placed_of_kind("zoom").is_empty(),
        "a `blur` line becomes no record at all"
    );
    let landed = placed_of_kind("volume");
    assert_eq!(
        landed.len(),
        1,
        "only the volume lands; the unknown kind adds nothing, got {landed:?}"
    );
    assert_eq!(
        (
            landed[0].kind.as_str(),
            landed[0].t,
            landed[0].dur,
            landed[0].gain
        ),
        ("volume", 22.0, 4.0, 0.0),
        "gain 0 is kept: silence is a decision someone can mean"
    );
    assert_eq!(
        placed_of_kind("speed").len(),
        0,
        "nothing else came with it"
    );
    let said = status_text(&window);
    assert!(
        said.contains("\"blur\" is not an effect this pass places"),
        "§F3.11 S3: the skip is said on the status line, got {said:?}"
    );
    assert!(
        llm.next_seen().body.contains("add_effect"),
        "exactly one request went out for this stage"
    );
    RAN_SKIP_SAID.store(true, Ordering::SeqCst);
    window.close();
    settle();

    // (3) One ↶ takes the placed decoration back; the caption on clip 2 gives this batch its own key.
    let llm = FakeLlm::start(vec![effects_json(&[fx_entry(2, "stop", 1.0, 3.0, None)])]);
    point_at(&llm.url());
    let mut captioned = common::three_clips_cut();
    captioned.fx.push(Fx {
        kind: "text".to_string(),
        t: 11.0,
        dur: 4.0,
        text: "words over the stopped clip".to_string(),
        ..Default::default()
    });
    let window = cut_page(app, &captioned);
    press_decorations(&window);
    assert_eq!(
        placed_of_kind("speed").len(),
        1,
        "the pass placed one stop to undo"
    );
    ui::press_undo(&window);
    settle();
    assert!(
        placed_of_kind("speed").is_empty(),
        "one ↶ undoes the whole pass -- it went through record_edit, not seed_review_cut"
    );
    RAN_UNDO.store(true, Ordering::SeqCst);
    window.close();
    settle();
    release_last_window();
}

#[test]
fn f3_11_the_decorations_pass_door_dials_the_live_ask() {
    // Pin cwd before anything builds, or the pass writes `rust/session.naivepost/`; the settings folder goes with it.
    let root = std::env::temp_dir().join(format!("np-effects-live-{}", std::process::id()));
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
    conf.model = "effects-model".to_string();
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
        RAN_SKIP_SAID.load(Ordering::SeqCst),
        "the skipped-line stage never ran"
    );
    assert!(
        RAN_UNDO.load(Ordering::SeqCst),
        "the undo of the live pass never ran"
    );
}
