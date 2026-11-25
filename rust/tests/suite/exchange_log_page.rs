//! §09-llm-and-tools#7-exchange-log — the exchange log page and its app-log verdicts, one test per clause of §7.

use std::fs;

use crate::common;
use common::temp_dir_created as temp_dir;
use naivepost::exchanges::{self, Call, Message, Mode, Page, Part, ToolCall, REPLY_PENDING};
use naivepost::layout::Tree;
use naivepost::tool_loop;

fn tree(tag: &str) -> Tree {
    Tree::new(temp_dir(tag).join("show.naivepost")).unwrap()
}

fn text(body: &str) -> Vec<Part> {
    vec![Part::Text(body.to_string())]
}

fn call(step: &str, text_bytes: usize, reply: &str) -> Call {
    Call {
        step: step.into(),
        model: "qwen3-32b".into(),
        mode: Mode::Thinking,
        took_secs: 0,
        thinking_secs: None,
        messages: vec![Message {
            role: "user".into(),
            parts: text(&"x".repeat(text_bytes)),
        }],
        reply: reply.into(),
        reasoning: None,
        tool_calls: Vec::new(),
        cut_off: false,
        error: None,
    }
}

#[test]
fn sec_09_llm_and_tools_7_exchange_log_s1_one_page_per_run_and_one_page_outside_a_run() {
    let first_tree = tree("s1");
    let mut log = exchanges::RunLog::new();
    assert!(!log.page_rel().is_some());
    assert_eq!(log.page_rel(), None);
    assert!(
        !first_tree.dir().join("llm").exists(),
        "nothing recorded, nothing on disk"
    );

    let lines = log.record(
        &first_tree,
        "0307-142201",
        "Describe",
        &call("Describe", 32, "described"),
    );
    assert!(log.page_rel().is_some());
    assert_eq!(
        log.page_rel().as_deref(),
        Some("llm/0307-142201-Describe.html")
    );
    assert!(
        lines
            .iter()
            .filter(|line| line.starts_with(">>>   this run's exchanges"))
            .count()
            == 1,
        "{lines:?}"
    );

    let second = log.record(
        &first_tree,
        "0307-142201",
        "Narrate",
        &call("Narrate", 40, "voiced"),
    );
    assert_eq!(
        second
            .iter()
            .filter(|line| line.contains("this run's exchanges"))
            .count(),
        0,
        "{second:?}"
    );
    assert_eq!(
        log.page_rel().as_deref(),
        Some("llm/0307-142201-Describe.html"),
        "the page keeps its first step's name"
    );
    let html = fs::read_to_string(first_tree.dir().join("llm/0307-142201-Describe.html")).unwrap();
    assert!(
        html.contains("<h1>1. Describe</h1>") && html.contains("<h1>2. Narrate</h1>"),
        "{html}"
    );

    assert_eq!(
        log.reset().as_deref(),
        Some("llm/0307-142201-Describe.html")
    );
    assert!(!log.page_rel().is_some());

    // The next call is a new run: its own page, named after its first step, with the link again.
    let tree2 = tree("s1b");
    let fresh = log.record(
        &tree2,
        "0307-150000",
        "Narrate",
        &call("Narrate", 40, "voiced"),
    );
    assert_eq!(
        log.page_rel().as_deref(),
        Some("llm/0307-150000-Narrate.html")
    );
    assert!(
        fresh
            .iter()
            .any(|line| line.ends_with("llm/0307-150000-Narrate.html")),
        "{fresh:?}"
    );
    assert!(tree2.dir().join("llm/0307-150000-Narrate.html").exists());
    assert_eq!(
        fs::read_dir(tree2.dir().join("llm")).unwrap().count(),
        1,
        "one page for the new run"
    );
}

#[test]
fn sec_09_llm_and_tools_7_exchange_log_s2_section_heading_and_message_roles() {
    let mut c = call("Describe", 16, "the slide changed");
    c.messages = vec![
        Message {
            role: "user".into(),
            parts: text("the prompt words"),
        },
        Message {
            role: "assistant".into(),
            parts: vec![
                Part::Image("data:image/jpeg;base64,AAAA".into()),
                Part::Text("what the picture shows".into()),
            ],
        },
    ];
    let html = exchanges::section_html(3, &c);

    assert!(html.contains("<h1>3. Describe</h1>"), "{html}");
    assert!(html.contains("<h2 class=\"role\">user:</h2>"), "{html}");
    assert!(
        html.contains("<h2 class=\"role\">assistant:</h2>"),
        "{html}"
    );
    assert!(html.contains("<pre>the prompt words</pre>"), "{html}");
    assert!(
        html.contains("<img src=\"data:image/jpeg;base64,AAAA\">"),
        "{html}"
    );

    let nasty = call("Cut", 8, "<script>alert(1)</script>");
    let safe = exchanges::section_html(1, &nasty);
    assert!(!safe.contains("<script>alert(1)</script>"), "{safe}");
    assert!(
        safe.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
        "{safe}"
    );
}

#[test]
fn sec_09_llm_and_tools_7_exchange_log_s3_meta_line_pending_then_outcome() {
    assert_eq!(REPLY_PENDING, "reply pending");

    let c = call("Describe", 32, "");
    let pending = exchanges::meta_line(&c, false);
    assert!(pending.contains(REPLY_PENDING), "{pending}");
    assert!(pending.contains("qwen3-32b"), "{pending}");
    assert!(pending.contains("thinking"), "{pending}");

    // Answered and normal: the duration stands in for the time field.
    let mut done = call("Cut", 32, "cut at 12 s");
    done.mode = Mode::Execute;
    done.took_secs = 45;
    let answered = exchanges::meta_line(&done, true);
    assert!(
        answered.contains("qwen3-32b") && answered.contains("execute") && answered.contains("45s"),
        "{answered}"
    );
    assert!(!answered.contains(REPLY_PENDING), "{answered}");

    let mut chopped = call("Cut", 32, "half an answer");
    chopped.cut_off = true;
    assert!(
        exchanges::meta_line(&chopped, true).contains("cut off at the model's token limit"),
        "{}",
        exchanges::meta_line(&chopped, true)
    );

    let blank = call("Cut", 32, "   ");
    assert!(
        exchanges::meta_line(&blank, true).contains("answered nothing at all"),
        "{}",
        exchanges::meta_line(&blank, true)
    );

    let failed = Call {
        error: Some("connection refused".into()),
        ..call("Cut", 32, "")
    };
    assert!(
        exchanges::meta_line(&failed, true).contains("connection refused"),
        "{}",
        exchanges::meta_line(&failed, true)
    );

    let t = tree("s3");
    let mut page = Page::start(&t, "0307-142201", "Cut");
    page.begin(&c);
    let opened = fs::read_to_string(t.dir().join(page.rel())).unwrap();
    assert!(opened.contains(REPLY_PENDING), "{opened}");
    assert!(
        !opened.contains("the slide changed"),
        "no reply before there is one: {opened}"
    );

    page.stream("partial").unwrap();
    done.reply = "cut at 12 s".into();
    page.complete(&done);
    let closed = fs::read_to_string(t.dir().join(page.rel())).unwrap();
    assert!(closed.contains("cut at 12 s"), "{closed}");
    assert!(!closed.contains(REPLY_PENDING), "{closed}");
}

#[test]
fn sec_09_llm_and_tools_7_exchange_log_s4_reply_reasoning_folded_and_tool_calls_noted() {
    let tool = ToolCall {
        name: "get_lines".into(),
        args: "{\"from\":1}".into(),
        result: "1\tword".into(),
    };
    let mut c = call("Cut", 32, "cut at 12 s");
    c.reasoning = Some("thinking about the seam".into());
    c.tool_calls = vec![tool.clone()];
    let html = exchanges::section_html(1, &c);

    assert!(html.contains("<pre>cut at 12 s</pre>"), "{html}");
    assert!(
        html.contains("<details><summary>reasoning</summary>"),
        "{html}"
    );
    assert!(html.contains("thinking about the seam"), "{html}");
    let reply_block = html
        .split("<details>")
        .next()
        .expect("a details block follows the reply");
    assert!(
        !reply_block.contains("thinking about the seam"),
        "reasoning stays out of the reply: {reply_block}"
    );

    // The page escapes the note like everything it shows, so the escaped form is searched for.
    let note = tool_loop::call_note(&tool);
    assert!(note.starts_with("[tool call get_lines("), "{note}");
    let shown = note
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;");
    assert!(html.contains(&shown), "note {note:?} not found in:\n{html}");
    assert!(html.contains("1\tword"), "{html}");

    let message = tool_loop::tool_message(&tool);
    assert_eq!(message.role, "tool");
    assert_eq!(message.parts.len(), 1);
    match &message.parts[0] {
        Part::Text(body) => assert_eq!(body, "1\tword"),
        _ => panic!("a tool result is text"),
    }
}

#[test]
fn sec_09_llm_and_tools_7_exchange_log_s5_app_log_verdicts_and_the_110_char_preview() {
    let sized = call("Describe", 462_234, "back");
    assert_eq!(
        exchanges::log_lines(&sized)[0],
        ">>> Describe: 451.4 kB of text and 0 image(s) went to the LLM"
    );

    let mut thinker = call("Cut", 4_096, "cut at the word edges");
    thinker.took_secs = 182;
    thinker.thinking_secs = Some(62);
    assert_eq!(
        exchanges::log_lines(&thinker)[1],
        ">>> Cut: 21 B came back in 3m02s, after 1m02s of thinking"
    );

    let mut chopped = call("Cut", 4_096, "half an answer");
    chopped.took_secs = 61;
    chopped.cut_off = true;
    assert!(
        exchanges::log_lines(&chopped)[1].ends_with("\u{2014} cut off at the model's token limit"),
        "{:?}",
        exchanges::log_lines(&chopped)
    );

    let blank = call("Narrate", 128, "   ");
    assert!(
        exchanges::log_lines(&blank)
            .iter()
            .any(|l| l == ">>> Narrate: the model answered nothing at all"),
        "{:?}",
        exchanges::log_lines(&blank)
    );

    let failed = Call {
        error: Some("connection refused".into()),
        took_secs: 90,
        ..call("Narrate", 128, "")
    };
    let lines = exchanges::log_lines(&failed);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(
        lines[1],
        ">>> Narrate: the call failed after 1m30s: connection refused"
    );

    let answer = format!("answer {}", "z".repeat(200));
    let long = format!("reasoning one <|im_start|>noise </think>{answer}");
    let c = call("Cut", 64, &long);
    let preview = exchanges::log_lines(&c).pop().expect("a preview line");
    assert_eq!(
        preview,
        format!(
            ">>>   the reply begins: {}…",
            answer.chars().take(110).collect::<String>()
        )
    );
    assert!(
        !preview.contains("reasoning one"),
        "the earlier think block is skipped: {preview}"
    );
    assert!(
        !preview.contains("noise"),
        "and so is the second one: {preview}"
    );

    // The tag is built in pieces so this file's own text does not read as a chat marker.
    let open_tag = "<".to_string() + "im_start|" + "think" + ">";
    let close_tag = "<".to_string() + "/" + "think" + ">";
    let short = call("Cut", 64, &format!("{open_tag}think{close_tag}done"));
    assert_eq!(
        exchanges::log_lines(&short).pop().unwrap(),
        ">>>   the reply begins: done"
    );
}

#[test]
fn sec_09_llm_and_tools_7_exchange_log_s6_written_at_send_streamed_into_an_open_pre_rewritten_at_the_end(
) {
    let t = tree("s6");
    let mut page = Page::start(&t, "0307-142201", "Cut");
    assert!(
        !t.dir().join(page.rel()).exists(),
        "naming the page writes nothing"
    );

    let mut c = call("Cut", 64, "");
    c.took_secs = 5;
    page.begin(&c);
    let sent = fs::read_to_string(t.dir().join(page.rel())).unwrap();
    assert!(
        sent.contains(&"x".repeat(64)),
        "the prompt is on disk before any reply: {sent}"
    );
    assert!(!sent.contains("came back"), "no verdict yet: {sent}");

    page.stream("Split ").unwrap();
    page.stream("at 12 s").unwrap();
    let streaming = fs::read_to_string(t.dir().join(page.rel())).unwrap();
    let open = streaming
        .rfind("<pre>")
        .expect("an open pre holds the stream");
    let close = streaming[open..]
        .find("</pre>")
        .map(|at| open + at)
        .expect("and it is closed");
    let inside = &streaming[open + "<pre>".len()..close];
    assert!(
        inside.contains("Split at 12 s"),
        "the reply sits in the pre: {inside:?}"
    );

    page.stream("<b>bold</b>").unwrap();
    let escaped = fs::read_to_string(t.dir().join(page.rel())).unwrap();
    assert!(escaped.contains("&lt;b&gt;"), "{escaped}");
    assert!(
        !escaped.contains("<b>bold</b>"),
        "no raw markup from the reply: {escaped}"
    );

    c.reply = "Split at 12 s".into();
    let verdict = page.complete(&c);
    assert_eq!(verdict[0], ">>> Cut: 13 B came back in 5s", "{verdict:?}");
    let whole = fs::read_to_string(t.dir().join(page.rel())).unwrap();
    assert_eq!(
        whole.matches("Split at 12 s").count(),
        1,
        "replaced, not repeated:\n{whole}"
    );
    assert!(
        !whole.contains("<!--streamed"),
        "the marker is internal: {whole}"
    );

    assert_eq!(page.stream("late"), None);
}

/// A refusal reaches the next round as `{"error":"…"}`; the page names it so a reader sees which call was refused.
#[test]
fn sec_09_llm_and_tools_7_exchange_log_s7_a_refused_tool_result_says_so_on_the_page() {
    let refused = ToolCall {
        name: "fix_line".into(),
        args: "{\"n\":9}".into(),
        result: naivepost::tools::error("line 9 is not in this block"),
    };
    let good = ToolCall {
        name: "finish".into(),
        args: "{}".into(),
        result: naivepost::tools::ok(&serde_json::json!({ "done": true })),
    };
    assert_eq!(exchanges::result_outcome(&refused.result), Some("refused"));
    assert_eq!(exchanges::result_outcome(&good.result), None);
    assert_eq!(
        exchanges::result_outcome("plain prose back from a web read"),
        None
    );

    let mut c = call("Fix", 40, "the block is fixed");
    c.tool_calls = vec![refused.clone(), good.clone()];
    let html = exchanges::section_html(1, &c);

    assert!(
        html.contains("<span class=\"note\">refused</span>"),
        "{html}"
    );
    assert_eq!(
        html.matches("<span class=\"note\">refused</span>").count(),
        1,
        "one refusal, one note: {html}"
    );
    assert!(
        html.contains("line 9 is not in this block"),
        "the reason stays readable: {html}"
    );
    assert!(
        !html.contains("\"done\":true\""),
        "the good result carries no note of its own: {html}"
    );
    for name in ["fix_line", "finish"] {
        assert!(html.contains(name), "{name} names its block: {html}");
    }
    for tool in [&refused, &good] {
        let note = tool_loop::call_note(tool)
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;");
        assert!(
            html.contains(&note),
            "the [tool call …] note survives: {html}"
        );
    }
}

/// Both the raw empty text and the `tools::error` the wire then carries must not look like an answer.
#[test]
fn sec_09_llm_and_tools_7_exchange_log_s7_an_empty_tool_result_is_recorded_as_nothing() {
    assert_eq!(exchanges::result_outcome(""), Some("answered nothing"));
    assert_eq!(
        exchanges::result_outcome("   \n "),
        Some("answered nothing")
    );
    let empty = ToolCall {
        name: "get_events".into(),
        args: "{}".into(),
        result: String::new(),
    };
    assert_eq!(
        exchanges::result_outcome(&tool_loop::tool_result(&empty)),
        Some("refused"),
        "the wire says why, and the page reads that"
    );

    let mut c = call("Describe", 24, "events recorded");
    c.tool_calls = vec![empty];
    let html = exchanges::section_html(1, &c);
    assert!(
        html.contains("<span class=\"note\">answered nothing</span>"),
        "{html}"
    );
    assert_eq!(html.matches("<span class=\"note\">").count(), 1, "{html}");
}

/// The request body carries no tool name (`{role, content}`), so the page numbers results instead of naming them.
#[test]
fn sec_09_llm_and_tools_7_exchange_log_s7_a_result_from_the_next_round_is_attributed_by_order() {
    let next_round = serde_json::json!({
        "model": "qwen3-32b",
        "messages": [
            {"role": "system", "content": [{"type": "text", "text": "house rules"}]},
            {"role": "assistant", "content": [{"type": "text", "text": ""}]},
            {"role": "tool", "content": [{"type": "text", "text": "{\"done\":true}"}]},
            {"role": "tool", "content": [{"type": "text", "text": "{\"error\":\"no such line number in this batch: 9\"}"}]}
        ]
    })
    .to_string();
    let answered = naivepost::exchange_leg::call_of(
        "Fix",
        "qwen3-32b",
        &next_round,
        "",
        "",
        0,
        Some("the call failed after 1s: stopped".into()),
    );
    assert_eq!(
        answered.tool_calls.len(),
        2,
        "both answers reached the page"
    );
    assert!(
        answered.tool_calls.iter().all(|tool| tool.name.is_empty()),
        "the wire gave no names to show: {:?}",
        answered.tool_calls
    );
    // An errored call ends its section at the failure line, so only the tool blocks are read.
    let page = exchanges::section_html(2, &answered);
    // Counted per `<div class="tool">` block: the section's failure note is a `<p>` and belongs to neither.
    let tool_blocks: Vec<&str> = page
        .split("<div class=\"tool\">")
        .skip(1)
        .map(|block| block.split("</div>").next().unwrap_or(block))
        .collect();
    assert_eq!(tool_blocks.len(), 2, "one block per result: {page}");
    let refused_blocks = tool_blocks
        .iter()
        .filter(|block| block.contains("<span class=\"note\">refused</span>"))
        .count();
    assert_eq!(
        refused_blocks, 1,
        "only the refusing result is marked: {tool_blocks:?}"
    );
    let tools = page.as_str();
    assert!(
        tools.contains("result #1"),
        "the first answer is numbered: {tools}"
    );
    assert!(tools.contains("result #2"), "and the second: {tools}");
    assert!(page.contains("the call failed after 1s: stopped"), "{page}");
}

/// A join's answer is JSON; read as a chat envelope it would show no choices and lose the words.
#[test]
fn a_streamed_answer_that_is_json_stays_on_the_page() {
    let answer = r#"{"drop_before":"Du.","drop_after":""}"#;
    let call = naivepost::exchange_leg::call_of(
        "textedit",
        "m",
        "{}",
        answer,
        naivepost::exchange_leg::WORDS_AS_RECEIVED,
        1,
        None,
    );
    assert_eq!(call.reply, answer);
    let stream = "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"read it\"}}]}\n\
                  data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"drop_before\\\":\\\"\\\"}\"}}]}\n\
                  data: [DONE]\n";
    let call = naivepost::exchange_leg::call_of(
        "textedit",
        "m",
        "{}",
        stream,
        "text/event-stream",
        1,
        None,
    );
    assert_eq!(call.reply, r#"{"drop_before":""}"#);
    assert_eq!(call.reasoning.as_deref(), Some("read it"));
}

/// The round's results are the request's, numbered in their blocks, never nameless calls under the reply.
#[test]
fn sec_09_llm_and_tools_7_exchange_log_a_reply_without_calls_lists_none() {
    let next_round = serde_json::json!({
        "model": "qwen3-32b",
        "messages": [
            {"role": "system", "content": [{"type": "text", "text": "house rules"}]},
            {"role": "tool", "content": [{"type": "text", "text": "{\"done\":true}"}]}
        ]
    })
    .to_string();
    let reply = serde_json::json!({"choices": [{"message": {"content": "all done"}}]}).to_string();
    let answered = naivepost::exchange_leg::call_of(
        "Fix",
        "qwen3-32b",
        &next_round,
        &reply,
        "application/json",
        1,
        None,
    );
    let page = exchanges::section_html(2, &answered);
    assert!(
        page.contains("all done"),
        "the reply is on the page: {page}"
    );
    assert!(
        !page.contains("[tool call ("),
        "no nameless call is listed under a reply that called nothing: {page}"
    );
    assert!(
        page.contains("result #1"),
        "the round's result keeps its block: {page}"
    );
}
