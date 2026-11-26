//! §02-services#1-the-servers through real Test clicks: the llm, audio and sd rows each ask their own loopback
//! fake, so each row is proven to dial the address typed in its own box.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::{fixture_dir, settle};
use naivepost::settings_probe;
use naivepost::ui;

/// One GTK application for the three checks: GTK's main loop may only be started once.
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

/// Before the dialog opens, so the Model box it seeds is not empty (§5 refuses a completion with no id).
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

/// S21: the LLM row's Test sends one completion to the typed address (§5); the listing backs "Fetch models".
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

    // The address goes in the Server box; the Model box holds a model id, never an address (§5).
    ui::entry(window, "server")
        .expect("the Writing section has its Server box")
        .set_text(&server.url());
    ui::test_button(window, "llm")
        .expect("the llm row has a Test button")
        .emit_clicked();
    settle();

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
    // §03 §5: mirrored into the main log as "settings: …", named "LLM" rather than by widget key.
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
            // The family is `index_tts2` (underscore), as audio.cpp answers; a hyphen would read as no cloning.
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

/// S23: the sd row asks sd-server's own capabilities endpoint, and a dead address is called unreachable.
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
