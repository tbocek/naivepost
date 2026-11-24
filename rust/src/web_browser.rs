//! F6.1 §2's web tools over a REAL browser: the leg `web_tools` leaves open.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::tools;
use crate::web_tools::Hit;

/// Seconds allowed for the browser to boot before anything is asked of it. §2 names 15 s inside the 45 s call.
pub const BOOT_SECONDS: u64 = 15;

pub const INSTALL_PATHS: [&str; 4] = [
    "/usr/bin/firefox",
    "/usr/lib/firefox-esr/firefox-esr",
    "/snap/bin/firefox",
    "/opt/firefox/firefox",
];

pub const PATH_NAMES: [&str; 3] = ["firefox", "firefox-esr", "firefox-bin"];

fn is_executable(path: &std::path::Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    })
}

pub fn firefox_path(setting: &str) -> Result<PathBuf, String> {
    let setting = setting.trim();
    if !setting.is_empty() && !setting.eq_ignore_ascii_case("off") {
        let named = PathBuf::from(setting);
        if is_executable(&named) {
            return Ok(named);
        }
        // A bare command name in the box still means a PATH lookup, not a path under cwd.
        if let Some(found) = on_path(setting) {
            return Ok(found);
        }
        let reason = std::fs::metadata(&named)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_else(|| "not executable".to_string());
        return Err(reason);
    }
    for name in PATH_NAMES {
        if let Some(found) = on_path(name) {
            return Ok(found);
        }
    }
    for path in INSTALL_PATHS {
        let candidate = PathBuf::from(path);
        if is_executable(&candidate) {
            return Ok(candidate);
        }
    }
    Err("no firefox on PATH or in its usual install paths".to_string())
}

fn on_path(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        let direct = PathBuf::from(name);
        return is_executable(&direct).then_some(direct);
    }
    let var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&var) {
        let candidate = dir.join(name);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

const NAVIGATE_SECONDS: u64 = 10;

const READ_RESERVE: Duration = Duration::from_secs(2);

fn on_page<T>(
    browser: &std::path::Path,
    url: &str,
    budget: Duration,
    read: impl FnOnce(&mut crate::bidi::Browser, bool, Instant) -> Result<T, String>,
) -> Result<T, String> {
    let started = Instant::now();
    let deadline = started + budget;
    let late = |why: String| {
        if why.contains("timed out") || Instant::now() >= deadline {
            format!("the page did not finish within {} s", budget.as_secs())
        } else {
            why
        }
    };
    let boot = (started + Duration::from_secs(BOOT_SECONDS)).min(deadline);
    let mut page = crate::bidi::Browser::launch(browser, boot).map_err(late)?;
    let navigated = (started + Duration::from_secs(NAVIGATE_SECONDS))
        .min(deadline.checked_sub(READ_RESERVE).unwrap_or(deadline))
        .max(Instant::now());
    let loaded = page.navigate(url, navigated).map_err(late)?;
    read(&mut page, loaded, deadline).map_err(late)
}

/// The rendered document at `url`, as HTML, within `budget`: what [`page_text`] reads for `web_read`.
pub fn dump_with(browser: &std::path::Path, url: &str, budget: Duration) -> Result<String, String> {
    on_page(browser, url, budget, |page, loaded, deadline| {
        if !loaded {
            return Err("timed out".to_string());
        }
        page.eval("document.documentElement.outerHTML", deadline)
    })
}

pub const RESULTS_SCRIPT: &str = r#"JSON.stringify(Array.from(document.querySelectorAll('a[data-testid="result-title-a"], a.result__a')).map(a => {
  const root = a.closest('article') || a.closest('[data-testid="result"]') || a.closest('.result') || a.closest('.result__body') || a.parentElement;
  const snip = root && (root.querySelector('[data-result="snippet"]') || root.querySelector('span[data-testid="result-snippet"]') || root.querySelector('.result__snippet'));
  return {title: (a.innerText || "").trim(), url: a.href, snippet: snip ? (snip.innerText || "").trim() : ""};
}).filter(r => r.url.startsWith('http')))"#;

pub fn search_with(
    browser: &std::path::Path,
    url: &str,
    budget: Duration,
) -> Result<Vec<Hit>, String> {
    on_page(browser, url, budget, |page, _loaded, deadline| {
        let mut looked = false;
        loop {
            let raw = match page.eval(RESULTS_SCRIPT, deadline) {
                Ok(raw) => raw,
                // The page answered before and showed nothing: a later look that runs out of time still found nothing,
                // and "no results" is what the model can act on, where "did not finish" reads as a broken tool.
                Err(_) if looked => return Ok(Vec::new()),
                Err(why) => return Err(why),
            };
            looked = true;
            let hits: Vec<Hit> = serde_json::from_str::<Vec<serde_json::Value>>(&raw)
                .unwrap_or_default()
                .iter()
                .map(|hit| Hit {
                    title: hit["title"].as_str().unwrap_or_default().to_string(),
                    url: hit["url"].as_str().unwrap_or_default().to_string(),
                    snippet: hit["snippet"].as_str().unwrap_or_default().to_string(),
                })
                .filter(|hit| !hit.url.is_empty() && !hit.title.is_empty())
                .collect();
            if !hits.is_empty() || Instant::now() + Duration::from_millis(500) >= deadline {
                return Ok(hits);
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    })
}

pub fn page_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 4 + 16);
    // `<script>` and `<style>` hold RAW TEXT in HTML: their contents are not markup, so a tag scanner must skip
    // to the element's own close rather than read the source as content. `<head>`/`<title>` nest normally and
    // are counted, since a title is an element whose text simply should not be read.
    let mut head_hidden = 0usize;
    // The raw element we are inside, remembered by its full tag name so `</script>` closes exactly `<script ...>`
    // and nothing else. Empty means not inside one.
    let mut raw_element = String::new();
    // Lower-cased on a copy: `make_ascii_lowercase` can widen bytes, and every slice below indexes the original.
    let mut lower = html.to_string();
    lower.make_ascii_lowercase();
    let mut offset = 0usize;
    while let Some(rel) = lower[offset..].find('<') {
        let start = offset + rel;
        let Some(end_rel) = lower[start..].find('>') else {
            break;
        };
        let tag_end = start + end_rel + 1;
        if !raw_element.is_empty() {
            // Inside a script or a style there is nothing to emit until its closing tag shows up.
            let close = format!("</{raw_element}>");
            match lower[start..].find(&close) {
                Some(rel_close) => {
                    offset = start + rel_close + close.len();
                    raw_element.clear();
                }
                None => offset = html.len(),
            }
            continue;
        }
        out.push_str(&html[offset..start]);
        let name_start = start + 1;
        let name_full = lower[name_start..start + end_rel].trim();
        // The tag's NAME, without its attributes or its closing slash: `<p class="x">` is a `p`, and comparing
        // the whole attribute string against BLOCK_TAGS matched nothing, which flattened every page to one line.
        let name = name_full
            .trim_start_matches('/')
            .split([' ', '\t', '\n'])
            .next()
            .unwrap_or("");
        let closing = name_full.starts_with('/');
        if RAW_ELEMENTS
            .iter()
            .any(|element| name.starts_with(*element))
        {
            // Reached only when not already inside a raw element (that case is skipped above), so an opening tag
            // here always starts one. A stray `</script>` outside one matches the branch and changes nothing.
            if !closing {
                raw_element = name.trim().to_string();
            }
        } else if name.starts_with("head") || name.starts_with("title") {
            if closing {
                head_hidden = head_hidden.saturating_sub(1);
            } else {
                head_hidden += 1;
            }
        } else if head_hidden == 0 {
            // A block-level tag is a line break in the reading order; anything else just separates words.
            if BLOCK_TAGS.iter().any(|block| name.starts_with(*block)) {
                out.push('\n');
            } else {
                out.push(' ');
            }
        }
        offset = tag_end;
    }
    if offset < html.len() {
        out.push_str(&html[offset..]);
    }
    // Anything still inside an unclosed raw element is swallowed with it, as a browser would.
    let unescaped = unescape(&out);
    unescaped
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<&str>>()
        .join("\n")
}

const BLOCK_TAGS: [&str; 12] = [
    "p", "div", "li", "tr", "h1", "h2", "h3", "h4", "br", "article", "section", "table",
];

/// Elements whose contents are raw text rather than markup.
const RAW_ELEMENTS: [&str; 2] = ["script", "style"];

fn unescape(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

pub fn query_for(setting: &str, budget: Duration) -> impl Fn(&str) -> Result<Vec<Hit>, String> {
    let browser = firefox_path(setting);
    move |query: &str| {
        let browser = browser.clone()?;
        Ok(crate::web_tools::dedupe(search_with(
            &browser,
            &duckduckgo(query),
            budget,
        )?))
    }
}

/// One page: navigate, strip to text. The wall and emptiness checks are `web_tools`' and run on the result.
pub fn read_page_for(setting: &str, budget: Duration) -> impl Fn(&str) -> Result<String, String> {
    let browser = firefox_path(setting);
    move |url: &str| {
        let browser = browser.clone()?;
        let html = dump_with(&browser, url, budget)?;
        Ok(page_text(&html))
    }
}

/// Whether a step's web tools can be offered, and why not when they cannot.
pub fn availability(firefox: &str) -> (bool, String) {
    if firefox.trim().is_empty() || firefox.trim().eq_ignore_ascii_case("off") {
        return (false, String::new());
    }
    match crate::web_browser::firefox_path(firefox) {
        Ok(_) => (true, String::new()),
        Err(reason) => (false, reason),
    }
}

pub fn run_tool(
    step: &str,
    firefox: &str,
    asked: &crate::exchanges::ToolCall,
) -> Option<(String, Option<String>)> {
    use crate::tools::Tool;
    let name = asked.name.as_str();
    // §02 §1 / §09 §10: the browser legs launch a process instead of dialing a socket, so nothing else
    // timed them. The clock runs around the whole call — every rung of the ladder, or the one page — and
    // the row is filed before the answer is handed on, so a caller that then chokes on it still leaves
    // its request behind.
    if name == Tool::WebSearch.name() {
        let started = crate::server_leg::epoch_ms();
        let ask = query_for(firefox, ladder_slice());
        let (answer, line) = crate::web_tools::search(step, &asked.args, &ask);
        record_call(
            step,
            crate::web_request_log::KIND_SEARCH,
            &asked.args,
            &answer,
            started,
        );
        return Some((answer, line));
    }
    if name == Tool::WebRead.name() {
        let started = crate::server_leg::epoch_ms();
        let fetch = read_page_for(firefox, read_budget());
        let (answer, line) = crate::web_tools::read_call(step, &asked.args, &fetch);
        record_call(
            step,
            crate::web_request_log::KIND_READ,
            &asked.args,
            &answer,
            started,
        );
        return Some((answer, line));
    }
    None
}

fn record_call(step: &str, kind: &str, asked: &str, answer: &str, started: i64) {
    let outcome = match crate::web_request_log::refusal_reason(answer) {
        Some(reason) => crate::requests::Outcome::Error(reason),
        None => crate::requests::Outcome::Ok,
    };
    crate::web_request_log::record(
        step,
        kind,
        asked,
        answer,
        started,
        crate::server_leg::epoch_ms(),
        outcome,
    );
}

pub fn dispatch(step: &str, firefox: &str, asked: &crate::exchanges::ToolCall) -> Option<String> {
    let (answer, line) = run_tool(step, firefox, asked)?;
    if let Some(line) = line {
        crate::ui::window::log_line(&line);
    }
    Some(answer)
}

pub fn duckduckgo(query: &str) -> String {
    // `NAIVEPOST_SEARCH_URL` names another engine page, for a test that serves the result page itself (the
    // same kind of seam as `NAIVEPOST_FFPROBE`): the browser, the protocol and the reading stay the real ones.
    let base = std::env::var("NAIVEPOST_SEARCH_URL")
        .ok()
        .filter(|url| !url.trim().is_empty())
        .unwrap_or_else(|| "https://duckduckgo.com/".to_string());
    format!("{base}?q={}", percent_encode(query))
}

fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(*byte as char)
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// The whole ladder's budget divided among its rungs (§2's one 45 s per call, three queries sharing it).
pub fn ladder_slice() -> Duration {
    let (total, rungs) = tools::web_ladder_budget();
    Duration::from_secs(total / rungs.max(1) as u64)
}

/// A read's whole budget: one page, one browser, the full 45 s.
pub fn read_budget() -> Duration {
    Duration::from_secs(tools::WEB_CALL_SECONDS)
}
