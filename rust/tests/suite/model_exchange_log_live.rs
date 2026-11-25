//! §03-shell §7's live half: calls through the patience door fill `<project>/llm/` and the log's lines and link.
//! Each check pins its own cwd under a temp root named for itself (a pid-only root collides).

use crate::common;
use common::temp_dir_created as temp_dir;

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
use std::time::Duration;

fn root(tag: &str) -> std::path::PathBuf {
    temp_dir(&format!("f7-{}-{tag}", std::process::id()))
}

fn tree(tag: &str) -> Tree {
    Tree::new(root(tag).join("show.naivepost")).expect("a folder ending in .naivepost is a project")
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

/// A chat body as `llm_request::body` writes it: one system message, the thinking switch.
fn ask_body(text: &str, thinking: bool) -> String {
    ask_stream(text, thinking, false)
}

/// The same with §9 §1's `stream` switch, which decides whether §7's live page opens at all.
fn ask_stream(text: &str, thinking: bool, streaming: bool) -> String {
    let mut asked = serde_json::json!({
        "model": "qwen",
        "messages": [
            {"role": "system", "content": "You describe frames."},
            {"role": "user", "content": text},
        ],
        "enable_thinking": thinking,
        "temperature": 0.2,
    });
    // Absent means false, and `llm_request::body` omits it, so a non-streaming ask omits it too.
    if streaming {
        asked["stream"] = serde_json::json!(true);
    }
    asked.to_string()
}

fn answer(content: &str) -> String {
    serde_json::json!({
        "choices": [{"message": {"role": "assistant", "content": content}, "finish_reason": "stop"}],
    })
    .to_string()
}

fn sse(piece: &str) -> String {
    let payload = serde_json::json!({"choices": [{"delta": {"content": piece}}]}).to_string();
    format!("data: {payload}\n")
}

fn sse_stream(pieces: &[&str]) -> String {
    // `[DONE]` is written by the fake with the last piece (`SlowLlm::streaming`).
    pieces.iter().map(|piece| sse(piece)).collect::<String>()
}

/// One fake LLM answering each request with the next `(content type, body)` reply, then an empty answer.
fn fake_llm(replies: Vec<(String, String)>) -> common::Fake {
    common::Fake::start(
        replies
            .into_iter()
            .map(|(content_type, body)| common::Reply::ok(body).typed(&content_type))
            .chain([common::Reply::ok(answer(""))])
            .collect(),
    )
}

fn endpoint(fake: &common::Fake) -> Endpoint {
    Endpoint {
        url: format!("{}/v1", fake.url()),
        key: String::new(),
    }
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s8_a_real_call_leaves_its_page_and_its_two_lines() {
    let tree = tree("s8-real");
    let fake = fake_llm(vec![(
        "application/json".into(),
        answer("a terminal window"),
    )]);
    let body = ask_body("what is on screen?", false);
    let log = std::cell::RefCell::new(Vec::new());
    let sent = llm_retry_leg::chat(
        "Describe",
        &tree,
        &base("qwen"),
        &endpoint(&fake),
        &body,
        &|| false,
        &|line| log.borrow_mut().push(line.to_string()),
    )
    .expect("the fake answers");
    assert_eq!(sent.body, answer("a terminal window"));

    let pages: Vec<String> = std::fs::read_dir(tree.llm_dir())
        .expect("the run's llm/ folder")
        .filter_map(|entry| {
            entry
                .ok()
                .map(|e| e.file_name().to_string_lossy().to_string())
        })
        .collect();
    assert_eq!(pages.len(), 1, "one page for the run: {pages:?}");
    let name = &pages[0];
    assert!(name.ends_with("-Describe.html"), "{name}");
    let stamp = name.trim_end_matches("-Describe.html");
    // MMDD-HHMMSS in that order, and today's: a wrong calendar still gives an in-range month and day.
    assert_eq!(stamp.len(), 11, "{name}");
    assert_eq!(&stamp[4..5], "-", "{name}");
    assert!(
        stamp[..4]
            .chars()
            .chain(stamp[5..].chars())
            .all(|c| c.is_ascii_digit()),
        "{name}"
    );
    let today = naivepost::requests::format_started(
        naivepost::server_leg::epoch_ms(),
        naivepost::server_leg::local_offset_secs(),
    );
    assert_eq!(
        &stamp[..4],
        format!("{}{}", &today[5..7], &today[8..10]),
        "named for today, month first: {name} on {today}"
    );
    let (hour, minute, second): (u32, u32, u32) = (
        stamp[5..7].parse().expect("an hour"),
        stamp[7..9].parse().expect("a minute"),
        stamp[9..11].parse().expect("a second"),
    );
    assert!(hour < 24 && minute < 60 && second < 60, "{name}");

    let html = std::fs::read_to_string(tree.llm_dir().join(name)).expect("the page is readable");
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

    let said = log.borrow();
    assert!(
        said.iter()
            .any(|l| l == ">>> Describe: 0.2 kB of text and 0 image(s) went to the LLM")
            || said
                .iter()
                .any(|l| l.ends_with("of text and 0 image(s) went to the LLM")),
        "the send line: {said:?}"
    );
    assert!(
        said.iter()
            .any(|l| l.starts_with(">>>   this run's exchanges, images included: llm/")),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|l| l.starts_with(">>> Describe: ") && l.contains("came back in")),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|l| l.starts_with(">>>   the reply begins: a terminal window")),
        "{said:?}"
    );
    assert_eq!(
        said.iter()
            .filter(|l| l.contains("this run's exchanges"))
            .count(),
        1,
        "the link goes once per run: {said:?}"
    );
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s8_an_event_stream_reply_reaches_the_page_reassembled()
{
    // §9 §1: only a `text/event-stream` reply is a stream; chat asks read it whole, so it is filed in one write.
    let tree = tree("s8-stream");
    let stream = "data: {\"choices\":[{\"delta\":{\"content\":\"a term\"}}]}\n\
                  data: {\"choices\":[{\"delta\":{\"content\":\"inal window\"}}]}\n\
                  data: [DONE]\n\n";
    let fake = fake_llm(vec![("text/event-stream".into(), stream.into())]);
    let log = std::cell::RefCell::new(Vec::new());
    llm_retry_leg::chat(
        "Narrate",
        &tree,
        &base("qwen"),
        &endpoint(&fake),
        // §7 opens the live section when the request goes out, and only for a body that asked for a stream.
        &ask_stream("voice this", true, true),
        &|| false,
        &|line| log.borrow_mut().push(line.to_string()),
    )
    .expect("the fake answers in pieces");

    let name = std::fs::read_dir(tree.llm_dir())
        .expect("the run's llm/ folder")
        .next()
        .expect("one page")
        .unwrap()
        .file_name()
        .to_string_lossy()
        .to_string();
    assert!(name.ends_with("-Narrate.html"), "{name}");
    let html = std::fs::read_to_string(tree.llm_dir().join(name)).expect("the page");
    assert!(html.contains("a terminal window"), "{html}");
    assert!(
        !html.contains("reply pending"),
        "the call is over on the page: {html}"
    );
    assert!(
        !html.contains("streamed"),
        "nothing is left mid-stream: {html}"
    );
    assert!(
        html.trim_end().ends_with("</html>"),
        "the page is a whole document: {html}"
    );
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s8_one_page_per_run_named_for_its_first_step() {
    let tree = tree("s8-run");
    let log = std::cell::RefCell::new(Vec::new());
    exchange_leg::note_run_started();
    for step in ["Describe", "Narrate"] {
        let call = naivepost::exchange_leg::call_of(
            step,
            "qwen",
            &ask_body("x", false),
            &answer("done"),
            "application/json",
            1,
            None,
        );
        exchange_leg::record(&tree, step, &call, &|line| {
            log.borrow_mut().push(line.to_string())
        });
    }
    exchange_leg::note_run_ended();
    exchange_leg::reset_run_for_test();

    let pages: Vec<String> = std::fs::read_dir(tree.llm_dir())
        .expect("the run's llm/ folder")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .to_string()
        })
        .collect();
    assert_eq!(
        pages.len(),
        1,
        "one page for a run however many calls it made: {pages:?}"
    );
    assert!(pages[0].ends_with("-Describe.html"), "{pages:?}");
    let html = std::fs::read_to_string(tree.llm_dir().join(&pages[0])).expect("the page");
    assert!(
        html.contains("<h1>1. Describe</h1>") && html.contains("<h1>2. Narrate</h1>"),
        "{html}"
    );
    assert_eq!(
        log.borrow()
            .iter()
            .filter(|l| l.contains("this run's exchanges"))
            .count(),
        1,
        "the link once per run, not per call"
    );

    exchange_leg::note_run_started();
    let call = naivepost::exchange_leg::call_of(
        "Fix",
        "qwen",
        &ask_body("x", false),
        &answer("ok"),
        "application/json",
        1,
        None,
    );
    exchange_leg::record(&tree, "Fix", &call, &|_| {});
    exchange_leg::note_run_ended();
    let pages: Vec<String> = std::fs::read_dir(tree.llm_dir())
        .expect("the run's llm/ folder")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .to_string()
        })
        .collect();
    assert_eq!(pages.len(), 2, "a second run, a second page: {pages:?}");
    assert!(pages.iter().any(|p| p.ends_with("-Fix.html")), "{pages:?}");
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s8_a_failed_call_is_on_the_page_too() {
    // A call that got no reply is filed with its reason, and recording it never fails the call.
    let tree = tree("s8-failed");
    let log = std::cell::RefCell::new(Vec::new());
    let call = naivepost::exchange_leg::call_of(
        "Describe",
        "qwen",
        &ask_body("x", false),
        "",
        "",
        2,
        Some("no answer from localhost:1".to_string()),
    );
    exchange_leg::note_run_started();
    exchange_leg::record(&tree, "Describe", &call, &|line| {
        log.borrow_mut().push(line.to_string())
    });
    exchange_leg::note_run_ended();
    exchange_leg::reset_run_for_test();

    let name = std::fs::read_dir(tree.llm_dir())
        .expect("a page even for a call that failed")
        .next()
        .expect("one page")
        .unwrap()
        .file_name()
        .to_string_lossy()
        .to_string();
    let html = std::fs::read_to_string(tree.llm_dir().join(name)).expect("the page");
    assert!(
        html.contains("no answer from localhost:1"),
        "the reason is on the page: {html}"
    );
    let said = log.borrow();
    assert!(
        said.iter().any(|l| l.contains("the call failed after")),
        "{said:?}"
    );
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s8_a_refused_body_keeps_the_server_s_words() {
    // A 400 with prose is still an exchange; read as a chat answer it would show as an empty reply.
    let call = naivepost::exchange_leg::call_of(
        "Describe",
        "qwen",
        &ask_body("x", false),
        "Bad Request: unknown field `tools`",
        "text/plain",
        1,
        Some("answered 400: Bad Request: unknown field `tools`".to_string()),
    );
    assert_eq!(
        call.reply, "Bad Request: unknown field `tools`",
        "the server's own words are the reply the page shows"
    );
    assert!(call.error.is_some(), "and the refusal is still the outcome");
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s8_a_call_outside_a_run_is_recorded_and_ends_with_itself(
) {
    // A settings probe asks outside any ▶: it gets its own page and must not take the next run's calls.
    let tree = tree("s8-stray");
    let stray = naivepost::exchange_leg::call_of(
        "Check",
        "qwen",
        &ask_body("x", false),
        &answer("qwen"),
        "application/json",
        0,
        None,
    );
    exchange_leg::record(&tree, "Check", &stray, &|_| {});
    let first = std::fs::read_dir(tree.llm_dir())
        .expect("the stray call left a page")
        .next()
        .unwrap()
        .unwrap();
    exchange_leg::note_run_started();
    let call = naivepost::exchange_leg::call_of(
        "Describe",
        "qwen",
        &ask_body("x", false),
        &answer("ok"),
        "application/json",
        0,
        None,
    );
    exchange_leg::record(&tree, "Describe", &call, &|_| {});
    exchange_leg::note_run_ended();
    exchange_leg::reset_run_for_test();

    let pages: Vec<String> = std::fs::read_dir(tree.llm_dir())
        .expect("the run's llm/ folder")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .to_string()
        })
        .collect();
    assert_eq!(pages.len(), 2, "the stray page stands alone: {pages:?}");
    let stray_html =
        std::fs::read_to_string(tree.llm_dir().join(first.file_name())).expect("the stray page");
    assert!(
        stray_html.contains("<h1>1. Check</h1>") && !stray_html.contains("Describe"),
        "{stray_html}"
    );
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s8_a_second_run_opens_its_own_page() {
    // Only `note_run_started` closes the live page between runs.
    let tree = tree("s8-two-runs");
    let record = |tree: &Tree, step: &str| {
        let call = naivepost::exchange_leg::call_of(
            step,
            "qwen",
            &ask_body("x", false),
            &answer("ok"),
            "application/json",
            1,
            None,
        );
        exchange_leg::record(tree, step, &call, &|_| {});
    };

    assert!(
        !exchange_leg::note_run_started(),
        "a first run closes no page, because none was open"
    );
    record(&tree, "Describe");
    exchange_leg::note_run_ended();

    assert!(
        exchange_leg::note_run_started(),
        "the second run closes the page the first one left"
    );
    record(&tree, "Fix");
    exchange_leg::note_run_ended();

    let pages: Vec<String> = std::fs::read_dir(tree.llm_dir())
        .expect("the run's llm/ folder")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .to_string()
        })
        .collect();
    assert_eq!(pages.len(), 2, "one page per run: {pages:?}");
    assert!(
        pages.iter().any(|p| p.ends_with("-Describe.html")),
        "{pages:?}"
    );
    assert!(pages.iter().any(|p| p.ends_with("-Fix.html")), "{pages:?}");
    let describe = pages
        .iter()
        .find(|p| p.ends_with("-Describe.html"))
        .expect("the first run's page");
    let html = std::fs::read_to_string(tree.llm_dir().join(describe)).expect("the page");
    assert!(html.contains("<h1>1. Describe</h1>"), "{html}");
    assert!(
        !html.contains("Fix"),
        "the second run stayed out of it: {html}"
    );
    // Leave the recorder between runs, as a closed window does: checks of one binary share it.
    exchange_leg::reset_run_for_test();
}

// §1: of the log's lines only the run's exchange page is a link; clicking anything else opens nothing.

fn log_batch(page_rel: &str) -> Vec<String> {
    vec![
        ">>> Describe: 451.4 kB of text and 0 image(s) went to the LLM".to_string(),
        ">>> Describe: 28.6 kB came back in 2m39s".to_string(),
        exchanges::link_line(page_rel),
    ]
}

/// GTK is initialised once per binary; an init from a second thread is refused, so the widget cases share one test.
static GTK: std::sync::Once = std::sync::Once::new();

fn gtk_up() {
    GTK.call_once(|| {
        gtk::init().expect("GTK starts under xvfb");
    });
}

/// A text view needs a window to give its buffer; GTK keeps one default window per process, hence a slot.
fn log_window() -> adw::ApplicationWindow {
    gtk_up();
    let window = adw::ApplicationWindow::builder().build();
    window.set_default_size(900, 600);
    window.present();
    common::hold_last_window(window.clone());
    window
}

fn page_name(step: &str) -> String {
    format!("{}/{step}-page.html", exchanges::LLM_DIR)
}

/// A headless log view: a TextView, the door the shell installs, and the openings it recorded.
struct LogView {
    view: gtk::TextView,
    opened: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
}

impl LogView {
    fn new(window: &adw::ApplicationWindow) -> LogView {
        gtk_up();
        let view = gtk::TextView::new();
        view.set_editable(false);
        window.set_child(Some(&view));
        LogView {
            view,
            opened: std::rc::Rc::new(std::cell::RefCell::new(Vec::new())),
        }
    }

    /// With §7's door installed and the opening recorded instead of run.
    fn installed(window: &adw::ApplicationWindow) -> LogView {
        let made = LogView::new(window);
        let logged = std::rc::Rc::clone(&made.opened);
        ui::log_link::install_with(
            &made.view,
            std::rc::Rc::new(move |uri| {
                logged.borrow_mut().push(uri.to_string());
                Ok(())
            }),
        );
        made
    }

    fn buffer(&self) -> gtk::TextBuffer {
        self.view.buffer()
    }

    fn paint(&self, lines: &[String]) {
        ui::log_link::paint_lines(&self.buffer(), lines);
    }

    fn tagged(&self) -> Vec<i32> {
        let buffer = self.buffer();
        let tag = buffer
            .tag_table()
            .lookup("exchange-link")
            .expect("install drew the link tag");
        (0..buffer.line_count())
            .filter_map(|line| {
                let iter = buffer.iter_at_line(line)?;
                iter.has_tag(&tag).then_some(line)
            })
            .collect()
    }
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s8_names_only_the_run_page_line() {
    // §1: only one log line is a link; any other path, or §7's wording with a non-page tail, answers `None`.
    let session = std::path::Path::new("/tmp/show.naivepost/session");
    let rel = page_name("Describe");
    let uri = ui::log_link::target_of(&exchanges::link_line(&rel), session).unwrap_or_else(|| {
        panic!(
            "{} should point at the run's page",
            exchanges::link_line(&rel)
        )
    });
    assert_eq!(
        uri,
        format!("file://{}{rel}", session.display().to_string() + "/"),
        "the link is the page under THIS session's folder"
    );

    for not_a_link in [
        ">>> Describe: 451.4 kB of text and 0 image(s) went to the LLM".to_string(),
        format!(
            "{} audio/pass.wav",
            exchanges::link_line("").trim_end_matches(": ")
        ),
        format!(
            "{} /tmp/elsewhere/page.html",
            exchanges::link_line("").trim_end_matches(": ")
        ),
        exchanges::link_line(&format!("{}/page.txt", exchanges::LLM_DIR)),
        exchanges::link_line("page.html"),
    ] {
        assert!(
            ui::log_link::target_of(&not_a_link, session).is_none(),
            "not the run's page, so not clickable: {not_a_link}"
        );
    }
}

/// A server that answers in pieces with pauses between, so a check can read the page mid-call.
struct SlowLlm {
    fake: common::Fake,
    /// Set once the last byte is written, or the attempt died trying.
    done: std::sync::Arc<std::sync::Mutex<bool>>,
}

impl SlowLlm {
    fn streaming(body: String, pieces: usize, every: Duration) -> SlowLlm {
        let done = std::sync::Arc::new(std::sync::Mutex::new(false));
        let writer_done = std::sync::Arc::clone(&done);
        let fake = common::Fake::raw(move |_, mut stream| {
            use std::io::Write;
            // Chunked, no `content-length`: as a real server streams, forcing the client into many reads.
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n",
            );
            // One SSE `data:` line per piece, so a check about when words land gets one word per pause.
            let lines: Vec<&str> = body.lines().collect();
            debug_assert!(
                lines.len() >= pieces.max(1),
                "one line per piece at least: {lines:?}"
            );
            for (index, line) in lines.iter().enumerate() {
                // CRLF, as SSE lines end on the wire; `[DONE]` and the terminator ride with the last word.
                let block = if index + 1 == lines.len() {
                    format!("{line}\r\ndata: [DONE]\r\n\r\n")
                } else {
                    format!("{line}\r\n")
                };
                let _ = stream.write_all(format!("{:x}\r\n{}\r\n", block.len(), block).as_bytes());
                let _ = stream.flush();
                std::thread::sleep(every);
            }
            let _ = stream.write_all(b"0\r\n\r\n");
            let _ = stream.flush();
            if let Ok(mut held) = writer_done.lock() {
                *held = true;
            }
        });
        SlowLlm { fake, done }
    }

    fn endpoint(&self) -> Endpoint {
        endpoint(&self.fake)
    }

    /// Wait until the server finished writing, bounded so a dead server fails instead of hanging.
    fn waited(&self) -> bool {
        for _ in 0..400 {
            if *self.done.lock().expect("the flag") {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s9_the_page_grows_while_the_answer_is_still_arriving()
{
    // §7's live half on the file itself: mid-call the page holds the ask and some words, then the whole exchange.
    let tree = tree("s9-live");
    let pieces = ["terminal", " window", " on a desk"];
    let fake = SlowLlm::streaming(
        sse_stream(&pieces),
        pieces.len(),
        Duration::from_millis(120),
    );
    let log = std::cell::RefCell::new(Vec::new());
    let thread = std::thread::spawn({
        let tree = tree.clone();
        let endpoint = fake.endpoint();
        move || {
            llm_retry_leg::chat(
                "Describe",
                &tree,
                &base("qwen"),
                &endpoint,
                &ask_stream("what is on screen?", false, true),
                &|| false,
                &|line| log.borrow_mut().push(line.to_string()),
            )
        }
    });

    let name = loop {
        if let Ok(entries) = std::fs::read_dir(tree.llm_dir()) {
            if let Some(found) = entries.flatten().next() {
                break found.file_name().to_string_lossy().to_string();
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let path = tree.llm_dir().join(&name);
    assert!(name.ends_with("-Describe.html"), "{name}");
    // Poll until the first word lands: the fake pauses between pieces, so a page written only at the end fails.
    let mut mid = String::new();
    for _ in 0..200 {
        mid = std::fs::read_to_string(&path).expect("the page is readable mid-call");
        if !mid.contains("reply pending") {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        mid.contains("You describe frames."),
        "the ask is on the page before the answer: {mid}"
    );
    assert!(
        !mid.contains("reply pending"),
        "the reply has begun, so no pending marker: {mid}"
    );
    // Some but not all: the first fragment alone would pass trivially once the whole reply arrived.
    assert!(mid.contains("a"), "the first words are on the page: {mid}");
    assert!(
        !mid.contains("abbccc"),
        "the reply is still arriving, so the page cannot hold it whole yet: {mid}"
    );

    // Checked on the page, not `sent.body`: that is the raw event stream, not the reassembled sentence.
    assert!(fake.waited(), "the fake finished writing");
    thread
        .join()
        .expect("the call thread did not panic")
        .expect("the fake answered");
    let end = std::fs::read_to_string(&path).expect("the page is readable after");
    assert!(
        !end.contains("data:"),
        "the closed section holds the answer, not the stream: {end}"
    );
    assert!(
        end.contains("terminal window on a desk"),
        "the reply is complete: {end}"
    );
    assert!(!end.contains("reply pending"), "{end}");
    assert!(
        end.trim_end().ends_with("</html>"),
        "a whole document: {end}"
    );
    let pages: Vec<String> = std::fs::read_dir(tree.llm_dir())
        .expect("llm/")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(pages, vec![name.clone()], "one page, grown in place");
    exchange_leg::reset_run_for_test();
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s9_a_one_shot_ask_gets_no_live_section() {
    // Only a body that asked for a stream gets a live section; a plain call is still filed, nothing left open.
    let tree = tree("s9-one-shot");
    let fake = fake_llm(vec![(
        "application/json".into(),
        answer("nothing streamed"),
    )]);
    let log = std::cell::RefCell::new(Vec::new());
    llm_retry_leg::chat(
        "Check",
        &tree,
        &base("qwen"),
        &endpoint(&fake),
        &ask_body("no stream please", false),
        &|| false,
        &|line| log.borrow_mut().push(line.to_string()),
    )
    .expect("the fake answers");

    let name = std::fs::read_dir(tree.llm_dir())
        .expect("llm/")
        .next()
        .expect("one page")
        .unwrap()
        .file_name()
        .to_string_lossy()
        .to_string();
    let html = std::fs::read_to_string(tree.llm_dir().join(name)).expect("the page");
    assert!(html.contains("nothing streamed"), "{html}");
    assert!(
        !html.contains("reply pending"),
        "a one-shot call is filed whole: {html}"
    );
    assert!(html.trim_end().ends_with("</html>"), "{html}");
    exchange_leg::reset_run_for_test();
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s8_is_the_only_tagged_line() {
    // GTK holds one default window per process and refuses a second thread's init, so these run in one test.
    let window = log_window();

    // (a) Exactly one line of the run's log is tagged: the page line, never the report lines.
    let session = root("s8-tagged");
    std::fs::create_dir_all(&session).expect("the session root exists to be cwd");
    std::env::set_current_dir(&session).expect("cwd is the session root");
    let view = LogView::installed(&window);
    view.paint(&log_batch(&page_name("Describe")));
    assert_eq!(
        view.tagged(),
        vec![2],
        "the run's page line is the ONE clickable line among the run's log"
    );
    assert_eq!(view.opened.borrow().len(), 0, "painting opens nothing");

    // (b) The page line opens its page; a report line opens nothing, however it is activated.
    let session = root("s8-activate");
    std::fs::create_dir_all(&session).expect("the session root exists to be cwd");
    std::env::set_current_dir(&session).expect("cwd is the session root");
    let view = LogView::installed(&window);
    view.paint(&log_batch(&page_name("Fix")));
    let page = format!(
        "file://{}{}",
        startup::session_dir(&session).display().to_string() + "/",
        page_name("Fix")
    );
    let opener = |uri: &str| -> Result<(), String> {
        view.opened.borrow_mut().push(uri.to_string());
        Ok(())
    };
    let opened = ui::log_link::activate_line(&view.view, 2, &opener);
    assert_eq!(
        opened.as_deref(),
        Some(page.as_str()),
        "the page line opens its page"
    );
    assert_eq!(view.opened.borrow().len(), 1, "one activation, one opening");
    for plain in [0, 1] {
        let before = view.opened.borrow().len();
        assert_eq!(
            ui::log_link::activate_line(&view.view, plain, &opener),
            None,
            "line {plain} is a report, not a link"
        );
        assert_eq!(view.opened.borrow().len(), before, "and it opened nothing");
    }

    // (c) A page that cannot be opened is said out loud, and the activation still counts as the link's.
    let session = root("s8-refused");
    std::fs::create_dir_all(&session).expect("the session root exists to be cwd");
    std::env::set_current_dir(&session).expect("cwd is the session root");
    // `installed`, not `new`: without §7's door there is no link line to activate.
    let view = LogView::installed(&window);
    view.paint(&log_batch(&page_name("Narrate")));
    ui::window::clear_logs_for_test();
    let opened = ui::log_link::activate_line(&view.view, 2, &|_uri| Err("no browser".to_string()));
    assert!(
        opened.is_some(),
        "the activation WAS the link's, even though nothing could open"
    );
    let said: Vec<String> = ui::window::window_logs()
        .into_iter()
        .filter(|line| line.contains("could not open"))
        .collect();
    assert_eq!(
        said.len(),
        1,
        "exactly one line about the failure: {said:?}"
    );
    assert!(
        said[0].contains("Narrate-page.html") && said[0].contains("no browser"),
        "it names the page and says why: {}",
        said[0]
    );

    // (d) F0.10's Save as moves the whole session folder, so the page is resolved again at the click.
    let here = std::env::current_dir().expect("a cwd to go back to");
    let before = root("s8-moved-before");
    let after = root("s8-moved-after");
    for dir in [&before, &after] {
        std::fs::create_dir_all(dir).expect("both session roots exist");
    }
    std::env::set_current_dir(&before).expect("painted under the first folder");
    let view = LogView::installed(&window);
    view.paint(&log_batch(&page_name("Cut")));
    std::env::set_current_dir(&after).expect("the session moved");
    let opened = ui::log_link::activate_line(&view.view, 2, &|_uri| Ok(()));
    std::env::set_current_dir(&here).expect("the cwd goes back for the other checks");
    let page = opened.expect("the line is still the link after the move");
    assert!(
        page.starts_with(&format!(
            "file://{}",
            startup::session_dir(&after).display()
        )),
        "the link followed the folder: {page}"
    );
    assert!(
        !page.contains(&startup::session_dir(&before).display().to_string()),
        "and does not still point at the folder that no longer holds it: {page}"
    );
}
