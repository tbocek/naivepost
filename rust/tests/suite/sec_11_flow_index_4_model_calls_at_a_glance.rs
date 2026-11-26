//! §11-flow-index#4 Model calls at a glance: the program computes its bill from the session it has
//! (`naivepost::ui::run_bill`), and the ▶ press and the policy derivation log it.

use crate::common::CallOf;
use crate::suite::captions_wire_harness as harness;

use crate::common;
use adw::prelude::*;
use common::{fixture_dir, settle, wait_until};
use gtk4 as gtk;
use harness::fixture as scenario;
use naivepost::project::{CutMode, MarkingPass, Project};
use naivepost::{cut_captions, model_calls, prepare, produce_subtitles, roles, run, ui};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};

static RAN_PREPARE_BILL: AtomicBool = AtomicBool::new(false);
static RAN_CUT_BILL: AtomicBool = AtomicBool::new(false);
static RAN_OTHER_ROWS: AtomicBool = AtomicBool::new(false);
static RAN_PREPARE_WIRE: AtomicBool = AtomicBool::new(false);
static RAN_SETUP_WIRE: AtomicBool = AtomicBool::new(false);

/// A `set_policy` tool call the derivation accepts, so the bill line lands after it.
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

fn button(window: &adw::ApplicationWindow, name: &str) -> gtk::Button {
    ui::line_step_button(window, name).unwrap_or_else(|| panic!("the shell carries {name}"))
}

/// S1 Prepare: each divisor is read through its owner, so a retuned parameter moves builder and bill together.
#[test]
fn sec_11_flow_index_4_model_calls_at_a_glance_s1_prepare_divides_by_its_owners_numbers() {
    let frames = 40;
    let lines = 100;
    let s = model_calls::prepare(frames, lines, MarkingPass::Retakes, 0);
    assert_eq!(s.stage, model_calls::Stage::Prepare);
    let describe = s.of("describe").expect("footage gets described");
    assert_eq!(
        describe.calls,
        roles::vision_batches(frames),
        "describe ×(frames/4)"
    );
    assert_eq!(describe.calls, 10, "40 frames four to a call");
    assert!(describe.cached, "§4 marks the Prepare row cached");
    let fix = s.of("fix").expect("lines get fixed");
    assert_eq!(fix.calls, prepare::fixer_calls(lines), "fix ×(lines/25)");
    assert_eq!(fix.calls, 4, "100 lines 25 to a block");
    let retake = s.of("retake").expect("markingPass retakes");
    assert_eq!(
        retake.calls,
        roles::RETAKE_RUNS_POOLED as usize,
        "retake ×3"
    );
    assert!(
        s.of("textedit").is_none(),
        "the table says \"or\": one marking pass"
    );
    let joined = model_calls::prepare(8, 50, MarkingPass::Joins, 7);
    assert_eq!(joined.of("textedit").expect("joins runs textedit").calls, 7);
    assert!(joined.of("retake").is_none());
    let line = s.one_line();
    assert!(line.contains("describe \u{d7}10"), "{line}");
    assert!(line.contains("fix \u{d7}4"), "{line}");
    assert!(line.contains("retake \u{d7}3"), "{line}");
    RAN_PREPARE_BILL.store(true, Ordering::SeqCst);
}

/// S2 Cut: `cut ×1 (+web) · captions ×(clips/5) · speed ×1 · effects ×1`.
#[test]
fn sec_11_flow_index_4_model_calls_at_a_glance_s2_cut_asks_the_model_only_under_cutmode_and_per_switch(
) {
    let clips = 12;
    let all_on = model_calls::cut(clips, CutMode::Model, true, true, true);
    let cut = all_on.of("cut").expect("cutMode model asks the cut model");
    assert_eq!(cut.calls, 1, "cut \u{d7}1");
    assert!(cut.web, "§2 gives the cut job the web tools");
    let captions = all_on.of("captions").expect("captionsPass on");
    assert_eq!(
        captions.calls,
        cut_captions::batches(clips).len(),
        "captions \u{d7}(clips/{})",
        cut_captions::BATCH
    );
    assert_eq!(captions.calls, 3, "12 clips five to a batch");
    assert_eq!(all_on.of("speed").expect("speedPass on").calls, 1);
    assert_eq!(all_on.of("effects").expect("decorationsPass on").calls, 1);

    // Under Words the timeline comes from the marked text: nobody is asked.
    let words = model_calls::cut(clips, CutMode::Words, true, true, true);
    assert!(
        words.of("cut").is_none(),
        "no cut model under cutMode words"
    );
    assert!(
        words.of("captions").is_some(),
        "the passes are their own decision"
    );

    for (off, model) in [
        ("captionsPass", "captions"),
        ("speedPass", "speed"),
        ("decorationsPass", "effects"),
    ] {
        let (c, s, e) = (model != "captions", model != "speed", model != "effects");
        let one_off = model_calls::cut(clips, CutMode::Model, c, s, e);
        assert!(
            one_off.of(model).is_none(),
            "{off} off leaves no {model} row"
        );
        assert_eq!(
            one_off.calls.len(),
            3,
            "{off} off hides exactly its own row"
        );
    }
    RAN_CUT_BILL.store(true, Ordering::SeqCst);
}

/// S3: TTS counted separately, sd.cpp only for a wanted thumbnail, translate ×(languages × batches), setup ×1.
#[test]
fn sec_11_flow_index_4_model_calls_at_a_glance_s3_narrate_produce_and_setup_rows() {
    let narrate = model_calls::narrate(6);
    assert_eq!(narrate.of("narrate").expect("narrate \u{d7}1").calls, 1);
    assert!(
        narrate.of("narrate").unwrap().web,
        "§2 gives narrate the web tools"
    );
    assert_eq!(
        narrate.of("tts").expect("TTS \u{d7}(lines)").calls,
        6,
        "one voice call per line"
    );
    assert!(
        !narrate.of("narrate").unwrap().cached,
        "a rewrite is not replayed from cache"
    );

    let produce = model_calls::produce("a bold title card", false, 30, 2);
    assert_eq!(produce.of("youtube").expect("youtube \u{d7}1").calls, 1);
    assert!(
        produce.of("youtube").unwrap().web,
        "the upload text gets the web tools"
    );
    assert_eq!(
        produce
            .of("sd.cpp")
            .expect("an instruction and no frame draws")
            .calls,
        1
    );
    assert_eq!(
        produce.of("translate").expect("two languages").calls,
        produce_subtitles::batches(30).len() * 2,
        "translate \u{d7}(languages \u{d7} batches)"
    );
    assert!(
        model_calls::produce("", false, 30, 2)
            .of("sd.cpp")
            .is_none(),
        "no instruction, no draw"
    );
    assert!(
        model_calls::produce("card", true, 30, 2)
            .of("sd.cpp")
            .is_none(),
        "a named frame needs no server"
    );
    // No ticked language: a zero translate row, which `Call::line` renders as nothing.
    let none = model_calls::produce("card", false, 30, 0);
    assert_eq!(
        none.of("translate").map(|call| call.calls),
        Some(0),
        "no language asks for nothing"
    );
    assert!(
        !none.one_line().contains("translate"),
        "{}",
        none.one_line()
    );

    let setup = model_calls::setup();
    assert_eq!(setup.calls.len(), 1, "Setup is one row");
    assert_eq!(setup.of("policy").expect("policy \u{d7}1").calls, 1);
    assert_eq!(setup.one_line(), "policy \u{d7}1", "exactly §4's cell");
    assert_eq!(
        ui::run_bill::setup_line(),
        "Setup: policy \u{d7}1",
        "and the log line wraps it"
    );
    RAN_OTHER_ROWS.store(true, Ordering::SeqCst);
}

/// S4: the run bar's ▶ on Prepare logs this session's bill before the stages run.
/// One scenario per binary, so both checks share this process-wide root.
fn check_prepare_press_logs_its_bill(app: &adw::Application) {
    let _scenario = scenario("s4-bill-wire");
    // F1.1's preflight runs first, so the press needs an audio.cpp serving ASR and diarization.
    crate::common::serve_fake_audio();
    let project = naivepost::project::load(&fixture_dir()).expect("the fixture loads");
    assert!(
        !project.sources.is_empty(),
        "the fixture must carry sources or Prepare refuses before the bar opens"
    );
    // Two frames and 26 transcript lines where `prepare::count` looks, so the bill is not a row of zeros.
    let dir = naivepost::startup::session_dir(&std::env::current_dir().expect("a cwd"));
    std::fs::create_dir_all(&dir).expect("the session folder");
    let tree = naivepost::layout::Tree::new(&dir).expect("a .naivepost folder");
    let lane = project
        .sources
        .iter()
        .find(|source| source.footage)
        .map(|source| {
            source
                .path
                .rsplit('/')
                .next()
                .unwrap_or(&source.path)
                .split('.')
                .next()
                .unwrap_or("lane")
                .to_string()
        })
        .expect("the fixture has footage");
    let frames = tree.frames_dir(&lane);
    std::fs::create_dir_all(&frames).expect("the frames folder");
    for at in 0..2 {
        std::fs::write(frames.join(format!("frame-{at}.jpg")), b"jpeg-not-really")
            .expect("a frame");
    }
    let transcript = tree.transcript_tsv(&lane);
    if let Some(parent) = transcript.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    std::fs::write(&transcript, vec!["0.0\t1.0\tword\t0\n"; 26].join("")).expect("a transcript");

    let window = ui::build_window(app, &project, "Prepare");
    window.present();
    settle();
    let play = ui::play_button(&window).expect("the run bar has a \u{25b6}");
    play.emit_by_name::<()>("clicked", &[]);
    wait_until("the Prepare bill line reached the log", || {
        ui::window_logs()
            .iter()
            .any(|line| line.starts_with("Prepare: ") && line.contains("describe \u{d7}"))
    });
    let line = ui::window_logs()
        .into_iter()
        .find(|line| line.starts_with("Prepare: "))
        .expect("the bill line");
    // 2 frames at 4 a call is one vision request; 26 lines at 25 a block is two fixer requests.
    assert!(line.contains("describe \u{d7}1"), "{line}");
    assert!(line.contains("fix \u{d7}2"), "{line}");
    assert!(
        line.contains("retake \u{d7}3") || line.contains("textedit \u{d7}"),
        "the marking row follows P.policy.markingPass: {line}"
    );
    let bill = ui::run_bill::summary_for(run::Step::Prepare).expect("every step bills something");
    assert_eq!(bill.stage, model_calls::Stage::Prepare);
    window.close();
    RAN_PREPARE_WIRE.store(true, Ordering::SeqCst);
}

/// S5: §4's Setup row (`policy ×1`) reaches the log of a live window.
fn check_info_button_logs_the_setup_row(app: &adw::Application) {
    // Same root as the Prepare press: only the LLM address is added, leaving its audio.cpp standing.
    let llm = common::Fake::start(vec![set_policy_call("cutMode", "words")]);
    common::point_llm_at(&llm.url());
    let project = naivepost::project::load(&fixture_dir()).expect("the fixture loads");
    let window = ui::build_window(app, &project, "Prepare");
    window.present();
    settle();
    // The Setup bill is said by the derivation a typed context sets off (F0.7's debounce); ⓘ adds no line.
    let before = ui::window_logs().len();
    button(&window, "tab-info-button").emit_by_name::<()>("clicked", &[]);
    settle();
    assert_eq!(
        ui::window_logs().len(),
        before,
        "the ⓘ says nothing in the log: its whole job is its tooltip"
    );
    assert!(
        button(&window, "tab-info-button")
            .tooltip_text()
            .is_some_and(|tip| !tip.is_empty()),
        "and it carries the shown tab's help as its tooltip"
    );
    ui::set_session_context("cut on the words, not the model");
    wait_until("the Setup bill line reached the log", || {
        ui::window_logs()
            .iter()
            .any(|line| line.contains("policy \u{d7}1"))
    });
    // The bill line is the assertion; the request count is only reported, since a `cache/llm` hit (§6) or a
    // refusal the log names can leave it at 0.
    let asks = llm.seen().len();
    let tail: Vec<String> = ui::window_logs().iter().rev().take(4).cloned().collect();
    assert!(
        asks <= 1,
        "the Setup row describes at most one policy call; {} arrived",
        asks
    );
    println!("policy asks seen: {asks}; log tail: {tail:?}");
    let line = ui::window_logs()
        .into_iter()
        .find(|line| line.contains("policy \u{d7}1"))
        .expect("the Setup bill line");
    assert!(line.starts_with("Setup:"), "{line}");
    window.close();
    RAN_SETUP_WIRE.store(true, Ordering::SeqCst);
}

fn window_round() {
    common::one_app_round(|app| {
        check_prepare_press_logs_its_bill(app);
        check_info_button_logs_the_setup_row(app);
    });
}

#[test]
fn sec_11_flow_index_4_model_calls_at_a_glance_s4_pressing_play_logs_the_steps_bill() {
    common::pin_private_cwd();
    window_round();
    assert!(
        RAN_PREPARE_WIRE.load(Ordering::SeqCst),
        "the Prepare bill-through-the-press check never ran"
    );
    assert!(
        RAN_SETUP_WIRE.load(Ordering::SeqCst),
        "the Setup bill check never ran"
    );
}

#[test]
fn sec_11_flow_index_4_model_calls_at_a_glance_rows_are_computed_by_the_program_too() {
    let project = Project::default();
    let prepare = ui::run_bill::bill_for(run::Step::Prepare, &project, None);
    assert_eq!(prepare.stage, model_calls::Stage::Prepare);
    // No session folder: only the marking pass can be non-zero, so the bill prints nothing, not "describe ×0".
    assert_eq!(
        ui::run_bill::models_of_for_test(prepare).unwrap(),
        vec!["retake"]
    );
    assert!(
        ui::run_bill::line_for(run::Step::Prepare).is_none()
            || ui::run_bill::summary_for(run::Step::Prepare).is_some(),
        "a step either bills something or says nothing"
    );
    let mut words_policy = naivepost::project::Policy::default();
    words_policy.cut_mode.value = CutMode::Words;
    let cut = ui::run_bill::bill_for(
        run::Step::Suggest,
        &Project {
            policy: words_policy,
            ..Default::default()
        },
        None,
    );
    assert!(
        cut.of("cut").is_none(),
        "a Words session bills no cut model"
    );
    assert_eq!(
        ui::run_bill::models_of_for_test(model_calls::narrate(0)).unwrap(),
        vec!["narrate"],
        "zero lines still means the writer is asked, not nobody"
    );
}
