//! F6.1: 09 §2's web tools, `web_search` and `web_read`: what they promise, with the browser behind the
//! [`Query`] / [`ReadPage`] closures.

use serde::Deserialize;

use crate::tool_loop;
use crate::tools::{self, Tool};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

impl Hit {
    fn is_empty(&self) -> bool {
        self.title.trim().is_empty() && self.url.trim().is_empty() && self.snippet.trim().is_empty()
    }
}

/// One query of the ladder; an `Err` query is skipped to the next rung (§2).
pub type Query = dyn Fn(&str) -> Result<Vec<Hit>, String>;

/// One page's text; an `Err` comes back as a sentence, never a failed job.
pub type ReadPage = dyn Fn(&str) -> Result<String, String>;

/// §2: verbatim from prompts/tools.md, the only place the model is told when to reach for the tool.
pub const WEB_SEARCH_DESCRIPTION: &str = "Look up a fact you are about to write into the video and would \
otherwise guess: what a named thing is, does or costs, a name's spelling, a number. Only for something the \
material does not contain, and only when the user context asks for a detail you do not have -- not to \
understand the session, not to check what you have already been told. Give three queries at once, from broad to \
narrow -- the game, the game and the thing, the thing's exact name -- and you get the narrowest one that found \
anything.";

/// prompts/tools.md's three argument lines; all required, as the prompt asks for three queries at once.
pub const WEB_SEARCH_ARGUMENTS: [(&str, &str); 3] = [
    ("broad", "the general subject, e.g. the game"),
    ("medium", "the subject and the thing"),
    (
        "narrow",
        "the thing's exact name, as the user context spells it",
    ),
];

pub const WEB_READ_DESCRIPTION: &str =
    "Read one page from a web_search result, by its URL, when the snippet did \
not say enough. Returns the page's text, shortened.";

/// §2 S1; only these have one yet: a name-only offer beats an invented instruction.
pub fn description(tool: &Tool) -> Option<&'static str> {
    match tool {
        Tool::WebSearch => Some(WEB_SEARCH_DESCRIPTION),
        Tool::WebRead => Some(WEB_READ_DESCRIPTION),
        Tool::DescribeFrames => Some(crate::tools::describe::DESCRIBE_FRAMES_SAYS),
        Tool::TranslateLines => Some(crate::produce_translate_ask::TRANSLATE_LINES_SAYS),
        Tool::FixLine => Some(crate::tools::fix::FIX_LINE_SAYS),
        Tool::RemoveAtJoin => Some(crate::tools::textedit::REMOVE_AT_JOIN_SAYS),
        Tool::NameSpeakers => Some(crate::who::NAME_SPEAKERS_SAYS),
        Tool::ReadSource => Some(crate::plan_ask::READ_SOURCE_SAYS),
        Tool::NoteSource => Some(crate::plan_ask::NOTE_SOURCE_SAYS),
        Tool::SetOutline => Some(crate::plan_ask::SET_OUTLINE_SAYS),
        Tool::SetScript => Some(crate::plan_ask::SET_SCRIPT_SAYS),
        Tool::WriteCard => Some(crate::plan_ask::WRITE_CARD_SAYS),
        _ => None,
    }
}

pub fn schemas(offered: &[Tool]) -> Vec<serde_json::Value> {
    tool_loop::schemas(offered, &description)
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SearchArgs {
    #[serde(default)]
    pub broad: String,
    #[serde(default)]
    pub medium: String,
    #[serde(default)]
    pub narrow: String,
}

impl SearchArgs {
    /// A failure comes back in [`tools::error`]'s shape naming what is wrong (S6: an answer, not a failed job).
    pub fn from_json(args: &str) -> Result<Self, String> {
        serde_json::from_str(args).map_err(|problem| {
            tools::error(&format!(
                "web_search: could not read the arguments: {problem}"
            ))
        })
    }
}

pub fn read_url(args: &str) -> Result<String, String> {
    #[derive(Deserialize)]
    struct Args {
        #[serde(default)]
        url: String,
    }
    let parsed: Args = serde_json::from_str(args).map_err(|problem| {
        tools::error(&format!(
            "web_read: could not read the arguments: {problem}"
        ))
    })?;
    if parsed.url.trim().is_empty() {
        return Err(tools::error("web_read: no url given"));
    }
    Ok(parsed.url)
}

pub fn queries<'a>(broad: &'a str, medium: &'a str, narrow: &'a str) -> Vec<&'a str> {
    [broad, medium, narrow]
        .into_iter()
        .map(str::trim)
        .filter(|rung| !rung.is_empty())
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ladder {
    pub used: String,
    pub hits: Vec<Hit>,
}

/// Ask broad → medium → narrow, stopping at the first rung that found nothing after one answered (§2).
/// Every rung errored → the last error (a broken network is not an empty web); nothing found → `Ok`, no hits.
pub fn climb(ask: &Query, broad: &str, medium: &str, narrow: &str) -> Result<Ladder, String> {
    let mut best: Option<Ladder> = None;
    let mut last_error: Option<String> = None;
    for rung in queries(broad, medium, narrow) {
        match ask(rung) {
            Err(problem) => last_error = Some(problem),
            Ok(hits) => {
                let hits = dedupe(hits);
                if hits.is_empty() {
                    if best.is_some() {
                        break;
                    }
                    continue;
                }
                best = Some(Ladder {
                    used: rung.to_string(),
                    hits,
                });
            }
        }
    }
    match best {
        Some(found) => Ok(found),
        None => match last_error {
            Some(problem) => Err(problem),
            None => Ok(Ladder {
                used: String::new(),
                hits: Vec::new(),
            }),
        },
    }
}

/// Dedupe by URL and cap at `P.eng.searchHits`, so one page under two tracking URLs does not use up the rows.
pub fn dedupe(hits: impl IntoIterator<Item = Hit>) -> Vec<Hit> {
    let mut seen: Vec<String> = Vec::new();
    let mut kept = Vec::new();
    for hit in hits {
        if hit.is_empty() || seen.contains(&hit.url) {
            continue;
        }
        seen.push(hit.url.clone());
        kept.push(hit);
        if kept.len() == tools::WEB_SEARCH_MAX_HITS {
            break;
        }
    }
    kept
}

/// Header naming the answering query, then numbered hits; no hits is one sentence (empty reads as broken).
pub fn format_hits(ladder: &Ladder) -> String {
    if ladder.hits.is_empty() {
        return "No results for any of the three queries.".to_string();
    }
    let mut out = format!("Results for {:?}:\n", ladder.used);
    for (index, hit) in ladder.hits.iter().enumerate() {
        out.push_str(&format!("{}. {}\n   {}\n", index + 1, hit.title, hit.url));
        if !hit.snippet.trim().is_empty() {
            out.push_str(&format!("   {}\n", hit.snippet));
        }
    }
    out
}

/// Phrases meaning the page is a wall, each refused by name so the model can pick another result.
pub const BOT_WALLS: [&str; 11] = [
    "just a moment",
    "checking your browser",
    "verify you are human",
    "verifying you are human",
    "are you human",
    "press and hold",
    "please enable javascript and cookies",
    "attention required",
    "access denied",
    "403 forbidden",
    "too many requests",
];

pub fn page_issue(text: &str) -> Option<String> {
    let lowered = text.trim().to_lowercase();
    if lowered.is_empty() {
        return Some("the page had no text".to_string());
    }
    if let Some(wall) = BOT_WALLS.iter().find(|wall| lowered.contains(*wall)) {
        return Some(bot_wall_issue(wall));
    }
    if lowered.chars().count() < MIN_PAGE_CHARS {
        return Some("the page had almost no text (blocked, or not loaded)".to_string());
    }
    None
}

/// §2's "almost no text" bound, in characters.
pub const MIN_PAGE_CHARS: usize = 200;

pub fn bot_wall_issue(wall: &str) -> String {
    format!("the page is behind a bot wall ({wall})")
}

pub fn clip_page(text: &str) -> String {
    clip_to(text, tools::WEB_READ_MAX_BYTES)
}

pub fn clip_to(text: &str, bytes: usize) -> String {
    if text.len() <= bytes {
        return text.to_string();
    }
    let mut cut = bytes;
    while cut > 0 && !text.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{} …", &text[..cut])
}

/// One page as the model sees it; every problem is `web_read failed: <reason>` (§2), an answer (S6).
pub fn read(url: &str, fetch: &ReadPage) -> String {
    read_within(url, fetch, tools::WEB_READ_MAX_BYTES)
}

/// [`read`] with the length a caller reads to: Plan's `read_source` takes a whole story (§3.14).
pub fn read_within(url: &str, fetch: &ReadPage, bytes: usize) -> String {
    match fetch(url) {
        Err(problem) => format!("web_read failed: {problem}"),
        Ok(text) => match page_issue(&text) {
            Some(reason) => format!("web_read failed: {reason}"),
            None => clip_to(&text, bytes),
        },
    }
}

/// The reason a step got no web tools, as §2 logs it once; `None` when it does. Flatpak first: inside a
/// sandbox a named firefox cannot be reached.
pub fn unavailable_log(
    step: &str,
    firefox: &str,
    flatpak: bool,
    found: bool,
    stat_error: &str,
) -> Option<String> {
    if flatpak {
        return Some(format!(">>> {step}: no web search inside Flatpak"));
    }
    let firefox = firefox.trim();
    if firefox.is_empty() {
        return Some(format!(">>> {step}: no web search (no firefox found -- name one in the settings, or set it to off)"));
    }
    if firefox.eq_ignore_ascii_case("off") {
        return Some(format!(">>> {step}: no web search (web search is off)"));
    }
    if found {
        return None;
    }
    let reason = if stat_error.is_empty() {
        "not found"
    } else {
        stat_error
    };
    Some(format!(">>> {step}: no web search (firefox: {reason})"))
}

pub fn filter(tools: &[Tool], available: bool) -> Vec<Tool> {
    if available {
        return tools.to_vec();
    }
    tools
        .iter()
        .copied()
        .filter(|tool| !matches!(tool, Tool::WebSearch | Tool::WebRead))
        .collect()
}

pub fn searched_log(
    step: &str,
    broad: &str,
    medium: &str,
    narrow: &str,
    hits: usize,
    used: &str,
) -> String {
    format!(
        ">>> {step}: searched {broad:?} / {medium:?} / {narrow:?} -- {hits} result(s) for {used:?}"
    )
}

pub fn read_log(step: &str, url: &str, characters: usize) -> String {
    format!(">>> {step}: read {url} ({characters} characters)")
}

pub fn search(step: &str, args: &str, ask: &Query) -> (String, Option<String>) {
    let args = match SearchArgs::from_json(args) {
        Ok(args) => args,
        Err(problem) => return (problem, None),
    };
    match climb(ask, &args.broad, &args.medium, &args.narrow) {
        Err(problem) => (format!("web_search failed: {problem}"), None),
        Ok(ladder) => {
            let hits = ladder.hits.len();
            let log = searched_log(
                step,
                &args.broad,
                &args.medium,
                &args.narrow,
                hits,
                &ladder.used,
            );
            (format_hits(&ladder), Some(log))
        }
    }
}

pub fn read_call(step: &str, args: &str, fetch: &ReadPage) -> (String, Option<String>) {
    read_call_within(step, args, fetch, tools::WEB_READ_MAX_BYTES)
}

pub fn read_call_within(
    step: &str,
    args: &str,
    fetch: &ReadPage,
    bytes: usize,
) -> (String, Option<String>) {
    let url = match read_url(args) {
        Ok(url) => url,
        Err(problem) => return (problem, None),
    };
    let page = read_within(&url, fetch, bytes);
    let log = read_log(step, &url, page.chars().count());
    (page, Some(log))
}
