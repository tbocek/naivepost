//! F5.7 "Where it runs" (spec/08-produce.md): a page press that asks a model walks on a worker. The press
//! comes back at once with its button greyed (its busy face), a second press while it walks is ignored, and
//! the model's answer lands on the status line when the walk does (§03-shell §1). The first rewrite waited
//! for the model inside the click.
//!
//! The model is a loopback fake the settings name, slow on purpose: a press that waited for it inline could
//! not come back in time.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use adw::prelude::*;

use naivepost::cut::{Cut, Seg};
use naivepost::layout::Tree;
use naivepost::produce_runs;
use naivepost::settings::{self, Conf};
use naivepost::ui;

use crate::common;

static RAN: AtomicBool = AtomicBool::new(false);

const MODEL: &str = "f57-where-model";

/// The three answers ↻ suggest rewrites, as the model labels them.
const THREE_ANSWERS: &str = "TITLE: a title from the model\nTHUMBNAIL: an instruction from the \
model\nThe model also wrote this paragraph about the video.";

/// How long the fake model takes to answer: long beside a press's own work.
const SLOW: Duration = Duration::from_millis(1500);

/// How long the press may take to come back.
const PRESS_LIMIT: Duration = Duration::from_millis(600);

/// A loopback chat server that answers every request with [`THREE_ANSWERS`] after [`SLOW`].
fn slow_model() -> common::Fake {
    let body = serde_json::json!({
        "choices": [{ "message": { "content": THREE_ANSWERS }, "finish_reason": "stop" }]
    })
    .to_string();
    common::Fake::start(vec![common::Reply::ok(body).after(SLOW)])
}

/// A port nothing listens on, for sd.cpp: no leg waits on a connect.
fn dead_address() -> String {
    "http://127.0.0.1:1".to_string()
}

/// Pin cwd into a folder of our own, point the settings at `server`, and lay down the plain picture a
/// re-word prints onto.
fn scenario(server: &str) -> Tree {
    let root = common::temp_dir_created("f57-where");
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
    let plain = tree.thumbnail_plain_png();
    std::fs::create_dir_all(plain.parent().expect("the publish folder")).ok();
    naivepost::produce_upload_print::flat_png_for_test(&plain, 320, 180, 0.3)
        .expect("a flat base for the print pass");
    tree
}

#[test]
fn f5_7_where_it_runs_a_press_returns_busy_then_lands() {
    common::one_app_round(|app| {
        let llm = slow_model();
        let _tree = scenario(&llm.url());
        let model = naivepost::project::load(&common::fixture_dir()).expect("fixture loads");
        let window = ui::build_window(app, &model, naivepost::shell::Page::Produce.label());
        window.present();
        common::settle();
        ui::seed_review_cut(&Cut {
            segs: vec![
                Seg {
                    s: 0.0,
                    e: 15.0,
                    ..Default::default()
                },
                Seg {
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
        page.thumb_title = "other words on the picture".to_string();
        page.title = "a title already on the page".to_string();
        ui::produce_page::set_state(page);
        ui::produce_page::refresh(&window);
        common::settle();

        let button = ui::line_step_button(&window, "title-suggest")
            .expect("§1 item 8 drew a widget named `title-suggest`");
        let mark = ui::window_logs().len();
        let pressed = Instant::now();
        button.emit_by_name::<()>("clicked", &[]);
        let took = pressed.elapsed();
        assert!(
            took < PRESS_LIMIT,
            "↻ suggest came back after {took:?}: it waited for the model inside the click"
        );
        assert!(
            !button.is_sensitive(),
            "the press shows it is busy while the model is asked"
        );
        assert_ne!(
            common::status_text(&window),
            produce_runs::REWORD_DONE,
            "the done sentence waits for the model's answer"
        );
        // A second press while the first walks is ignored: one question, one answer.
        button.emit_by_name::<()>("clicked", &[]);

        assert!(
            ui::background::settle_for_test(Duration::from_secs(120)),
            "the press's worker answered"
        );
        assert_eq!(
            common::status_text(&window),
            produce_runs::REWORD_DONE,
            "the model's answer lands on the status line when the walk does"
        );
        assert!(button.is_sensitive(), "and the button is pressable again");
        let page = ui::produce_page::read_state();
        assert_eq!(
            page.title, "a title from the model",
            "the answer reached the page"
        );
        assert_eq!(
            page.thumb_title, "a title from the model",
            "the new title replaces the line on the picture, whatever it said"
        );
        assert_eq!(
            page.description,
            "The model also wrote this paragraph about the video."
        );
        assert_eq!(
            page.instruction, "an instruction already on the page",
            "the press leaves the instruction alone, whatever the answer named"
        );
        let saved = naivepost::publish::load(&_tree).expect("the record was written");
        assert_eq!(
            saved.title, "a title from the model",
            "and the record on disk"
        );
        assert!(
            !llm.seen().is_empty(),
            "the model the settings name was asked"
        );
        let opened = ui::window_logs()[mark..]
            .iter()
            .filter(|line| line.contains(produce_runs::REWORD_LOG))
            .count();
        assert_eq!(
            opened, 1,
            "the press made while the first one walked was ignored: one re-word opened"
        );

        // ↻ over the thumbnail with the drawing server down: the chosen picture stays chosen.
        let mut page = ui::produce_page::read_state();
        page.own = true;
        page.frames = vec!["frame:3.0".to_string()];
        ui::produce_page::set_state(page);
        let redraw = ui::line_step_button(&window, "thumbnail-redraw").expect("§1 item 6");
        redraw.emit_by_name::<()>("clicked", &[]);
        assert!(ui::background::settle_for_test(Duration::from_secs(120)));
        assert!(
            common::status_text(&window).starts_with("the thumbnail failed"),
            "{}",
            common::status_text(&window)
        );
        assert!(
            ui::produce_page::read_state().own,
            "the page keeps its choice"
        );
        assert!(
            naivepost::publish::load(&_tree).expect("the record").own,
            "and so does the record"
        );
        RAN.store(true, Ordering::SeqCst);
        window.close();
        common::settle();
    });
    assert!(RAN.load(Ordering::SeqCst), "the press check never ran");
}
