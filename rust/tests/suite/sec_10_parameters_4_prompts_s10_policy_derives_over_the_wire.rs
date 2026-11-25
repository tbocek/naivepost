//! §10-parameters#4-prompts S10 over a socket: a ▶ press on a real window (F0.7's door) sends the shipped `policy`
//! prompt, thinking off, with `set_policy` offered, and the session policy takes the answer.

use crate::suite::captions_wire_harness as harness;

use crate::common;
use adw::prelude::*;
use common::{fixture_dir, settle};
use harness::*;
use naivepost::{prompts, ui};
use serde_json::json;

/// In the shape a real server answers a tool conversation with; arguments `tool:set_policy` accepts.
fn set_policy_call(field: &str, value: &str) -> String {
    json!({
        "choices": [{"message": {"content": null, "tool_calls": [{
            "id": "call_1",
            "type": "function",
            "function": {"name": "set_policy", "arguments": json!({
                "field": field, "value": value, "because": "the context said so"
            }).to_string()}
        }]}}]
    })
    .to_string()
}

/// ▶ refuses at F1.1's preflight without a live audio server; only `audio_server` moves, not `XDG_CONFIG_HOME`.
fn serve_audio() {
    let paths =
        naivepost::settings::from_environment().expect("the pinned settings folder resolves");
    let mut conf = naivepost::settings::read(&paths).expect("settings read back");
    conf.audio_server = common::fake_audio_server();
    naivepost::settings::save(&paths, &conf).expect("the conf points at the fake server");
}

/// The derivation lands on the main loop, so this waits for the context to be current; then ⏹ idles the bar.
fn press_play_and_wait(window: &adw::ApplicationWindow, context: &str) {
    ui::play_button(window)
        .expect("the run bar has a \u{25b6}")
        .emit_by_name::<()>("clicked", &[]);
    common::wait_until("the policy ask landed", || !ui::derive_owed(context));
    ui::stop_button(window)
        .expect("the run bar has a \u{23f9}")
        .emit_by_name::<()>("clicked", &[]);
    settle();
}

/// GTK's main loop runs only on the thread that started it, so every case runs inside one activate hook.
fn check_the_play_press_dials_the_policy_prompt(app: &adw::Application) {
    // The guard keeps the pinned folders alive until the test's end.
    let _fixture = fixture("s10-policy-wire");
    let llm = FakeLlm::start(vec![set_policy_call("cutMode", "words")]);
    let addr = point_at(&llm.url());
    serve_audio();

    let project = naivepost::project::load(&fixture_dir()).expect("the fixture loads");
    let window = ui::build_window(app, &project, "Prepare");
    window.present();
    settle();

    // Typed but never derived from: F0.7 derives on the next ▶.
    ui::set_session_context("cut on the words, not the model");
    assert!(
        ui::derive_owed("cut on the words, not the model"),
        "a fresh window has derived nothing"
    );
    let before = ui::window_policy::live_session_policy().cut_mode.value;

    press_play_and_wait(&window, "cut on the words, not the model");

    let seen = llm.next_seen();
    assert_eq!(
        seen.path, "/v1/chat/completions",
        "the derivation dialled the chat path at {addr}"
    );
    let sent: serde_json::Value = serde_json::from_str(&seen.body).expect("the ask sent JSON");
    // §4: policy is NOT one of the four thinking-on prompts.
    assert_eq!(
        sent["enable_thinking"],
        json!(false),
        "F0.7 S2 asks the policy prompt thinking-off"
    );
    assert_eq!(
        sent["chat_template_kwargs"]["enable_thinking"],
        json!(false),
        "both spellings of the switch must say off"
    );
    let body = sent.to_string();
    let shipped = prompts::shipped_text("policy").expect("the policy prompt ships");
    // A sentence from the shipped wording, so this asserts the file rode out rather than a paraphrase.
    let line: String = shipped
        .lines()
        .map(str::trim)
        .find(|l| l.len() > 24 && !l.starts_with('#') && !l.starts_with('-'))
        .expect("the shipped policy wording has a sentence to look for")
        .to_string();
    assert!(
        body.contains(&line),
        "the shipped policy wording went in the system message: {line:?}"
    );
    assert!(body.contains("set_policy"), "set_policy was offered");
    assert!(body.contains("get_context"), "get_context was offered");
    for tool in naivepost::tools::policy_tools() {
        assert!(
            body.contains(&format!("\"{}\"", tool.name())),
            "{tool:?} is one of the tools the request offers"
        );
    }
    assert!(
        seen.body.contains("cut on the words, not the model"),
        "the User Context rode out with the prompt"
    );
    let after = ui::window_policy::live_session_policy().cut_mode.value;
    assert_ne!(
        before, after,
        "the model's proposal landed in the session policy"
    );
    assert!(
        !ui::derive_owed("cut on the words, not the model"),
        "the tracker recorded the derivation, so the next press costs no wire"
    );
}

/// S11: the open project's profile section for `policy` (§03-shell §5b) is what the same live dial sends.
fn check_an_edited_policy_prompt_wins_on_the_wire(app: &adw::Application) {
    let marker = "FROM-THE-PROFILE: keep every cut on a word edge.";
    let paths =
        naivepost::settings::from_environment().expect("the pinned settings folder resolves");
    naivepost::profile::save(
        &paths,
        "Policy probe",
        &format!("A lecture.\n## policy\n{marker}\n"),
    )
    .expect("the profile is on this machine");

    // Reuses S10's pinned root (the env is process-wide); a new context keeps S10's cached round from answering.
    let llm = FakeLlm::start(vec![set_policy_call("captionsPass", "true")]);
    point_at(&llm.url());
    serve_audio();
    let project = naivepost::project::load(&fixture_dir()).expect("the fixture loads");
    let window = ui::build_window(app, &project, "Prepare");
    window.present();
    settle();
    let dir = naivepost::startup::open_dir();
    let mut on_disk = naivepost::project::load(&dir).unwrap_or_default();
    on_disk.profile = Some(naivepost::project::ProfileUse {
        name: "Policy probe".into(),
        values: Default::default(),
        ..Default::default()
    });
    naivepost::project::save(&on_disk, &dir).expect("the project names its profile");
    ui::session_handle().borrow_mut().profile = on_disk.profile.clone();
    ui::set_session_context("burn in captions for the whole film");
    press_play_and_wait(&window, "burn in captions for the whole film");

    let seen = llm.next_seen();
    assert!(
        seen.body.contains(marker),
        "the profile's policy section went out with the request"
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&seen.body).expect("JSON")["enable_thinking"],
        json!(false),
        "an edited wording does not change §4's thinking flag"
    );
    // The section IS the step's prompt for this project: the shipped wording is not sent beside it.
    let shipped = prompts::shipped_text("policy").expect("the policy prompt ships");
    let first_line = shipped.lines().next().expect("a first line");
    assert!(
        !seen.body.contains(&first_line.replace('"', "\\\"")),
        "the profile's section replaced the shipped policy wording"
    );
    // S1's default is already `true`: the model ORIGIN the proposal wrote proves it landed, not a value flip.
    let after = ui::window_policy::live_session_policy()
        .captions_pass
        .clone();
    assert_eq!(
        after.origin,
        naivepost::project::Origin::Model,
        "the model's proposal landed on this session (value {}), so the edited prompt was the one answered",
        after.value
    );
}

static RAN_S10: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RAN_S11: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn window_round() {
    common::one_app_round(|app| {
        check_the_play_press_dials_the_policy_prompt(app);
        RAN_S10.store(true, std::sync::atomic::Ordering::SeqCst);
        check_an_edited_policy_prompt_wins_on_the_wire(app);
        RAN_S11.store(true, std::sync::atomic::Ordering::SeqCst);
    });
}

#[test]
fn sec_10_parameters_4_prompts_s10_pressing_play_sends_the_policy_prompt_over_the_wire() {
    window_round();
    assert!(
        RAN_S10.load(std::sync::atomic::Ordering::SeqCst),
        "the wire check never ran"
    );
}

#[test]
fn sec_10_parameters_4_prompts_s11_an_edited_policy_prompt_is_the_one_sent() {
    window_round();
    assert!(
        RAN_S11.load(std::sync::atomic::Ordering::SeqCst),
        "the edited-wording check never ran"
    );
}
