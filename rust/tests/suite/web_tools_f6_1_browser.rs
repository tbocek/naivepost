//! F6.1 §2's web tools over a real Firefox driven over WebDriver BiDi, reading pages from a local HTTP server.
//! One scenario at a time: the settings file, `cwd` and the XDG folders are process-wide.

use std::path::{Path, PathBuf};

use naivepost::settings::{self, Conf};
use naivepost::tools;
use naivepost::web_browser;
use naivepost::web_tools::{self, Hit};

use crate::common;

/// Clears `web_tools::MIN_PAGE_CHARS`, so an emptiness refusal can only come from no text at all.
fn long_page(body: &str) -> String {
    format!(
        "<html><body><p>{body}</p><p>{}</p></body></html>",
        "x".repeat(250)
    )
}

fn firefox() -> PathBuf {
    common::firefox()
}

fn serve(pages: Vec<(&'static str, String)>) -> String {
    let site = common::Site::start();
    for (path, body) in pages {
        site.set(path, body);
    }
    // The serving thread holds the page table, so the server outlives this handle.
    site.url("")
}

fn point_at(browser: &Path) {
    let paths = settings::from_environment().expect("settings folder");
    let mut conf = settings::read(&paths).unwrap_or_default();
    conf.firefox = browser.to_string_lossy().to_string();
    settings::save(&paths, &conf).expect("settings written");
}

/// Derefs to the root, so a caller joins paths onto it without knowing about the guard.
struct Scenario {
    root: PathBuf,
    /// Dropped last: the folder is removed while no other test can be writing its settings there.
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

/// Settings and data under one temp folder, cwd pinned there, exclusive until dropped.
fn fixture(tag: &str) -> Scenario {
    let scenario = common::scenario_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = std::env::temp_dir().join(format!("naivepost-f61browser-{tag}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scenario root");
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

/// The engine's current markup: `<article data-testid="result">` blocks with `result-title-a` and a snippet line.
fn ddg_page(urls: &[&str]) -> String {
    let articles = urls
        .iter()
        .enumerate()
        .map(|(i, url)| {
            format!(
                "<article data-testid=\"result\"><h2><a data-testid=\"result-title-a\" href=\"{url}\">Result number {}</a></h2><div data-result=\"snippet\">The snippet for result {}, which says the fact.</div></article>",
                i + 1,
                i + 1
            )
        })
        .collect::<Vec<String>>()
        .join("");
    format!("<html><head><title>search</title></head><body>{articles}</body></html>")
}

/// What `query_for` does with the engine's address, with this page's.
fn local_search(base: String) -> impl Fn(&str) -> Result<Vec<Hit>, String> {
    move |query: &str| {
        web_browser::search_with(
            &firefox(),
            &format!("{base}/search?q={}", query.replace(' ', "+")),
            web_browser::ladder_slice(),
        )
        .map(web_tools::dedupe)
    }
}

/// The ladder asks its three queries; §2's log line names the rung that answered.
#[test]
fn f6_1_web_s5_a_real_search_answers_with_numbered_hits_and_logs_its_ladder() {
    let _root = fixture("search");
    let urls = [
        "https://one.example/a",
        "https://two.example/b",
        "https://one.example/a",
    ];
    let base = serve(vec![("/search", ddg_page(&urls))]);

    let args = r#"{"broad":"the game","medium":"the game and the thing","narrow":"the thing"}"#;
    let ask = local_search(base.clone());
    let (answer, line) = web_tools::search("narrate", args, &ask);

    assert!(
        answer.starts_with("Results for \"the thing\":"),
        "the narrowest rung that found anything is what the header names: {answer}"
    );
    assert_eq!(
        answer.matches("one.example/a").count(),
        1,
        "deduped by URL: {answer}"
    );
    assert!(
        answer.contains("1. Result number 1"),
        "hits are numbered: {answer}"
    );
    assert!(
        answer.contains("The snippet for result 1"),
        "the snippet is read off the page: {answer}"
    );
    assert!(
        answer.contains("two.example/b"),
        "every distinct hit survives: {answer}"
    );
    let said = line.expect("a search logs its ladder");
    assert_eq!(
        said,
        web_tools::searched_log(
            "narrate",
            "the game",
            "the game and the thing",
            "the thing",
            2,
            "the thing"
        ),
        "§2's search line verbatim"
    );
}

/// A page that showed nothing and then stops answering found nothing: the model is told "no results", not
/// that the page "did not finish".
#[test]
fn f6_1_web_s5_a_page_that_showed_nothing_then_stops_answering_found_nothing() {
    let _root = fixture("busy");
    let base = serve(vec![(
        "/search",
        "<html><body><p>Nothing here.</p><script>\
         const look = document.querySelectorAll.bind(document); let looks = 0;\
         document.querySelectorAll = (q) => { looks += 1; \
           if (looks > 1) { const t = Date.now(); while (Date.now() - t < 20000) {} } return look(q); };\
         </script></body></html>"
            .to_string(),
    )]);
    let hits = web_browser::search_with(
        &firefox(),
        &format!("{base}/search?q=x"),
        std::time::Duration::from_secs(10),
    )
    .expect("the page answered once, with nothing on it");
    assert!(hits.is_empty(), "{hits:?}");
}

/// `P.eng.searchHits`.
#[test]
fn f6_1_web_s5_hits_are_capped_at_eight() {
    let _root = fixture("cap");
    let urls: Vec<String> = (0..12).map(|i| format!("https://e.example/{i}")).collect();
    let refs: Vec<&str> = urls.iter().map(String::as_str).collect();
    let base = serve(vec![("/search", ddg_page(&refs))]);

    let hits = local_search(base.clone())("anything").expect("the browser answered");
    assert_eq!(
        hits.len(),
        tools::WEB_SEARCH_MAX_HITS,
        "eight hits, not twelve"
    );
}

/// `result__a`/`result__snippet`, no `<article>`: engines change this without asking.
#[test]
fn f6_1_web_s5_the_older_result_markup_is_still_read() {
    let _root = fixture("older");
    let base = serve(vec![(
        "/search",
        "<html><body><div class=\"result__body\"><a class=\"result__a\" href=\"https://old.example/x\">Old style</a><a class=\"result__snippet\">The snippet lives here.</a></div></body></html>".to_string(),
    )]);
    let hits = local_search(base.clone())("old").expect("the browser answered");
    assert_eq!(
        hits.len(),
        1,
        "one result found in the older shape: {hits:?}"
    );
    assert_eq!(hits[0].url, "https://old.example/x");
    assert_eq!(hits[0].title, "Old style");
    assert!(
        hits[0].snippet.contains("snippet lives here"),
        "{:?}",
        hits[0].snippet
    );
}

#[test]
fn f6_1_web_s5_a_real_read_returns_page_text_and_logs_the_count() {
    let _root = fixture("read");
    let base = serve(vec![(
        "/height",
        long_page("The tower is 634 metres tall."),
    )]);

    let fetch =
        web_browser::read_page_for(&firefox().to_string_lossy(), web_browser::read_budget());
    let url = format!("{base}/height");
    let args = format!(r#"{{"url":"{url}"}}"#);
    let (answer, line) = web_tools::read_call("narrate", &args, &fetch);
    assert!(
        answer.contains("The tower is 634 metres tall."),
        "the page's words survive: {answer}"
    );
    assert!(
        !answer.contains("<p>"),
        "tags are stripped, not handed to the model: {answer}"
    );
    let said = line.expect("a read logs its line");
    assert!(
        said.starts_with(&format!(">>> narrate: read {url} (")),
        "{said}"
    );
    assert!(said.ends_with(" characters)"), "{said}");
}

/// §3's row: at most 6000 bytes, cut back to a character boundary, marked.
#[test]
fn f6_1_web_s5_a_long_page_is_clipped_on_a_character_boundary() {
    let _root = fixture("clip");
    // Multi-byte characters straddling the 6000th byte are the case that panics a naive slice.
    let body = "\u{e9}".repeat(tools::WEB_READ_MAX_BYTES + 500);
    let base = serve(vec![(
        "/wide",
        format!("<html><body><p>{body}</p></body></html>"),
    )]);

    let fetch =
        web_browser::read_page_for(&firefox().to_string_lossy(), web_browser::read_budget());
    let page = fetch(&format!("{base}/wide")).expect("the browser answered");
    let clipped = web_tools::clip_page(&page);
    assert!(clipped.ends_with('…'), "a clipped page says so");
    let without_marker = clipped.trim_end_matches(" \u{2026}");
    assert!(
        without_marker.len() <= tools::WEB_READ_MAX_BYTES,
        "{} bytes of page",
        without_marker.len()
    );
    assert!(
        without_marker.ends_with('\u{e9}'),
        "and it stopped on a whole character: {:?}",
        &without_marker[without_marker.len().saturating_sub(4)..]
    );
}

#[test]
fn f6_1_web_s5_a_bot_wall_is_named_not_handed_over() {
    let _root = fixture("wall");
    let base = serve(vec![(
        "/walled",
        long_page("Checking your browser before accessing this site."),
    )]);

    let fetch =
        web_browser::read_page_for(&firefox().to_string_lossy(), web_browser::read_budget());
    let answer = web_tools::read(&format!("{base}/walled"), &fetch);
    assert!(
        answer.starts_with("web_read failed: the page is behind a bot wall ("),
        "the wall is refused by name: {answer}"
    );
    assert!(
        answer.contains("checking your browser"),
        "and quoted: {answer}"
    );
}

#[test]
fn f6_1_web_s5_a_page_with_no_text_refuses() {
    let _root = fixture("empty");
    let base = serve(vec![("/nothing", String::new())]);

    let fetch =
        web_browser::read_page_for(&firefox().to_string_lossy(), web_browser::read_budget());
    let answer = web_tools::read(&format!("{base}/nothing"), &fetch);
    assert_eq!(answer, "web_read failed: the page had no text", "{answer}");
}

/// §2's 45 s is one budget including browser boot; the browser is killed rather than waited on.
#[test]
fn f6_1_web_s5_a_browser_that_outlives_its_budget_is_killed_and_says_so() {
    let _root = fixture("timeout");
    let base = serve(Vec::new());

    let started = std::time::Instant::now();
    let fetch = web_browser::read_page_for(
        &firefox().to_string_lossy(),
        std::time::Duration::from_secs(8),
    );
    let outcome = fetch(&format!("{base}/slow"));
    let took = started.elapsed();
    let why = outcome.expect_err("a page that never arrives must not answer");
    assert!(why.contains("did not finish within 8 s"), "{why}");
    assert!(
        took < std::time::Duration::from_secs(14),
        "it stopped at the deadline, not at the server's 30 s: {took:?}"
    );
}

/// A named-but-missing binary answers with the filesystem's reason, for the step's log line.
#[test]
fn f6_1_web_s5_firefox_is_found_by_setting_then_path_then_install_paths() {
    let root = fixture("find");
    let named = root.join("my-firefox");
    common::write_script(&named, "#!/bin/sh\nexit 0\n").expect("a named binary");
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&named, std::fs::Permissions::from_mode(0o755))
            .expect("executable");
    }

    // The setting wins even with a real firefox on PATH.
    let found =
        web_browser::firefox_path(&named.to_string_lossy()).expect("the named binary is used");
    assert_eq!(found, named, "the settings box's own binary");

    // Nothing named: PATH order decides (the container ships firefox-esr where Debian ships firefox).
    let on_path = web_browser::firefox_path("").expect("something on PATH");
    let name = on_path
        .file_name()
        .expect("a file name")
        .to_string_lossy()
        .to_string();
    assert!(
        web_browser::PATH_NAMES.contains(&name.as_str())
            || web_browser::INSTALL_PATHS.contains(&on_path.to_string_lossy().as_ref()),
        "{name} is one of the names or places §2 lists"
    );

    let missing = web_browser::firefox_path("/no/such/firefox-at-all");
    let why = missing.expect_err("a missing binary is not silently ignored");
    assert!(!why.trim().is_empty(), "the reason is not blank: {why}");
    let line = web_tools::unavailable_log("narrate", "/no/such/firefox-at-all", false, false, &why)
        .expect("an unavailable step says why");
    assert!(line.contains("firefox:"), "§2's shape: {line}");
    assert!(line.contains(&why), "quoting the stat error: {line}");

    let off =
        web_tools::unavailable_log("narrate", "off", false, false, "").expect("off is explained");
    assert!(off.contains("web search is off"), "{off}");
    assert!(
        !web_browser::availability("off").0,
        "`off` means no web tools"
    );
}

#[test]
fn f6_1_web_s5_a_step_without_a_browser_drops_the_tools_and_says_why_once() {
    let _root = fixture("offer");
    let offered = vec![
        naivepost::tools::Tool::GetLines,
        naivepost::tools::Tool::WebSearch,
        naivepost::tools::Tool::WebRead,
    ];

    let (found, reason) = web_browser::availability("/no/such/firefox-either");
    assert!(!found, "nothing to drive");
    let kept = web_tools::filter(&offered, found);
    assert!(
        !kept.contains(&naivepost::tools::Tool::WebSearch),
        "no web_search offered: {kept:?}"
    );
    assert!(
        !kept.contains(&naivepost::tools::Tool::WebRead),
        "no web_read offered: {kept:?}"
    );
    assert!(
        kept.contains(&naivepost::tools::Tool::GetLines),
        "the job's own tools stay"
    );
    let line =
        web_tools::unavailable_log("narrate", "/no/such/firefox-either", false, found, &reason)
            .expect("the reason is said");
    assert!(line.starts_with(">>> narrate: no web search"), "{line}");
}

/// The named binary is a wrapper that records its launch and then runs the real firefox.
#[test]
fn f6_1_web_s5_a_named_browser_is_the_one_that_answers() {
    let root = fixture("named");
    let marker = "the named browser answered with this marker";
    let base = serve(vec![("/named", long_page(marker))]);
    let wrapper = root.join("named-firefox");
    common::write_script(
        &wrapper,
        format!(
            "#!/bin/sh\necho $$ >> \"{}\"\nexec \"{}\" \"$@\"\n",
            root.join("launches").display(),
            firefox().display()
        ),
    )
    .expect("the wrapper");
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755))
            .expect("executable");
    }
    point_at(&wrapper);
    let conf =
        settings::read(&settings::from_environment().unwrap()).expect("the settings the box holds");
    assert_eq!(conf.firefox, wrapper.to_string_lossy());

    let fetch = web_browser::read_page_for(&conf.firefox, web_browser::read_budget());
    let page = fetch(&format!("{base}/named")).expect("the named browser answered");
    assert!(page.contains(marker), "the page came back: {page}");
    let launched = std::fs::read_to_string(root.join("launches"))
        .map(|text| text.lines().count())
        .unwrap_or(0);
    assert_eq!(launched, 1, "and it was the named binary that ran, once");
}

/// The 200-character floor is meaningless if a page collapses to one line or a stylesheet counts as content.
#[test]
fn f6_1_web_s5_page_text_keeps_lines_and_drops_scripts() {
    let html = "<html><head><script>var secret = 'do not read me';</script>\
                <style>.x{color:red}</style></head><body><h1>Heading</h1><p>First line.</p><p>Second line.</p></body></html>";
    let text = web_browser::page_text(html);
    assert!(
        !text.contains("do not read me"),
        "scripts are not content: {text}"
    );
    assert!(
        !text.contains("color:red"),
        "styles are not content: {text}"
    );
    assert!(
        text.contains("Heading\nFirst line.\nSecond line."),
        "blocks become lines: {text:?}"
    );
}
