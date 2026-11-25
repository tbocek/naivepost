//! §08-produce#1-screen **8** over the wire: ↻ suggest's proof is a request the fake LLM the settings name
//! received, and a down server gets an error naming it. Both stages share one activate (one settings file).

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use adw::prelude::*;
use gtk4 as gtk;

use naivepost::cut::Cut;
use naivepost::layout::Tree;
use naivepost::produce_runs;
use naivepost::settings::{self, Conf};
use naivepost::ui;

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window, settle};

const MODEL: &str = "sec08-suggest-model";

/// Only the first two carry a label: `peel` reads the unlabelled body as the description.
const THREE_ANSWERS: &str =
    "TITLE: a title from the model\nTHUMBNAIL: an instruction from the model and \
nor anything else\nThe model also wrote this paragraph about the video.";

/// Port 1: nothing listens there, so the press meets a real refused connection.
fn dead_address() -> String {
    "http://127.0.0.1:1".to_string()
}

/// The sd.cpp address names a dead port so no leg waits on a connect timeout.
fn scenario(tag: &str, server: &str) -> Tree {
    let root = std::env::temp_dir().join(format!("np-sec08-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scenario folder");
    std::env::set_current_dir(&root).expect("cwd pinned to the scenario");
    let config = root.join("config");
    let data = root.join("data");
    std::fs::create_dir_all(&config).expect("config folder");
    std::fs::create_dir_all(&data).expect("data folder");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", &config);
        std::env::set_var("XDG_DATA_HOME", &data);
    }
    let paths = settings::from_environment().expect("settings folder from the pinned env");
    let mut conf = Conf::default();
    conf.model = MODEL.to_string();
    conf.server = server.to_string();
    conf.sd_server = dead_address();
    settings::save(&paths, &conf).expect("settings written");
    let tree =
        Tree::new(naivepost::startup::session_dir(&root).as_path()).expect("a session folder");
    crate::common::project_dirs(&tree);
    tree
}

/// A press with no cut refuses before any call, so this lays a two-clip live cut and writes an instruction.
fn produce_page(app: &adw::Application) -> adw::ApplicationWindow {
    release_last_window();
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, naivepost::shell::Page::Produce.label());
    hold_last_window(window.clone());
    window.set_default_size(1280, 800);
    window.present();
    settle();
    ui::seed_review_cut(&Cut {
        segs: vec![
            naivepost::cut::Seg {
                s: 0.0,
                e: 15.0,
                ..Default::default()
            },
            naivepost::cut::Seg {
                s: 15.0,
                e: 30.0,
                ..Default::default()
            },
        ],
        aspect: "16:9".to_string(),
        ..Default::default()
    });
    let mut page = ui::produce_page::read_state();
    page.instruction = "an instruction already on the page".to_string();
    page.thumb_title = "a title already on the page".to_string();
    page.title = page.thumb_title.clone();
    ui::produce_page::set_state(page);
    ui::produce_page::refresh(&window);
    settle();
    window
}

fn press_suggest(window: &adw::ApplicationWindow) -> String {
    let button = ui::line_step_button(window, "title-suggest")
        .expect("§1 item 8 drew a widget named `title-suggest`");
    button.emit_by_name::<()>("clicked", &[]);
    // The press walks on a worker (§03-shell §1): its answer lands before anything is read.
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(120)),
        "the press's worker answered"
    );
    settle();
    ui::find_status(window.upcast_ref())
        .expect("the window has a status line")
        .text()
        .to_string()
}

fn log_mark() -> usize {
    ui::window_logs().len()
}

fn logs_since(mark: usize) -> Vec<String> {
    ui::window_logs()[mark..].to_vec()
}

fn published(tree: &Tree) -> naivepost::project::Publish {
    naivepost::publish::load(tree).expect("publish.json reads back")
}

static RAN_HTTP: AtomicBool = AtomicBool::new(false);
static RAN_DOWN: AtomicBool = AtomicBool::new(false);
static ARRIVALS: AtomicUsize = AtomicUsize::new(0);
/// One application per binary: a second `run_with_args` would trip GTK's single-main-context rule.
static ROUND_RUN: std::sync::Once = std::sync::Once::new();

fn run_the_round() {
    ROUND_RUN.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(round);
        app.run_with_args::<&str>(&[]);
    });
}

fn check_suggest_asks_the_model_over_http(app: &adw::Application) {
    let fake = common::Fake::chat(THREE_ANSWERS);
    let tree = scenario("suggest-http", &fake.url());
    // A re-word prints onto the picture that exists and refuses with none, so plant the base sd.cpp would leave.
    let plain = tree.thumbnail_plain_png();
    std::fs::create_dir_all(plain.parent().unwrap()).ok();
    naivepost::produce_upload_print::flat_png_for_test(&plain, 320, 180, 0.3)
        .expect("a flat base for the print pass");
    println!("scenario at {}", tree.dir().display());
    let conf = naivepost::settings::from_environment()
        .and_then(|p| naivepost::settings::read(&p).ok())
        .map(|c| format!("server={} model={}", c.server, c.model))
        .unwrap_or_default();
    println!("settings: {conf}");
    let window = produce_page(app);
    let mark = log_mark();
    let said = press_suggest(&window);
    common::wait_until("the fake LLM saw the request ↻ suggest sends", || {
        !fake.seen().is_empty()
    });
    let bodies = fake.seen();
    ARRIVALS.store(bodies.len(), Ordering::SeqCst);
    let body = &bodies.first().expect("one request arrived").body;
    assert!(
        body.contains(MODEL),
        "the request names the model the settings hold ({MODEL}): {body}"
    );
    assert!(
        body.contains(naivepost::produce_upload::BRIEF_HEAD),
        "the request carries the brief it built from the cut: {body}"
    );
    assert_eq!(
        said,
        produce_runs::REWORD_DONE,
        "the status line is the spec's done sentence"
    );
    let logged = logs_since(mark);
    assert!(
        logged.iter().any(|l| l.contains(produce_runs::REWORD_LOG)),
        "the opening line names the one call and its three answers: {logged:?}"
    );
    println!("press said: {said:?}");
    println!("log since mark: {logged:?}");
    // The tool loop may ask a further round to close the conversation, so this waits for at least one arrival.
    assert!(
        ARRIVALS.load(Ordering::SeqCst) >= 1,
        "the settings' server received no request from ↻ suggest"
    );
    assert!(
        ARRIVALS.load(Ordering::SeqCst) >= 1,
        "the settings' server was never dialled"
    );
    let state = ui::produce_page::read_state();
    let record = published(&tree);
    println!(
        "page after the press: title={:?} instruction={:?} description={:?}",
        state.title, state.instruction, state.description
    );
    println!(
        "record after the press: title={:?} prompt={:?} description={:?}",
        record.title, record.prompt, record.description
    );
    RAN_HTTP.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

fn check_a_down_model_names_the_server(app: &adw::Application) {
    let dead = dead_address();
    let tree = scenario("suggest-down", &dead);
    // The page's state is process-wide: seed this stage's own texts so "nothing rewritten" means this press's.
    let mut seed = ui::produce_page::read_state();
    seed.instruction = "the down-run instruction".to_string();
    seed.title = "the down-run title".to_string();
    ui::produce_page::set_state(seed);
    let window = produce_page(app);
    let before = ui::produce_page::read_state();
    let mark = log_mark();
    let said = press_suggest(&window);
    assert_eq!(
        said,
        naivepost::produce_runs::ending("the text", "", false, false),
        "a failed text run ends through the one failure sentence"
    );
    let logged = logs_since(mark);
    assert!(
        logged.iter().any(|l| l.contains(&dead)),
        "the log names the server that did not answer ({dead}): {logged:?}"
    );
    let after = ui::produce_page::read_state();
    assert_eq!(
        after.thumb_title, before.thumb_title,
        "a refused call rewrites nothing on the page"
    );
    assert_eq!(
        after.instruction, before.instruction,
        "nor the instruction, nor the description"
    );
    assert!(
        !Path::new(&tree.publish_json()).exists()
            || published(&tree).thumb_title == before.thumb_title,
        "and nothing was written to publish.json behind the failure"
    );
    RAN_DOWN.store(true, Ordering::SeqCst);
    window.close();
    settle();
}

fn round(app: &adw::Application) {
    check_suggest_asks_the_model_over_http(app);
    release_last_window();
    check_a_down_model_names_the_server(app);
    release_last_window();
}

#[test]
fn sec_08_produce_1_screen_s1_suggest_asks_the_model_over_http() {
    let _ = gtk::init();
    run_the_round();
    assert!(
        RAN_HTTP.load(Ordering::SeqCst),
        "the over-HTTP check never ran"
    );
    assert!(
        ARRIVALS.load(Ordering::SeqCst) >= 1,
        "↻ suggest dialled the settings' server at least once"
    );
    assert!(
        RAN_DOWN.load(Ordering::SeqCst),
        "the down-server check never ran"
    );
}
