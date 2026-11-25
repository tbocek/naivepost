//! §02-services#1-the-servers, through the real Test buttons.
//!
//! `four_servers_wire.rs` puts a socket on the wire and asserts what a fake server saw. This file
//! closes the last gap: a real click on a real row's Test button, with a real server answering on
//! the loopback address typed into that row's box. The provider is
//! [`naivepost::settings_probe::live_provider`] — the one a real session runs on — not a canned
//! answer, so the click travels the whole route: typed box → endpoint → `server_leg` → socket →
//! `checks` verdict → badge tooltip → both logs.
//!
//! Only the three HTTP rows can take a live answer (the ffmpeg, firefox, TTS and per-model rows
//! probe a binary or a box that names no port), so this checks `llm`, `audio` and `sd`. Each gets
//! its OWN fake server, because a live probe reads the address in the box: pointing three rows at
//! one listener would prove only that the last-typed address works.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::{fixture_dir, settle};
use naivepost::settings_probe;
use naivepost::ui;

/// One running GTK application for this test binary: the three checks share it for the same
/// reason `tests/suite/settings_widgets.rs` shares one — GTK's main loop may only be started once.
fn round() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
            let window = ui::build_window(app, &model, "Prepare");
            window.present();
            settle();

            // The live provider, exactly as a real session installs it: every row's probe goes out
            // over HTTP to the address in that row's box. A conf with a model id goes down first, because
            // the dialog seeds its Model box from the file and §5 refuses a completion with no id to ask.
            install_conf();
            ui::open_settings(&window, settings_probe::live_provider());
            assert!(ui::dialog_open(&window), "the settings dialog is open");

            check_llm_row_answers_live(&window);
            RAN_LLM.store(true, Ordering::SeqCst);
            check_audio_row_needs_health_and_catalogue(&window);
            RAN_AUDIO.store(true, Ordering::SeqCst);
            check_sd_row_asks_capabilities(&window);
            RAN_SD.store(true, Ordering::SeqCst);
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
}

static RAN_LLM: AtomicBool = AtomicBool::new(false);
static RAN_AUDIO: AtomicBool = AtomicBool::new(false);
static RAN_SD: AtomicBool = AtomicBool::new(false);

/// Install a conf with a model id BEFORE the dialog opens, so the box the dialog seeds from it is not
/// empty: §5 refuses a completion when there is no id to ask for. See [`round`]'s ordering.
fn install_conf() {
    let root = std::env::temp_dir().join(format!("np-s21-conf-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("a config folder");
    std::env::set_var("XDG_CONFIG_HOME", &root);
    std::env::set_var("XDG_DATA_HOME", &root);
    let paths = naivepost::settings::from_environment()
        .expect("an absolute XDG_CONFIG_HOME is a config home");
    let mut conf = naivepost::settings::Conf::default();
    conf.model = "qwen3-test".to_string();
    naivepost::settings::save(&paths, &conf).expect("the conf writes");
}

fn type_and_test(window: &adw::ApplicationWindow, key: &str, url: &str) {
    ui::entry(window, key)
        .unwrap_or_else(|| panic!("the {key} row has its value box"))
        .set_text(url);
    ui::test_button(window, key)
        .unwrap_or_else(|| panic!("the {key} row has a Test button"))
        .emit_clicked();
    settle();
}

/// S21: a Test press on the LLM row asks the typed address over the wire and badges the verdict.
///
/// §5 changed WHAT this row asks: one completion (`max_tokens` 16, thinking off) rather than
/// `GET /v1/models`, because a server that lists a model and then answers nothing is exactly what the row
/// has to catch ([`checks::LIST_MODELS_LLM_USES`] keeps the listing for "Fetch models" and sd.cpp's
/// fallback alone). So the fake serves both routes — the completion is what the row asks, the catalogue
/// what backs "Fetch models", which the next check presses. The proof it really telephoned the typed
/// address is unchanged in shape: the path the request arrived at.
fn check_llm_row_answers_live(window: &adw::ApplicationWindow) {
    let server = common::Fake::routes(&[
        (
            "/v1/chat/completions",
            r#"{"choices":[{"message":{"content":"hello"}}]}"#,
        ),
        (
            "/v1/models",
            r#"{"data":[{"id":"qwen3-test"},{"id":"llama-vision"}]}"#,
        ),
    ]);

    // The address goes in the SERVER box and the Model box keeps its id (§5: "a model row's box holds a model
    // id, never an address"): the Model row's Test asks the typed Server box. This test had typed the URL into
    // the Model box, which is what sent a real model id out as a host ("invalid uri character").
    ui::entry(window, "server")
        .expect("the Writing section has its Server box")
        .set_text(&server.url());
    ui::test_button(window, "llm")
        .expect("the llm row has a Test button")
        .emit_clicked();
    settle();

    // The completion is what this row asks now (§5), so the first thing to arrive must be that request.
    // A refusal with nothing on the wire means the Model box was empty, and the badge line below would then
    // be the only clue — so say which it was here.
    let asked = server.paths(1);
    assert_eq!(
        asked,
        vec!["/v1/chat/completions".to_string()],
        "the LLM row's Test asked the typed address's /v1/chat/completions (an empty list means the row \
         refused before dialling: {})",
        ui::badge(window, "llm")
            .and_then(|badge| badge.tooltip_text().map(String::from))
            .unwrap_or_default()
    );

    let badge = ui::badge(window, "llm").expect("the llm row has a badge");
    assert_eq!(
        badge.text().as_str(),
        "\u{2713}",
        "an answering server marks the row ✓, got {:?}",
        badge.text()
    );
    let verdict = badge.tooltip_text().unwrap_or_default().to_string();
    assert!(
        verdict.contains("answered"),
        "the tooltip is the verdict and says it answered, got {verdict:?}"
    );
    // §03 §5: mirrored into the main log as "settings: …". The row's name in that line is "LLM",
    // not the widget key, so the check is on the prefix and the verdict's own word.
    let logged = ui::window_logs().last().cloned().unwrap_or_default();
    assert!(
        logged.starts_with("settings:") && logged.contains("answered"),
        "the main log carries the mirrored line, got {logged:?}"
    );
}

/// S22: the audio row makes BOTH calls a healthy server must pass, over the wire.
fn check_audio_row_needs_health_and_catalogue(window: &adw::ApplicationWindow) {
    let server = common::Fake::routes(&[
        ("/health", r#"{"status":"ok"}"#),
        (
            "/v1/models",
            // The family spelling `checks::tts_endpoint_verdict` recognises is `index_tts2` (underscore).
            // A hyphen in the listing would read as "serves both -- none of them can clone a voice", so
            // this is the catalogue as audio.cpp really answers it.
            r#"{"data":[{"id":"qwen3-asr","family":"nemotron","task":"asr"},{"id":"index-tts2","family":"index_tts2","task":"clon"}]}"#,
        ),
    ]);

    type_and_test(window, "audio", &server.url());

    let asked = server.paths(2);
    assert_eq!(
        asked,
        vec!["/health".to_string(), "/v1/models".to_string()],
        "the audio row asks health first, then the catalogue: one without the other would \
         green-light a server that cannot narrate"
    );
    let badge = ui::badge(window, "audio").expect("the audio row has a badge");
    assert_eq!(
        badge.text().as_str(),
        "\u{2713}",
        "healthy AND serving a voice marks ✓, got {:?}",
        badge.text()
    );
    assert!(
        badge
            .tooltip_text()
            .unwrap_or_default()
            .contains("healthy in"),
        "the verdict keeps §5's wording, got {:?}",
        badge.tooltip_text()
    );
}

/// S23: the sd row asks sd-server's OWN capabilities endpoint, and an address that answers
/// nothing is called unreachable rather than quietly skipped.
fn check_sd_row_asks_capabilities(window: &adw::ApplicationWindow) {
    let server = common::Fake::routes(&[(
        "/sdcpp/v1/capabilities",
        r#"{"model":{"name":"sd-v1.gguf","path":"/mnt/models/sd-v1.gguf","stem":"sd-v1"},"supported_modes":["img_gen"]}"#,
    )]);

    type_and_test(window, "sd", &server.url());

    let asked = server.paths(1);
    assert_eq!(
        asked,
        vec!["/sdcpp/v1/capabilities".to_string()],
        "the sd row probes sd-server's own API, not the OpenAI-shaped one"
    );
    let badge = ui::badge(window, "sd").expect("the sd row has a badge");
    assert_eq!(
        badge.text().as_str(),
        "\u{2713}",
        "weights loaded marks ✓, got {:?}",
        badge.text()
    );
    assert!(
        badge.tooltip_text().unwrap_or_default().contains("sd-v1"),
        "the verdict names the weights the server reported, got {:?}",
        badge.tooltip_text()
    );

    // And the same press against a dead address fails with §5's "not reachable" story rather than
    // a silent pass: nothing is listening, so both probes fail and the row says so.
    let dead = { "http://127.0.0.1:1".to_string() };
    type_and_test(window, "sd", &dead);
    let badge = ui::badge(window, "sd").expect("the sd row still has its badge");
    assert_eq!(
        badge.text().as_str(),
        "\u{2717}",
        "a dead sd address marks ✗, never a leftover ✓, got {:?}",
        badge.text()
    );
}

#[test]
fn sec_02_services_1_the_four_servers_s21_the_llm_test_button_telephones_the_typed_address() {
    common::pin_private_cwd();
    round();
    assert!(
        RAN_LLM.load(Ordering::SeqCst),
        "the llm row's live check ran"
    );
}

#[test]
fn sec_02_services_1_the_four_servers_s22_the_audio_test_button_makes_both_calls_it_proves() {
    common::pin_private_cwd();
    round();
    assert!(
        RAN_AUDIO.load(Ordering::SeqCst),
        "the audio row's live check ran"
    );
}

#[test]
fn sec_02_services_1_the_four_servers_s23_the_sd_test_button_asks_capabilities_or_says_dead() {
    common::pin_private_cwd();
    round();
    assert!(RAN_SD.load(Ordering::SeqCst), "the sd row's live check ran");
}
