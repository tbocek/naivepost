//! §03-shell.md F0.13 Tests — through the widgets. The pass rules themselves are checked in
//! `tests/suite/settings_tests.rs` against [`naivepost::checks`]; what these three assert is that a real
//! click on a named button reads the box beside it, paints its badge with the verdict as tooltip,
//! and mirrors the line into both logs (spec/03-shell.md §5).
//!
//! No server, binary or file is touched: each check installs a canned answer provider before it
//! clicks, so the dialog's probe is whatever this test says it was. That is also how S1 proves the
//! press tested the *typed* value rather than the file behind it, which lags by
//! [`naivepost::checks::CONF_SAVE_WAIT`].

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common;
use adw::prelude::*;
use common::{fixture_dir, settle};
use gtk4 as gtk;
use naivepost::checks;
use naivepost::ui;
use naivepost::ui::settings;
use naivepost::ui::settings::Provider;

/// One running GTK application for this test binary — the same single-main-loop arrangement
/// `tests/suite/add_sources_widgets.rs` needs for the same reason: all three checks run in one
/// `connect_activate`, and each records that it got that far, so a check that never happened is a
/// failure rather than a quiet pass. GTK's main loop may only be started by the thread that will
/// run it, which is why the checks share one application.
fn window_round() {
    common::one_app_round(|app| {
        check_press_reads_the_typed_value(app);
        RAN_TYPED.store(true, Ordering::SeqCst);
        check_failure_keeps_its_reason(app);
        RAN_FAILED.store(true, Ordering::SeqCst);
        check_test_all_reports_every_kind(app);
        RAN_ALL.store(true, Ordering::SeqCst);
        check_fetch_and_use(app);
        RAN_FETCH.store(true, Ordering::SeqCst);
        check_a_running_test_leaves_the_window_live(app);
        RAN_LIVE.store(true, Ordering::SeqCst);
    });
}

static RAN_TYPED: AtomicBool = AtomicBool::new(false);
static RAN_LIVE: AtomicBool = AtomicBool::new(false);
static RAN_FAILED: AtomicBool = AtomicBool::new(false);
static RAN_ALL: AtomicBool = AtomicBool::new(false);
static RAN_FETCH: AtomicBool = AtomicBool::new(false);

/// A provider whose every answer echoes what was typed, so a press that tested anything other than
/// the box's own text shows up as a wrong verdict string.
fn echoing() -> Provider {
    std::sync::Arc::new(|_key, typed| Ok(format!("{typed} answered")))
}

/// A provider that fails one chosen key and passes the rest.
fn one_failure(fails: &'static str, reason: &'static str) -> Provider {
    std::sync::Arc::new(move |key, _| {
        if key == fails {
            Err(reason.to_string())
        } else {
            Ok(format!("{key} is fine"))
        }
    })
}

/// Open the dialog over `window` answering from `provider`.
///
/// The gear's own press already opened one dialog wired to `no_probe`; opening again pushes a second
/// onto the thread-local stack, and every accessor resolves against the LAST one — so the canned
/// dialog supersedes the unwired one rather than replacing it. Deliberate: the gear has to stay
/// wired to something when nothing else is available, and a headless test cannot answer a chooser.
fn open_canned(window: &adw::ApplicationWindow, provider: Provider) {
    ui::open_settings(window, provider);
    assert!(ui::dialog_open(window), "the settings dialog is open");
}

/// A named widget inside the open dialog (Fetch / Use are not per-row Test buttons, so they carry no
/// `test-<key>-button` name and come from the dialog's own tree).
fn settings_button_named(window: &adw::ApplicationWindow, name: &str) -> gtk::Button {
    find_dialog_widget(window, name)
        .and_then(|w| w.downcast::<gtk::Button>().ok())
        .unwrap_or_else(|| panic!("the settings dialog carries a button named {name}"))
}

/// The DropDown that lists what the last Fetch returned. Not a Button, so it comes straight from the
/// walk rather than through `settings_button_named`.
fn settings_dropdown(window: &adw::ApplicationWindow, name: &str) -> gtk::DropDown {
    find_dialog_widget(window, name)
        .and_then(|w| w.downcast::<gtk::DropDown>().ok())
        .unwrap_or_else(|| panic!("the settings dialog carries a dropdown named {name}"))
}

/// The open dialog's window — its own top-level, not a child of the main window.
fn open_settings_dialog() -> Option<adw::Window> {
    settings::open_settings_window()
}

/// A named widget inside the open dialog, whatever its type — `model-list` is a DropDown, Fetch and
/// Use are Buttons, so the walk cannot hand back a `gtk::Button` for every name.
fn find_dialog_widget(_window: &adw::ApplicationWindow, name: &str) -> Option<gtk::Widget> {
    open_settings_dialog().and_then(|dialog| walk(dialog.upcast_ref(), name))
}

fn walk(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if root.widget_name() == name {
        return Some(root.clone());
    }
    for child in root.observe_children().iter::<glib::Object>() {
        let Ok(child) = child else { continue };
        let Ok(widget) = child.downcast::<gtk::Widget>() else {
            continue;
        };
        if let Some(found) = walk(&widget, name) {
            return Some(found);
        }
    }
    None
}

/// The badge's MARK for a key — the ✓ / … / ✗ glyph `paint_badge` sets.
fn badge_mark(window: &adw::ApplicationWindow, key: &str) -> String {
    ui::badge(window, key)
        .unwrap_or_else(|| panic!("a badge for {key}"))
        .text()
        .to_string()
}

/// The badge's TOOLTIP for a key, which is where §5 puts the verdict sentence itself.
fn badge_text(window: &adw::ApplicationWindow, key: &str) -> String {
    ui::badge(window, key)
        .unwrap_or_else(|| panic!("a badge for {key}"))
        .tooltip_text()
        .map(|text| text.to_string())
        .unwrap_or_default()
}

/// S1 through the widgets: the press takes the value in the box, not the value in the file.
fn check_press_reads_the_typed_value(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();

    // The header bar carries the gear at all — without it there is no way to reach the dialog.
    let gear = ui::settings_button(&window).expect("the header bar has a Settings button");
    gear.emit_clicked();
    assert!(
        ui::dialog_open(&window),
        "clicking the gear opens the dialog"
    );

    // A fresh dialog per check: the accessors resolve against the LAST dialog opened, so each check
    // installs its own provider this way rather than sharing one across all three.
    // The gear's own dialog is wired to the LIVE provider — a real session has one, and there is no
    // headless stand-in for a chooser — so a press on it now travels the wire instead of answering
    // "nothing wired". What still has to be loud is that nothing came back: a name PATH does not have
    // names no binary, so the row refuses with its own reason rather than showing a ✓ nobody probed for.
    // (An EMPTY box is `ffmpeg` on PATH, §5, which this machine may well have.)
    ui::entry(&window, "ffmpeg")
        .expect("the ffmpeg row has its value box")
        .set_text("no-such-ffmpeg-here");
    ui::test_button(&window, "ffmpeg")
        .expect("the ffmpeg row has a Test button")
        .emit_clicked();
    crate::common::settle();
    let unwired = last_log();
    assert!(
        !unwired.contains("✓")
            && (unwired.contains("nothing wired") || unwired.contains("not on PATH")),
        "S1: a probe that cannot answer fails loudly, got {unwired:?}"
    );

    open_canned(&window, echoing());
    let typed = "/opt/ffmpeg/ffmpeg";
    // One key throughout: `wire_buttons` pairs `entry-ffmpeg` with `badge-ffmpeg` and
    // `test-ffmpeg-button`, so typing into that box is what the press reads back.
    ui::entry(&window, "ffmpeg")
        .expect("the ffmpeg row has its value box")
        .set_text(typed);
    // The person opened the dialog's log: a passing verdict leaves it open (2026-11-21: folded it shut).
    fn walk(node: &gtk4::Widget, name: &str) -> Option<gtk4::Widget> {
        if node.widget_name() == name {
            return Some(node.clone());
        }
        let mut child = node.first_child();
        while let Some(kid) = child {
            if let Some(found) = walk(&kid, name) {
                return Some(found);
            }
            child = kid.next_sibling();
        }
        None
    }
    let log = gtk4::Window::list_toplevels()
        .into_iter()
        .find_map(|top| walk(&top, "settings-log-expander"))
        .and_then(|w| w.downcast::<gtk4::Expander>().ok())
        .expect("the dialog's log");
    log.set_expanded(true);
    ui::test_button(&window, "ffmpeg")
        .expect("the ffmpeg row has a Test button")
        .emit_clicked();
    crate::common::settle();
    assert!(
        ui::dialog_log_open(),
        "a passing Test does not fold the log the person opened"
    );

    let badge = ui::badge(&window, "ffmpeg").expect("the ffmpeg row has a badge");
    assert_eq!(
        badge.text().as_str(),
        "\u{2713}",
        "a passing probe marks \u{2713}"
    );
    assert_eq!(
        badge.tooltip_text().as_deref(),
        Some(format!("{typed} answered").as_str()),
        "S1: the tooltip is the verdict, and the verdict names the TYPED path"
    );
    assert_eq!(
        last_log(),
        format!("{} ffmpeg: {typed} answered", checks::LOG_PREFIX),
        "S1: the verdict is mirrored into the main log under settings'"
    );
}

/// S2 through the widgets: ✗ keeps its reason, and the first failure opens the dialog's log.
fn check_failure_keeps_its_reason(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    open_canned(&window, one_failure("ffmpeg", "not on PATH"));

    ui::test_button(&window, "ffmpeg")
        .expect("the ffmpeg row has a Test button")
        .emit_clicked();
    crate::common::settle();

    let badge = ui::badge(&window, "ffmpeg").expect("the ffmpeg row has a badge");
    assert_eq!(
        badge.text().as_str(),
        "\u{2717}",
        "a failing probe marks \u{2717}"
    );
    assert_eq!(
        badge.tooltip_text().as_deref(),
        Some("not on PATH"),
        "S2: the mark says the row failed, the tooltip says why"
    );
    // Compared against checks' own rendering so the `--` shape of a failure is pinned by `checks`,
    // not copied into this file where it could drift.
    assert_eq!(
        last_log(),
        checks::log_line("ffmpeg", &Err("not on PATH".to_string())),
        "S2: the failure reaches the main log with its reason intact"
    );
    assert!(
        ui::dialog_log_open(),
        "S2: the first failure opens the dialog's own log and it stays open"
    );
    assert!(
        ui::dialog_log().contains("ffmpeg"),
        "S2: the dialog's log holds the row that failed"
    );
}

/// "Test All" through the widgets: every row with a Test button (§5: "Test All runs every test"), each line
/// once. The rows run side by side, so the lines land in the order they finish, not the dialog's; and the rows
/// that are not the failing one still carry their own \u{2713}.
fn check_test_all_reports_every_kind(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    open_canned(
        &window,
        one_failure("llm-vision", "it is not seeing the image"),
    );

    let before = ui::window_logs().len();
    ui::test_button(&window, "all")
        .expect("the dialog has a Test All button")
        .emit_clicked();
    crate::common::settle();

    let logs = ui::window_logs();
    // The verdicts only: the dialog's 600 ms save ("settings saved to …") can land while the Tests run.
    let mine: Vec<&str> = logs[before..]
        .iter()
        .map(String::as_str)
        .filter(|line| !line.contains("settings saved to"))
        .collect();
    for line in &mine {
        assert!(
            line.starts_with(checks::LOG_PREFIX),
            "S13: every Test All line is mirrored under settings', got {line:?}"
        );
    }
    let rows = [
        "LLM:",
        "LLM vision --",
        "decision model:",
        "ffmpeg:",
        "firefox:",
        "audio.cpp:",
        "TTS model:",
        "ASR model:",
        "diarization model:",
        "separation model:",
        "forced aligner:",
        "timing check:",
        "sd.cpp:",
        "video server:",
    ];
    assert_eq!(
        mine.len(),
        rows.len(),
        "S13: Test All reports all fourteen rows, got {mine:?}"
    );
    for row in rows {
        assert_eq!(
            mine.iter()
                .filter(|line| line.starts_with(&format!("{} {row}", checks::LOG_PREFIX)))
                .count(),
            1,
            "S13: {row} reported once in {mine:?}"
        );
    }
    // The kinds AFTER the failing one carry their own marks, which is what shows nothing short-
    // circuited. Read as (key, badge text) pairs so a missing badge names its own row rather than
    // aborting inside a shared `expect`.
    let marks: Vec<(String, String)> = [
        "llm", "ffmpeg", "firefox", "audio", "tts", "asr", "diar", "sep", "aligner", "sd",
    ]
    .iter()
    .map(|key| {
        let text = ui::badge(&window, key)
            .unwrap_or_else(|| panic!("S13: no badge-{key} on the dialog"))
            .text()
            .to_string();
        ((*key).to_string(), text)
    })
    .collect();
    let not_ok: Vec<&(String, String)> = marks
        .iter()
        .filter(|(_, text)| text != "\u{2713}")
        .collect();
    assert!(
        not_ok.is_empty(),
        "S13: rows after the failure were still tested and passed; off: {not_ok:?} (all: {marks:?})"
    );
    assert_eq!(
        ui::badge(&window, "llm-vision")
            .expect("badge")
            .text()
            .as_str(),
        "\u{2717}",
        "S13: the failing kind keeps its own cross"
    );
}

/// The most recent line the window logged. Shared thread-local, so callers take the tail rather than
/// scanning everything earlier checks put there.
fn last_log() -> String {
    common::last_log().expect("something was logged")
}

#[test]
fn f0_13_s11_a_press_reads_the_typed_value_and_marks_the_badge_through_the_widgets() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_TYPED.load(Ordering::SeqCst),
        "the typed-value check never ran"
    );
}

#[test]
fn f0_13_s12_a_failure_marks_the_cross_keeps_the_reason_and_opens_the_log() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_FAILED.load(Ordering::SeqCst),
        "the failure check never ran"
    );
}

#[test]
fn f0_13_s13_test_all_reports_every_kind_without_short_circuiting() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_ALL.load(Ordering::SeqCst),
        "the Test All check never ran"
    );
}

/// S5 through the widgets: Fetch models fills the dropdown from the server's listing and Use copies
/// the chosen id into Model. Both buttons exist on the dialog today; this is the wire that makes them
/// do what §5 says, checked against `model_list`'s own verdicts rather than a re-typed sentence.
fn check_fetch_and_use(app: &adw::Application) {
    use naivepost::ui::settings;
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    // A canned `/v1/models` body, shaped as an OpenAI-compatible server answers it.
    let body = r#"{"data":[{"id":"qwen2.5vl:7b"},{"id":"llama3.2:3b"}]}"#.to_string();
    let provider: Provider = std::sync::Arc::new(move |key, _| match key {
        settings::FETCH_KEY => Ok(body.clone()),
        _ => Ok(format!("{key} is fine")),
    });
    open_canned(&window, provider);

    let fetch = settings_button_named(&window, "fetch-models-button");
    fetch.emit_clicked();
    settle();

    let listed = settings::listed_models(&window);
    assert_eq!(
        listed,
        vec!["qwen2.5vl:7b".to_string(), "llama3.2:3b".to_string()],
        "the dropdown offers exactly what the server listed, in its order"
    );
    assert_eq!(
        badge_mark(&window, settings::FETCH_KEY),
        "\u{2713}",
        "a good listing marks the tick"
    );
    assert_eq!(
        badge_text(&window, settings::FETCH_KEY),
        "2 model(s) served",
        "// model_list::list_verdict, as the tooltip (§5)"
    );

    // Adopt the second id: select it in the widget, then press Use.
    let list = settings_dropdown(&window, "model-list");
    list.set_selected(1);
    let use_button = settings_button_named(&window, "use-model-button");
    use_button.emit_clicked();
    settle();

    assert_eq!(
        settings::entry(&window, "llm")
            .expect("the LLM model box")
            .text()
            .as_str(),
        "llama3.2:3b",
        "Use wrote the chosen id into Model (§9)"
    );
    assert_eq!(
        badge_mark(&window, settings::USE_KEY),
        "\u{2713}",
        "adopting a listed id marks the tick"
    );
    assert_eq!(
        badge_text(&window, settings::USE_KEY),
        "Model set to llama3.2:3b",
        "the verdict names what was written into Model"
    );

    // A refused fetch marks the cross and reaches the main log with the reason.
    let failing: Provider =
        std::sync::Arc::new(|_key, _| Err("connection refused on the typed address".to_string()));
    open_canned(&window, failing);
    settings_button_named(&window, "fetch-models-button").emit_clicked();
    settle();
    assert_eq!(
        badge_mark(&window, settings::FETCH_KEY),
        "\u{2717}",
        "a refused listing marks the cross"
    );
    assert!(
        last_log().contains("connection refused on the typed address"),
        "the reason is mirrored into the main log: {:?}",
        last_log()
    );
}

/// §5's "shows a spinner then ✓/✗", and the window stays live meanwhile: a probe that has not answered yet
/// (the provider holds its answer until this test releases it) leaves the press returned, the row's spinner
/// turning, and the main loop running. The first port ran the probe inside the click, so the window froze until
/// it answered and Test All froze it for minutes.
fn check_a_running_test_leaves_the_window_live(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    let release = std::sync::Arc::new(AtomicBool::new(false));
    let held = std::sync::Arc::clone(&release);
    open_canned(
        &window,
        std::sync::Arc::new(move |key, _| {
            while !held.load(Ordering::SeqCst) {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Ok(format!("{key} answered late"))
        }),
    );

    let pressed = std::time::Instant::now();
    ui::test_button(&window, "ffmpeg")
        .expect("the ffmpeg row has a Test button")
        .emit_clicked();
    assert!(
        pressed.elapsed() < std::time::Duration::from_secs(1),
        "§5: the press returns before the probe answers"
    );
    // The loop still turns: a timer armed now fires while the probe is held.
    let ticked = std::rc::Rc::new(std::cell::Cell::new(false));
    let tick = std::rc::Rc::clone(&ticked);
    glib::timeout_add_local_once(std::time::Duration::from_millis(30), move || tick.set(true));
    let context = glib::MainContext::default();
    let started = std::time::Instant::now();
    while !ticked.get() && started.elapsed() < std::time::Duration::from_secs(5) {
        context.iteration(false);
    }
    assert!(
        ticked.get(),
        "§5: the window keeps running while a Test is out"
    );
    let badge = ui::badge(&window, "ffmpeg").expect("the ffmpeg badge");
    let spinner = badge
        .prev_sibling()
        .expect("§5: the row has a spinner beside its badge");
    // The one that draws itself: GTK's own paints an icon current Adwaita icon themes do not ship, so it
    // turned without being seen (2026-11-13).
    assert_eq!(spinner.type_().name(), "AdwSpinner");
    assert!(
        spinner.is_visible() && spinner.width() > 0,
        "§5: the spinner turns while the Test runs"
    );
    assert_eq!(badge.text().as_str(), "", "no verdict yet");

    release.store(true, Ordering::SeqCst);
    crate::common::settle();
    assert_eq!(badge.text().as_str(), "\u{2713}", "then the verdict lands");
    assert!(!spinner.is_visible(), "and the spinner goes");
}

#[test]
fn f0_13_s11_a_running_test_shows_a_spinner_and_leaves_the_window_live() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_LIVE.load(Ordering::SeqCst),
        "the live-window check never ran"
    );
}
