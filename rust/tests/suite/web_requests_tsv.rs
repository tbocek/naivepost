//! §02-services §1 over the browser legs: every web search and page read is timed into the project's
//! `requests.tsv`, through the real Firefox against local pages. One scenario at a time: the env is process-wide.

use std::path::{Path, PathBuf};

use naivepost::layout::Tree;
use naivepost::request_timing::{self, Timer};
use naivepost::requests::{self, Outcome, Request, Service};
use naivepost::settings::{self, Conf};
use naivepost::startup;
use naivepost::ui;
use naivepost::web_browser;
use naivepost::web_request_log;

use crate::common;

/// Temp root plus the guard that keeps this the only test inside the process-wide env.
struct Scenario {
    root: PathBuf,
    _scenario: std::sync::MutexGuard<'static, ()>,
}

impl std::ops::Deref for Scenario {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.root
    }
}

impl Drop for Scenario {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn fixture(tag: &str) -> Scenario {
    let scenario = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = std::env::temp_dir().join(format!("naivepost-webtsv-{tag}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scenario root");
    // The working copy beside the root is the open project for a headless leg.
    std::fs::create_dir_all(startup::session_dir(&root)).expect("session folder");
    std::env::set_current_dir(&root).expect("cwd pinned");
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
    }
    let paths = settings::from_environment().expect("settings from the pinned env");
    settings::save(&paths, &Conf::default()).expect("settings written");
    Scenario {
        root,
        _scenario: scenario,
    }
}

/// A local site serving `path` with `dom`, with the engine's search address pointed at its `/search` page.
fn site_with(path: &str, dom: &str) -> common::Site {
    let site = common::Site::start();
    site.set(path, dom);
    unsafe { std::env::set_var("NAIVEPOST_SEARCH_URL", site.url("/search")) };
    site
}

fn point_at(browser: &Path) {
    let paths = settings::from_environment().expect("settings folder");
    let mut conf = settings::read(&paths).unwrap_or_default();
    conf.firefox = browser.to_string_lossy().to_string();
    settings::save(&paths, &conf).expect("settings written");
}

/// A DuckDuckGo-shaped result page, in the markup the engine serves.
fn ddg_page(urls: &[&str]) -> String {
    let articles = urls
        .iter()
        .enumerate()
        .map(|(i, url)| {
            format!(
                "<article data-testid=\"result\"><h2><a data-testid=\"result-title-a\" href=\"{url}\">Result number {}</a></h2><div data-result=\"snippet\">The snippet for result {}, which says something useful.</div></article>",
                i + 1,
                i + 1
            )
        })
        .collect::<Vec<String>>()
        .join("");
    format!("<html><head><title>search</title></head><body>{articles}</body></html>")
}

/// A page wide enough to clear `web_tools::MIN_PAGE_CHARS`.
fn long_page(body: &str) -> String {
    format!(
        "<html><body><p>{body}</p><p>{}</p></body></html>",
        "x".repeat(250)
    )
}

fn rows() -> Vec<Request> {
    let tree =
        Tree::new(startup::session_dir(&std::env::current_dir().unwrap())).expect("session tree");
    requests::read(&tree).expect("requests.tsv reads back")
}

/// A real page, so the browser runs and answers, but with nothing to extract.
const NO_RESULTS_PAGE: &str =
    "<html><body><p>DuckDuckGo is thinking. This page carries no results at all.</p></body></html>";

#[test]
fn sec_02_services_1_the_four_servers_s25_a_web_search_lands_in_requests_tsv() {
    let _root = fixture("search-row");
    let site = site_with(
        "/search",
        &ddg_page(&["https://one.example/a", "https://two.example/b"]),
    );
    let browser = common::firefox().to_string_lossy().to_string();
    point_at(std::path::Path::new(&browser));

    let answer = web_browser::dispatch(
        "narrate",
        &browser,
        &common::call(
            "web_search",
            r#"{"broad":"tower height","medium":"ez tower","narrow":"634 m"}"#,
        ),
    )
    .expect("web_search is answered by the browser leg");
    assert!(
        answer.contains("Results for"),
        "the model got the hit list: {answer}"
    );

    let written = rows();
    let row = written
        .iter()
        .find(|row| row.kind == web_request_log::KIND_SEARCH)
        .expect("the search wrote a row of kind `search`: {written:?}");
    assert_eq!(
        row.service,
        Service::Web,
        "§09 §10 counts the web as one of the four outside services"
    );
    assert_eq!(row.step, "narrate", "the row names the step that asked");
    assert_eq!(
        row.outcome,
        Outcome::Ok,
        "hits came back, so the row is not a failure"
    );
    assert!(
        row.on_wire_s.unwrap_or(-1.0) >= 0.0,
        "the wire column is filled at all; a local stub can round to zero on the millisecond, got {:?}",
        row.on_wire_s
    );
    assert!(
        row.first_byte_s.is_some(),
        "an answer arrived, so there is a first byte"
    );
    assert_eq!(
        row.wait_s,
        Some(0.0),
        "a web call takes no model slot, so it never queued (§09 §4)"
    );
    assert!(
        row.sent_bytes.unwrap_or(0) > 0,
        "what went out is the query the model asked for, got {:?}",
        row.sent_bytes
    );
    assert!(
        row.received_bytes.unwrap_or(0) > 0,
        "what came back is the text handed to the model, got {:?}",
        row.received_bytes
    );
    assert_eq!(
        row.received_bytes.unwrap() as usize,
        answer.len(),
        "the received count is the size the conversation grew by"
    );
    assert_eq!(
        row.model, "",
        "a page fetch has no model; the column stays empty rather than naming a binary"
    );
    assert_eq!(row.attempt, 1, "one call, one attempt");
    // §2's app-log line still goes out: the row is extra, not a replacement.
    assert!(
        ui::window_logs()
            .iter()
            .any(|line| line.starts_with(">>> narrate: searched \"tower height\" / ")),
        "§2's search line is still said: {:?}",
        ui::window_logs()
    );
    // A ladder that found nothing still costs time, so §09 §10 wants its row. Same scenario, different page: a
    // second `fixture()` would re-lock the mutex held here. Each rung waits its full 15 s, so this takes 45 s.
    site.set("/search", NO_RESULTS_PAGE);
    let none = web_browser::dispatch(
        "narrate",
        &browser,
        &common::call("web_search", r#"{"broad":"a","medium":"b","narrow":"c"}"#),
    )
    .expect("an empty ladder is still answered");
    assert!(none.starts_with("No results for any"), "{none}");
    let after = rows();
    let empty_row = after
        .iter()
        .rev()
        .find(|row| row.kind == web_request_log::KIND_SEARCH)
        .expect("the empty ladder left its row too");
    assert_eq!(
        empty_row.outcome,
        Outcome::Ok,
        "the engine answered; there was simply nothing in it"
    );
    assert!(
        empty_row.on_wire_s.unwrap_or(-1.0) >= 0.0,
        "three queries were paid for and are timed"
    );
}

#[test]
fn sec_02_services_1_the_four_servers_s26_a_page_read_lands_in_requests_tsv() {
    let _root = fixture("read-row");
    let site = site_with("/height", &long_page("The tower is 634 metres tall."));
    let browser = common::firefox().to_string_lossy().to_string();
    point_at(std::path::Path::new(&browser));

    let answer = web_browser::dispatch(
        "publish",
        &browser,
        &common::call(
            "web_read",
            &format!(r#"{{"url":"{}"}}"#, site.url("/height")),
        ),
    )
    .expect("web_read is answered by the browser leg");
    assert!(
        answer.contains("634 metres"),
        "the page text reached the model: {answer}"
    );

    let written = rows();
    let row = written
        .iter()
        .find(|row| row.kind == web_request_log::KIND_READ)
        .expect("the read wrote a row of kind `read`: {written:?}");
    assert_eq!(row.service, Service::Web);
    assert_eq!(row.step, "publish", "the upload-text step gets its own row");
    assert_eq!(row.outcome, Outcome::Ok);
    assert!(
        row.on_wire_s.unwrap_or(-1.0) >= 0.0,
        "timed like every other request"
    );
    assert!(row.sent_bytes.unwrap_or(0) > 0 && row.received_bytes.unwrap_or(0) > 0);

    // A bot wall: §09 §10 wants the failed request in the file as much as the good one.
    site.set("/walled", "<html><body><p>Just a moment, please wait while we verify you are human.</p></body></html>");
    let refused = web_browser::dispatch(
        "publish",
        &browser,
        &common::call(
            "web_read",
            &format!(r#"{{"url":"{}"}}"#, site.url("/walled")),
        ),
    )
    .expect("a walled page is still answered — as an error the model can act on");
    assert!(refused.starts_with("web_read failed:"), "{refused}");

    let after = rows();
    let bad = after
        .iter()
        .rev()
        .find(|row| row.kind == web_request_log::KIND_READ)
        .expect("the refused read also left a row");
    match &bad.outcome {
        Outcome::Error(reason) => assert!(
            reason.contains("bot wall"),
            "the outcome names why the read failed, got {reason}"
        ),
        other => panic!("a refusal is an error row, got {other:?}"),
    }
    assert!(
        bad.on_wire_s.unwrap_or(-1.0) >= 0.0,
        "a failed request cost time and says so"
    );
}

/// What the run's closing "web 3 in 12s" line reads.
#[test]
fn sec_02_services_1_the_four_servers_s27_web_rows_join_the_service_tally() {
    let _root = fixture("tally");
    let site = site_with("/search", &ddg_page(&["https://one.example/a"]));
    site.set("/span", long_page("The bridge spans 1600 metres."));
    let browser = common::firefox().to_string_lossy().to_string();
    point_at(std::path::Path::new(&browser));
    web_browser::dispatch(
        "narrate",
        &browser,
        &common::call("web_search", r#"{"broad":"a","medium":"b","narrow":"c"}"#),
    )
    .expect("search answered");
    web_browser::dispatch(
        "narrate",
        &browser,
        &common::call("web_read", &format!(r#"{{"url":"{}"}}"#, site.url("/span"))),
    )
    .expect("read answered");

    let mut written = rows();
    // One LLM row alongside, so the grouping is proven against a service already counted.
    let base = Request {
        service: Service::Llm,
        kind: "chat".to_string(),
        step: "suggest".to_string(),
        ..Default::default()
    };
    let mut timer = Timer::sent(0);
    timer.finished(1500);
    written.push(request_timing::finish_row(&base, &timer, Outcome::Ok, 1));

    let tally = request_timing::tally(&written);
    let web = tally
        .iter()
        .find(|entry| entry.service == Service::Web)
        .expect("the web has an entry now: {tally:?}");
    assert_eq!(web.count, 2, "one search and one read were counted");
    assert!(
        tally
            .iter()
            .any(|entry| entry.service == Service::Llm && entry.count == 1),
        "the llm rows keep counting beside them: {tally:?}"
    );
    assert_eq!(web.cached, 0, "nothing about a browser trip is a cache hit");
    assert!(
        !request_timing::summary_line(&tally).is_empty(),
        "the summary line has something to say about the web"
    );
}
