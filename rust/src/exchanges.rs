//! The model exchange log (spec/03-shell.md §7).

use std::fs;
use std::path::{Path, PathBuf};

use crate::layout::Tree;

pub const LLM_DIR: &str = "llm";

pub const CUT_OFF: &str = "\u{2014} cut off at the model's token limit";

const PREVIEW_CHARS: usize = 110;

pub const REPLY_PENDING: &str = "reply pending";

const CUT_OFF_PLAIN: &str = "cut off at the model's token limit";

/// `MMDD-HHMMSS-<first step>.html`, spaces written `-` so the link the log opens holds none.
pub fn page_name(stamp: &str, first_step: &str) -> String {
    format!("{stamp}-{}.html", first_step.replace(' ', "-"))
}

/// Which of the model's two jobs a call belongs to (05-cut and 06-narrate split thinking from executing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Thinking,
    Execute,
}

impl Mode {
    fn label(self) -> &'static str {
        match self {
            Self::Thinking => "thinking",
            Self::Execute => "execute",
        }
    }
}

/// A picture goes as its data URL, so the page shows what the model saw without a second copy of frames.
#[derive(Debug, Clone)]
pub enum Part {
    Text(String),
    Image(String),
    /// A tool the model called in this assistant turn, sent back with it so the next round knows which answer is
    /// whose (`tool_calls` on the wire, each `tool` message answering the next in order).
    Call {
        name: String,
        args: String,
    },
}

impl Part {
    fn text_len(&self) -> usize {
        match self {
            Self::Text(text) => text.len(),
            Self::Image(_) => 0,
            Self::Call { name, args } => name.len() + args.len(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Message {
    pub role: String,
    pub parts: Vec<Part>,
}

impl Message {
    fn text_len(&self) -> usize {
        self.parts.iter().map(Part::text_len).sum()
    }
}

#[derive(Debug, Clone)]
pub struct ToolCall {
    pub name: String,
    pub args: String,
    pub result: String,
}

#[derive(Debug, Clone)]
pub struct Call {
    pub step: String,
    pub model: String,
    pub mode: Mode,
    pub took_secs: u64,
    /// The share of `took_secs` spent reasoning.
    pub thinking_secs: Option<u64>,
    pub messages: Vec<Message>,
    pub reply: String,
    pub reasoning: Option<String>,
    pub tool_calls: Vec<ToolCall>,
    pub cut_off: bool,
    pub error: Option<String>,
}

impl Call {
    /// Bytes of text and number of images.
    pub fn sent(&self) -> (usize, usize) {
        let text = self.messages.iter().map(Message::text_len).sum();
        let images = self
            .messages
            .iter()
            .flat_map(|message| message.parts.iter())
            .filter(|part| matches!(part, Part::Image(_)))
            .count();
        (text, images)
    }
}

pub fn size_of(bytes: usize) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let bytes = bytes as f64;
    if bytes < KB {
        format!("{bytes:.0} B")
    } else if bytes < MB {
        format!("{:.1} kB", bytes / KB)
    } else {
        format!("{:.1} MB", bytes / MB)
    }
}

/// §5's size line: always kB with one decimal, a megabyte too (`1536.0 kB`).
pub fn kb_of(bytes: usize) -> String {
    format!("{:.1} kB", bytes as f64 / 1024.0)
}

pub fn duration_of(secs: u64) -> String {
    let (hours, rest) = (secs / 3600, secs % 3600);
    if hours > 0 {
        return format!("{hours}h{:02}m{:02}s", rest / 60, rest % 60);
    }
    if secs >= 60 {
        return format!("{}m{:02}s", secs / 60, secs % 60);
    }
    format!("{secs}s")
}

pub fn preview(reply: &str) -> String {
    let tail = match reply.rfind("</think>") {
        Some(end) => &reply[end + "</think>".len()..],
        None => reply,
    };
    let collapsed = tail.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = collapsed.chars().collect();
    if chars.len() > PREVIEW_CHARS {
        let head: String = chars[..PREVIEW_CHARS].iter().collect();
        return format!("{head}\u{2026}");
    }
    collapsed
}

/// With the reasoning time when there was any: minutes of thinking behind two sentences is worth naming (§8).
fn came_back(call: &Call) -> String {
    let mut line = format!(
        ">>> {}: {} came back in {}",
        call.step,
        size_of(call.reply.len()),
        duration_of(call.took_secs)
    );
    if let Some(thinking) = call.thinking_secs {
        line.push_str(&format!(", after {} of thinking", duration_of(thinking)));
    }
    if call.cut_off {
        line.push_str(&format!(" {CUT_OFF}"));
    }
    line
}

/// Steps that ask once per piece of a stage: hundreds of requests in one ▶ Prepare or Produce.
pub const BATCH_STEPS: &[&str] = &[
    crate::fix_transcripts::FIX_STEP,
    crate::describe::STEP,
    crate::text_gate::STEP,
    crate::joins::STEP,
    crate::produce_translate_ask::STEP,
];

/// A batch step's routine line about one call, left out of the log pane ([`crate::log_shown`]); failures and empty
/// answers are not routine. The record and log file keep every line.
pub fn is_batch_call_line(line: &str) -> bool {
    BATCH_STEPS.iter().any(|step| {
        let Some(said) = line.strip_prefix(&format!(">>> {step}: ")) else {
            return false;
        };
        said.contains(" went to the LLM")
            || said.contains(" came back in ")
            || said.starts_with("the model called ")
    })
}

pub const REPLY_BEGINS: &str = ">>>   the reply begins: ";

pub fn log_lines(call: &Call) -> Vec<String> {
    let (text, images) = call.sent();
    let mut lines = vec![format!(
        ">>> {}: {} of text and {images} image(s) went to the LLM",
        call.step,
        kb_of(text)
    )];

    if let Some(err) = &call.error {
        lines.push(format!(
            ">>> {}: the call failed after {}: {err}",
            call.step,
            duration_of(call.took_secs)
        ));
        return lines;
    }

    lines.push(came_back(call));

    // Only what the model called counts: with no call the record carries the request's nameless tool results.
    let made: Vec<ToolCall> = call
        .tool_calls
        .iter()
        .filter(|asked| !asked.name.trim().is_empty())
        .cloned()
        .collect();
    if call.reply.trim().is_empty() && !made.is_empty() {
        // A reply of tool calls alone has no text and is an answer, not "nothing at all".
        lines.push(format!(
            ">>> {}: the model called {}",
            call.step,
            called_tools(&made)
        ));
    } else if call.reply.trim().is_empty() {
        lines.push(format!(
            ">>> {}: the model answered nothing at all",
            call.step
        ));
    } else {
        lines.push(format!("{REPLY_BEGINS}{}", preview(&call.reply)));
    }
    lines
}

/// By name, a repeat counted: `add_segment ×3, finish_cut`.
fn called_tools(calls: &[ToolCall]) -> String {
    let mut named: Vec<(&str, usize)> = Vec::new();
    for call in calls {
        match named
            .iter_mut()
            .find(|(name, _)| *name == call.name.as_str())
        {
            Some((_, count)) => *count += 1,
            None => named.push((call.name.as_str(), 1)),
        }
    }
    named
        .iter()
        .map(|(name, count)| {
            if *count > 1 {
                format!("{name} \u{d7}{count}")
            } else {
                name.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn link_line(page_rel: &str) -> String {
    format!(">>>   this run's exchanges, images included: {page_rel}")
}

pub fn result_outcome(result: &str) -> Option<&'static str> {
    if result.trim().is_empty() {
        return Some("answered nothing");
    }
    let refused = serde_json::from_str::<serde_json::Value>(result)
        .ok()
        .and_then(|value| {
            value
                .get("error")
                .and_then(serde_json::Value::as_str)
                .filter(|reason| !reason.trim().is_empty())
                .map(|_| ())
        })
        .is_some();
    refused.then_some("refused")
}

fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn page_head(name: &str) -> String {
    format!(
        "<!doctype html>\n<html><head><meta charset=\"utf-8\">\n\
         <title>{name} -- Naivepost run</title>\n<style>{CSS}</style></head><body>\n",
        name = esc(name)
    )
}

const CSS: &str = "body{font:14px/1.5 monospace;margin:1em}\
h1{font-size:1.15em;margin:1.2em 0 .2em}\
h2{margin:1.4em 0 .2em}\
.meta{color:#666}\
.msg{border-left:2px solid #ccc;padding-left:.6em;margin:.4em 0}\
.role{font-weight:bold}\
pre{white-space:pre-wrap;margin:.2em 0}\
img{max-width:480px;display:block;margin:.3em 0}\
.note{color:#a00}";

/// Model, mode, and the pending marker or the outcome (§7).
pub fn meta_line(call: &Call, answered: bool) -> String {
    let tail = if !answered {
        REPLY_PENDING.to_string()
    } else if let Some(err) = &call.error {
        err.clone()
    } else if call.cut_off {
        CUT_OFF_PLAIN.to_string()
    } else if call.reply.trim().is_empty() && call.tool_calls.is_empty() {
        "answered nothing at all".to_string()
    } else {
        duration_of(call.took_secs)
    };
    format!(
        "{} \u{b7} {} \u{b7} {}",
        esc(&call.model),
        call.mode.label(),
        esc(&tail)
    )
}

fn tool_word(tool: &ToolCall, index: usize) -> String {
    if tool.name.is_empty() {
        return esc(&format!("result #{}", index + 1));
    }
    esc(&tool.name)
}

pub fn section_html(seq: usize, call: &Call) -> String {
    section_in_state(seq, call, true)
}

/// The messages are sent, so they belong on disk now; no reply or notes yet.
pub fn section_html_pending(seq: usize, call: &Call) -> String {
    section_in_state(seq, call, false)
}

fn section_in_state(seq: usize, call: &Call, answered: bool) -> String {
    let mut html = format!(
        "<section><h1>{seq}. {step}</h1>\n<p class=\"meta\">{meta}</p>\n",
        step = esc(&call.step),
        meta = meta_line(call, answered)
    );

    for message in &call.messages {
        html.push_str(&format!(
            "<div class=\"msg\"><h2 class=\"role\">{}:</h2>",
            esc(&message.role)
        ));
        for part in &message.parts {
            match part {
                Part::Text(text) => html.push_str(&format!("\n<pre>{}</pre>", esc(text))),
                Part::Image(url) => html.push_str(&format!("\n<img src=\"{}\">", esc(url))),
                Part::Call { name, args } => html.push_str(&format!(
                    "\n<pre>[called {}({})]</pre>",
                    esc(name),
                    esc(args)
                )),
            }
        }
        html.push_str("</div>\n");
    }

    if !answered {
        return html;
    }

    if let Some(reasoning) = &call.reasoning {
        html.push_str(&format!(
            "<details><summary>reasoning</summary><pre>{}</pre></details>\n",
            esc(reasoning)
        ));
    }

    for (index, tool) in call.tool_calls.iter().enumerate() {
        html.push_str(&format!(
            "<div class=\"tool\"><span class=\"role\">{}</span>(<pre>{}</pre>)\n<pre>{}</pre>{}</div>\n",
            tool_word(tool, index),
            esc(&tool.args),
            esc(&tool.result),
            // §7's notes cover cut-off and empty answers; this is the same one level down, for a refused tool.
            match result_outcome(&tool.result) {
                Some(outcome) => format!("<span class=\"note\">{outcome}</span>"),
                None => String::new(),
            }
        ));
    }

    if let Some(err) = &call.error {
        html.push_str(&format!("<p class=\"note\">{}</p>\n</section>\n", esc(err)));
        return html;
    }

    if call.reply.trim().is_empty() && call.tool_calls.is_empty() {
        html.push_str("<p class=\"note\">the model answered nothing at all</p>\n");
    } else if !call.reply.trim().is_empty() {
        html.push_str(&format!("<pre>{}</pre>\n", esc(&call.reply)));
    }
    // §7 notes each of the model's own calls on the reply as `[tool call name(args)]`; a nameless entry is the
    // previous round's result.
    for tool in call.tool_calls.iter().filter(|tool| !tool.name.is_empty()) {
        // The block's own verdict, so the two can never disagree.
        let line = crate::exchange_leg::call_line(tool);
        html.push_str(&format!("<p>{}</p>\n", esc(&line)));
    }
    if call.cut_off {
        html.push_str("<p class=\"note\">cut off at the model's token limit</p>\n");
    }
    html.push_str("</section>\n");
    html
}

/// Sections in call order, written when the request goes out, as the reply streams, and whole at the end.
pub struct Page {
    name: String,
    dir: PathBuf,
    seq: usize,
    sections: Vec<String>,
    open: Option<usize>,
    streamed_raw: Option<String>,
}

impl Page {
    pub fn start(tree: &Tree, stamp: &str, first_step: &str) -> Page {
        Page {
            name: page_name(stamp, first_step),
            dir: tree.llm_dir(),
            seq: 0,
            sections: Vec::new(),
            open: None,
            streamed_raw: None,
        }
    }

    pub fn rel(&self) -> String {
        format!("{LLM_DIR}/{}", self.name)
    }

    /// The call's own lines, then the page link the first time only.
    pub fn record(&mut self, call: &Call) -> Vec<String> {
        let mut lines = self.begin(call);
        lines.extend(self.complete(call));
        lines
    }

    /// Filed and on disk before the model has said a word.
    pub fn begin(&mut self, call: &Call) -> Vec<String> {
        self.seq += 1;
        self.sections.push(section_html_pending(self.seq, call));
        self.open = Some(self.seq - 1);
        self.write();

        let (text, images) = call.sent();
        let mut lines = vec![format!(
            ">>> {}: {} of text and {images} image(s) went to the LLM",
            call.step,
            kb_of(text)
        )];
        if self.seq == 1 {
            lines.push(link_line(&self.rel()));
        }
        lines
    }

    pub fn stream(&mut self, text: &str) -> Option<String> {
        let open = self.open?;
        if text.is_empty() {
            return None;
        }
        let stored = std::mem::take(&mut self.sections[open]);
        // The reply is carried in `streamed_raw`, never read back out of the escaped HTML.
        let head = match stored.find(STREAM_MARK) {
            Some(at) => stored[..at].to_string(),
            None => stored.clone(),
        };
        let streamed = format!("{}{text}", self.streamed_raw.take().unwrap_or_default());
        // Whatever came after the open `<pre>` stays after it, so a later section cannot be swallowed.
        let tail = match stored.rfind(CLOSE_PRE) {
            Some(at) => stored[at + CLOSE_PRE.len()..].to_string(),
            None => String::new(),
        };
        self.streamed_raw = Some(streamed.clone());
        // The meta line drops `reply pending` with the first fragment.
        let head = mark_answered(head);
        self.sections[open] = format!("{head}{STREAM_PRE}{}{CLOSE_PRE}\n{tail}", esc(&streamed));
        self.write();
        Some(streamed)
    }

    /// The streamed fragment is replaced, not repeated.
    pub fn complete(&mut self, call: &Call) -> Vec<String> {
        let began = self.open.is_some();
        if let Some(open) = self.open.take() {
            self.streamed_raw = None;
            self.sections[open] = section_html(open + 1, call);
            self.write();
        }
        // The size that went out was said by [`Page::begin`].
        let lines = log_lines(call);
        if began {
            lines.into_iter().skip(1).collect()
        } else {
            lines
        }
    }

    fn write(&mut self) {
        let _ = write_page(&self.dir, &self.name, &self.sections);
    }
}

#[derive(Default)]
pub struct RunLog {
    page: Option<Page>,
}

impl RunLog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn page_rel(&self) -> Option<String> {
        self.page.as_ref().map(Page::rel)
    }

    /// A page opened mid-call shows the request with `reply pending`, then grows.
    pub fn begin(&mut self, tree: &Tree, stamp: &str, step: &str, call: &Call) -> Vec<String> {
        if self.page.is_none() {
            self.page = Some(Page::start(tree, stamp, step));
        }
        self.page.as_mut().expect("just opened above").begin(call)
    }

    pub fn stream(&mut self, text: &str) -> Option<String> {
        self.page.as_mut()?.stream(text)
    }

    pub fn complete(&mut self, tree: &Tree, stamp: &str, step: &str, call: &Call) -> Vec<String> {
        if self.page.is_none() {
            self.page = Some(Page::start(tree, stamp, step));
        }
        self.page
            .as_mut()
            .expect("just opened above")
            .complete(call)
    }

    pub fn record(&mut self, tree: &Tree, stamp: &str, step: &str, call: &Call) -> Vec<String> {
        if self.page.is_none() {
            self.page = Some(Page::start(tree, stamp, step));
        }
        let page = self.page.as_mut().expect("just opened above");
        page.record(call)
    }

    /// A queue reset ends the run; answers the closed page's name.
    pub fn reset(&mut self) -> Option<String> {
        self.page.take().map(|page| page.rel())
    }
}

/// Where a call's streamed reply begins, so `stream` grows it and `complete` replaces it wholesale.
const STREAM_MARK: &str = "<!--streamed:";

/// The reply grows inside its own `<pre>`, in the shape it will end in (§7).
const STREAM_PRE: &str = "<pre><!--streamed:";

const CLOSE_PRE: &str = concat!("</", "pre>");

fn mark_answered(section: String) -> String {
    section.replace(REPLY_PENDING, "arriving")
}

/// One write: a half-written file would look like an exchange that never happened.
fn write_page(dir: &Path, name: &str, sections: &[String]) -> Result<(), String> {
    let mut body = page_head(name);
    for section in sections {
        body.push_str(section);
    }
    body.push_str("</body></html>\n");

    fs::create_dir_all(dir).map_err(|err| format!("could not keep the exchange: {err}"))?;
    fs::write(dir.join(name), body).map_err(|err| format!("could not keep the exchange: {err}"))
}
