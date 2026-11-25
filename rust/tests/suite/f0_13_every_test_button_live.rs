//! F0.13 (spec/03-shell.md §5), the Test buttons the inventory found never pressed through the LIVE provider:
//! Decision, firefox, TTS, ASR, diarization, separation and the aligner, each clicked on its real button with
//! [`naivepost::settings_probe::live_provider`] (the one a real session runs on) against loopback fakes; Test All
//! with that same provider, every row answering; and each section's ⓘ opening its explanation.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::common;
use crate::common::find_in;
use adw::prelude::*;
use gtk4 as gtk;
use naivepost::{settings_probe, ui};

/// Type into a row's box, press its Test, wait for the verdict; answer the badge's mark and tooltip.
fn test_row(window: &adw::ApplicationWindow, key: &str, typed: &str) -> (String, String) {
    ui::entry(window, key)
        .unwrap_or_else(|| panic!("the {key} row has its box"))
        .set_text(typed);
    ui::test_button(window, key)
        .unwrap_or_else(|| panic!("the {key} row has a Test button"))
        .emit_clicked();
    assert!(
        naivepost::ui::settings::wait_for_tests(Duration::from_secs(30)),
        "the {key} Test answered"
    );
    common::settle();
    let badge = ui::badge(window, key).unwrap_or_else(|| panic!("the {key} row has a badge"));
    (
        badge.text().to_string(),
        badge.tooltip_text().unwrap_or_default().to_string(),
    )
}

#[test]
fn f0_13_every_test_button_answers_through_the_live_provider() {
    static RAN: AtomicBool = AtomicBool::new(false);
    common::pin_private_cwd();
    // The two servers the rows dial: the LLM answers the text gate's question through judge_text; audio.cpp is
    // healthy and serves one model per task, the aligner among them.
    let judged = serde_json::json!({ "choices": [ { "message": { "content": "", "tool_calls": [ {
        "id": "c1", "type": "function", "function": {
            "name": "judge_text", "arguments": "{\"changed\": false, \"what\": \"a red square\"}" } } ] } } ] })
    .to_string();
    let llm = common::Fake::routes(&[("/v1/chat/completions", &judged)]).url();
    let audio = common::Fake::routes(&[
        ("/health", r#"{"status":"ok"}"#),
        (
            "/v1/models",
            r#"{"data":[{"id":"index-tts2","family":"index_tts2","task":"clon"},{"id":"qwen3-asr","family":"nemotron","task":"asr"},{"id":"sortformer-diar","family":"sortformer","task":"diar"},{"id":"bs-roformer","family":"roformer","task":"sep"},{"id":"qwen3-aligner","family":"qwen3","task":"align"}]}"#,
        ),
    ])
    .url();
    let paths = naivepost::settings::from_environment().expect("a settings folder");
    let mut conf = naivepost::settings::Conf::default();
    conf.model = "probe-model".to_string();
    conf.server = llm.clone();
    conf.audio_server = audio.clone();
    naivepost::settings::save(&paths, &conf).expect("the conf writes");
    common::one_app_round(move |app| {
        let model = naivepost::project::load(&common::fixture_dir()).expect("fixture loads");
        let window = ui::build_window(app, &model, "Prepare");
        window.present();
        common::settle();
        ui::open_settings(&window, settings_probe::live_provider());
        assert!(ui::dialog_open(&window), "the dialog is open");

        // Each row through its own button.
        let (mark, said) = test_row(&window, "decision", "clef");
        assert_eq!(mark, "\u{2713}", "Decision: {said}");
        assert!(
            said.contains("judged two identical frames the same"),
            "{said}"
        );
        let (mark, said) = test_row(&window, "firefox", "off");
        assert_eq!(mark, "\u{2713}", "firefox off: {said}");
        assert!(said.contains("no web search"), "{said}");
        for (key, id) in [
            ("tts", "index-tts2"),
            ("asr", "qwen3-asr"),
            ("diar", "sortformer-diar"),
            ("sep", "bs-roformer"),
        ] {
            let (mark, said) = test_row(&window, key, id);
            assert_eq!(mark, "\u{2713}", "{key} serves {id} for its task: {said}");
        }
        let (mark, said) = test_row(&window, "aligner", "");
        assert_eq!(mark, "\u{2713}", "aligner: {said}");
        assert!(
            said.contains("qwen3-aligner"),
            "the served aligner is named: {said}"
        );
        // Timing check: `none` is a success that says nothing will be timed again.
        let (mark, said) = test_row(&window, "timing", "none");
        assert_eq!(mark, "\u{2713}", "timing none: {said}");
        assert!(said.contains("no timing check"), "{said}");

        // Test All with the live provider: every row answers (✓ or ✗), and each says so once in the log.
        let before = ui::window_logs().len();
        ui::test_button(&window, "all")
            .expect("Test All")
            .emit_clicked();
        assert!(
            naivepost::ui::settings::wait_for_tests(Duration::from_secs(120)),
            "every row answered"
        );
        common::settle();
        let verdicts = ui::window_logs()[before..]
            .iter()
            .filter(|line| line.starts_with(naivepost::checks::LOG_PREFIX))
            .count();
        assert_eq!(verdicts, 14, "all fourteen rows were tested and logged");
        for key in [
            "llm",
            "llm-vision",
            "decision",
            "ffmpeg",
            "firefox",
            "audio",
            "tts",
            "asr",
            "diar",
            "sep",
            "aligner",
            "timing",
            "sd",
            "video",
        ] {
            let mark = ui::badge(&window, key)
                .map(|b| b.text().to_string())
                .unwrap_or_default();
            assert!(
                mark == "\u{2713}" || mark == "\u{2717}",
                "{key} carries a verdict after Test All, got {mark:?}"
            );
        }

        // Each section's ⓘ opens its explanation.
        let dialog = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
            .find(|top| top.title().as_deref() == Some("Settings") && top.is_visible())
            .expect("the Settings window");
        for (key, _) in naivepost::ui::settings_info::SECTIONS {
            let info = find_in(dialog.upcast_ref(), &format!("settings-info-{key}"))
                .and_then(|widget| widget.downcast::<gtk::MenuButton>().ok())
                .unwrap_or_else(|| panic!("the {key} section has its ⓘ"));
            info.popup();
            common::settle();
            let popover = info.popover().expect("the ⓘ has a popover");
            assert!(
                popover.is_visible(),
                "a click on {key}'s ⓘ shows its explanation"
            );
            let words = find_in(popover.upcast_ref(), &format!("settings-info-text-{key}"))
                .and_then(|widget| widget.downcast::<gtk::Label>().ok())
                .expect("the explanation's label");
            assert_eq!(
                Some(words.text().as_str()),
                naivepost::ui::settings_info::explanation(key),
                "{key}'s ⓘ says its own section's text"
            );
            info.popdown();
        }
        RAN.store(true, Ordering::SeqCst);
        app.quit();
    });
    assert!(RAN.load(Ordering::SeqCst), "the round never ran");
}
