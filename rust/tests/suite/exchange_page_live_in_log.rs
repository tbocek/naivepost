//! §03-shell §7 — one real call through the patience door writes the page under `<session>/llm/`, logs its
//! lines through the shell's door, and the log's link line opens that file. The LLM is a loopback fake.

use crate::common;
use common::{fixture_dir, hold_last_window, release_last_window};

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::exchange_leg;
use naivepost::exchanges;
use naivepost::layout::Tree;
use naivepost::llm_retry_leg;
use naivepost::requests::Service;
use naivepost::requests::{Outcome, Request};
use naivepost::services::Endpoint;
use naivepost::startup;
use naivepost::ui;

/// One `activate`, one `#[test]`: this touches the process-wide cwd and the shell's shared log.
static GTK: std::sync::Once = std::sync::Once::new();
static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Pid and thread name: every binary of one `cargo test` run shares a pid.
fn root() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "np-exch-page-{}-{}",
        std::process::id(),
        std::thread::current()
            .name()
            .unwrap_or("round")
            .replace(':', "_")
    ));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("temp root created");
    dir
}

fn base(model: &str) -> Request {
    Request {
        started: String::new(),
        run: String::new(),
        step: "Describe".into(),
        job: String::new(),
        service: Service::Llm,
        model: model.into(),
        kind: "chat".into(),
        sent_bytes: None,
        images: None,
        received_bytes: None,
        tokens_in: None,
        tokens_out: None,
        wait_s: None,
        first_byte_s: None,
        on_wire_s: None,
        thinking_s: None,
        outcome: Outcome::Ok,
        attempt: 1,
    }
}

/// No `stream` key (absent means false), so the exchange is filed whole at the end.
fn ask_body(text: &str) -> String {
    serde_json::json!({
        "model": "qwen",
        "messages": [
            {"role": "system", "content": "You describe frames."},
            {"role": "user", "content": text},
        ],
        "enable_thinking": false,
        "temperature": 0.2,
    })
    .to_string()
}

fn answer(content: &str) -> String {
    serde_json::json!({
        "choices": [{"message": {"role": "assistant", "content": content}, "finish_reason": "stop"}],
    })
    .to_string()
}

fn answering(reply: &str) -> Endpoint {
    Endpoint {
        url: format!("{}/v1", common::Fake::start(vec![answer(reply)]).url()),
        key: String::new(),
    }
}

fn lines(view: &gtk::TextView) -> Vec<String> {
    let buffer = view.buffer();
    let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    text.lines().map(str::to_string).collect()
}

fn tagged(view: &gtk::TextView) -> Vec<i32> {
    let buffer = view.buffer();
    let tag = buffer
        .tag_table()
        .lookup("exchange-link")
        .expect("painting the link line draws its tag");
    (0..buffer.line_count())
        .filter_map(|line| {
            let iter = buffer.iter_at_line(line)?;
            iter.has_tag(&tag).then_some(line)
        })
        .collect()
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s8_a_live_call_writes_the_page_the_log_links_to() {
    // Pin the cwd first: the page and the link's click both resolve against the session folder it gives.
    let root = root();
    std::env::set_current_dir(&root).expect("cwd pinned to the temp root");
    GTK.call_once(|| {
        let tree = Tree::new(startup::session_dir(&std::env::current_dir().unwrap()))
            .expect("the session folder ends in .naivepost");
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(move |app| {
            let endpoint = answering("a terminal window");
            release_last_window();
            let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
            let window = ui::build_window(app, &model, "Prepare");
            window.present();
            hold_last_window(window.clone());
            let view = ui::log_view(&window).expect("the shell's log has a text view");

            exchange_leg::note_run_started();
            // Its log sink is the shell's own door, so the lines land in the window's log as a live run's do.
            llm_retry_leg::chat(
                "Describe",
                &tree,
                &base("qwen"),
                &endpoint,
                &ask_body("what is on screen?"),
                &|| false,
                &naivepost::ui::note_exchange_line,
            )
            .expect("the fake answers");

            let pages: Vec<String> = std::fs::read_dir(tree.llm_dir())
                .expect("the run wrote its llm/ folder")
                .map(|entry| {
                    entry
                        .expect("an entry")
                        .file_name()
                        .to_string_lossy()
                        .to_string()
                })
                .collect();
            assert_eq!(pages.len(), 1, "one page for the run: {pages:?}");
            let name = &pages[0];
            assert!(name.ends_with("-Describe.html"), "{name}");
            let stamp = name.trim_end_matches("-Describe.html");
            assert_eq!(stamp.len(), 11, "MMDD-HHMMSS: {name}");
            assert_eq!(&stamp[4..5], "-", "{name}");
            assert!(
                stamp[..4]
                    .chars()
                    .chain(stamp[5..].chars())
                    .all(|c| c.is_ascii_digit()),
                "{name}"
            );
            let html =
                std::fs::read_to_string(tree.llm_dir().join(name)).expect("the page reads back");
            assert!(html.contains("<h1>1. Describe</h1>"), "{html}");
            assert!(
                html.contains("qwen"),
                "the meta line names the model: {html}"
            );
            assert!(
                html.contains("execute"),
                "the body's thinking switch is off: {html}"
            );
            assert!(
                html.contains("a terminal window"),
                "the reply is on the page: {html}"
            );
            assert!(
                html.contains("You describe frames."),
                "the request is on the page: {html}"
            );

            // Counted from the end: the shell may have logged before the call.
            let said = lines(&view);
            let first = said.len() - 3;
            assert_eq!(
                said.iter()
                    .filter(|line| line.ends_with("of text and 0 image(s) went to the LLM"))
                    .count(),
                1,
                "the send line, said once when the request opened: {said:?}"
            );
            assert!(
                said[first + 1].contains("came back in"),
                "then the verdict line: {said:?}"
            );
            assert!(
                ui::log_level::body_of(&said[first + 2])
                    .trim_start()
                    .starts_with("the reply begins: a terminal window"),
                "and the preview closes the call: {said:?}"
            );
            // §1 draws each line without its `>>> ` marker, hence `body_of`.
            let binding = exchanges::link_line(&format!("{}/{}", exchanges::LLM_DIR, name));
            let link = ui::log_level::body_of(&binding).to_string();
            let links: Vec<usize> = said
                .iter()
                .enumerate()
                .filter_map(|(at, line)| (line == &link).then_some(at))
                .collect();
            assert_eq!(
                links.len(),
                1,
                "once per run, naming the page that exists: {said:?}"
            );
            let link_line = links[0] as i32;
            assert!(
                link_line <= first as i32,
                "the link belongs to this call's own opening, not to some later news: {said:?}"
            );
            assert_eq!(
                tagged(&view),
                vec![link_line],
                "and exactly that line is the link"
            );

            let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            let watched = opened.clone();
            let door = move |uri: &str| {
                watched.borrow_mut().push(uri.to_string());
                Ok(())
            };
            let uri = ui::log_link::activate_line(&view, link_line, &door)
                .expect("the run's page line opens");
            assert!(
                uri.ends_with(&format!("{}/{name}", exchanges::LLM_DIR)),
                "the link points at the page under the session: {uri}"
            );
            assert_eq!(
                *opened.borrow(),
                vec![uri.clone()],
                "one activation, one thing opened"
            );
            let target = std::path::Path::new(uri.strip_prefix("file://").expect("a file:// URI"));
            assert!(
                target.is_file(),
                "the line the log links to IS the file on disk: {}",
                target.display()
            );
            assert_eq!(
                target,
                tree.llm_dir().join(name).as_path(),
                "and it is the very page the call wrote"
            );

            exchange_leg::reset_run_for_test();
            window.close();
            RAN.store(true, std::sync::atomic::Ordering::SeqCst);
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
    assert!(
        RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the widget round never ran"
    );
}
