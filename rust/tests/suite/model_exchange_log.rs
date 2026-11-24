//! §03-shell#7-the-model-exchange-log-llm — one readable HTML page per run under
//! `llm/`, two log lines per call, and a page link once per run.
//!
//! S1 the page named after the first step, S2 the two lines with sizes and
//! duration, S3 cut-off and empty replies called out, S4 the reply preview,
//! S5 the link once per run, S6 the numbered sections with reasoning folded
//! away, S7 recording never failing the call. All of it is
//! [`naivepost::exchanges`]' decision; the log view only renders it.

use std::fs;

use crate::common;
use common::temp_dir_created as temp_dir;
use naivepost::exchanges::{self, Call, Message, Mode, Page, Part, ToolCall};
use naivepost::layout::Tree;

/// A project folder the page can be filed under.
fn tree(tag: &str) -> Tree {
    Tree::new(temp_dir(tag).join("show.naivepost")).unwrap()
}

fn text(body: &str) -> Vec<Part> {
    vec![Part::Text(body.to_string())]
}

/// A call with `text` bytes of prompt and `reply` bytes of answer.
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
fn sec_03_shell_7_the_model_exchange_log_llm_s1_one_page_per_run_named_after_the_first_step() {
    let tree = tree("s1");
    let mut page = Page::start(&tree, "0307-142201", "Describe");

    assert_eq!(page.rel(), "llm/0307-142201-Describe.html");
    assert_eq!(page.rel(), "llm/0307-142201-Describe.html");

    // A run that asked the model nothing leaves no empty page behind. Checked first:
    // §8 writes the page as the request goes out, so a recorded call means a folder.
    let _quiet = Page::start(&tree, "0307-142201", "Describe");
    assert!(!tree.dir().join("llm").exists());

    // A later step adds a section, it never renames the page.
    let mut second = call("Narrate", 10, "voiced");
    second.took_secs = 7;
    page.record(&second);
    assert_eq!(page.rel(), "llm/0307-142201-Describe.html");
}

/// §09 §2: the log and the page name a call by its step, never its prompt key (review LLM #13, 2026-11-24). The text
/// edit's calls say "text edit" as the pass's own lines do, the model's cut "suggest" as §8's lines do, the upload
/// text "upload text" as Produce does; a space in a page's name is written `-`, so the link the log opens has none.
#[test]
fn sec_09_llm_2_the_log_and_the_page_carry_the_step_name_not_the_prompt_key() {
    assert_eq!(naivepost::joins::STEP, "text edit");
    assert_eq!(naivepost::ui::cut_suggest_model_run::STEP, "suggest");
    assert_eq!(naivepost::produce_upload_call::STEP, "upload text");
    let tree = tree("s1-step-names");
    let mut page = Page::start(&tree, "1124-101500", naivepost::joins::STEP);
    let lines = page.record(&call(naivepost::joins::STEP, 3000, "{}"));
    assert_eq!(page.rel(), "llm/1124-101500-text-edit.html");
    assert!(
        lines[0].starts_with(">>> text edit: 2.9 kB of text"),
        "{lines:?}"
    );
    // The pane still leaves the text edit's routine call lines out, as it does every batch step's.
    assert!(exchanges::is_batch_call_line(&lines[0]), "{lines:?}");
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s2_two_log_lines_per_call_with_sizes_and_duration() {
    // The spec's own numbers: 451.4 kB out, 28.6 kB back after 2m39s.
    assert_eq!(exchanges::size_of(462_234), "451.4 kB");
    assert_eq!(exchanges::size_of(29_287), "28.6 kB");
    assert_eq!(exchanges::duration_of(159), "2m39s");
    assert_eq!(exchanges::duration_of(45), "45s");
    assert_eq!(exchanges::duration_of(3_723), "1h02m03s");
    assert_eq!(exchanges::size_of(512), "512 B");
    assert_eq!(exchanges::size_of(3_145_728), "3.0 MB");

    let mut first = call("Describe", 462_234, &"y".repeat(29_287));
    first.took_secs = 159;

    let preview = format!(">>>   the reply begins: {}\u{2026}", "y".repeat(110));
    assert_eq!(
        exchanges::log_lines(&first),
        vec![
            ">>> Describe: 451.4 kB of text and 0 image(s) went to the LLM",
            ">>> Describe: 28.6 kB came back in 2m39s",
            // The preview is the first 110 chars of a 28.6 kB answer.
            preview.as_str(),
        ]
    );
}

/// §7's meta line is exactly three things: the model, which mode it ran in, and how long it took. Each of
/// the other checks reads a fragment out of the page; this one pins the line whole, in that order, and what
/// replaces the duration when there isn't one (still waiting, or the call failed).
#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s10_the_meta_line_names_model_mode_and_duration() {
    // (a) an answered call: model · mode · duration, nothing else.
    let mut answered = call("Describe", 64, "the slide lists four steps");
    answered.took_secs = 159;
    assert_eq!(
        exchanges::meta_line(&answered, true),
        "qwen3-32b \u{b7} thinking \u{b7} 2m39s"
    );

    // (b) the mode is the one the call actually ran in — `execute` prints as execute.
    let mut executed = call("Cut", 64, "[{\"s\":1}]");
    executed.mode = Mode::Execute;
    executed.took_secs = 45;
    assert_eq!(
        exchanges::meta_line(&executed, true),
        "qwen3-32b \u{b7} execute \u{b7} 45s"
    );
    let thinker = call("Describe", 64, "described");
    assert!(
        exchanges::meta_line(&thinker, true).contains("thinking"),
        "a thinking call says so on its own line: {}",
        exchanges::meta_line(&thinker, true)
    );

    // (c) no answer yet: the pending marker stands in for the WHOLE duration field — a `0s` would read as
    // a call that came back instantly rather than one still running.
    let waiting = exchanges::meta_line(&call("Describe", 64, ""), false);
    assert_eq!(
        waiting,
        format!(
            "qwen3-32b \u{b7} thinking \u{b7} {}",
            exchanges::REPLY_PENDING
        ),
        "the pending marker replaces the duration entirely"
    );

    // (d) a failed call shows its reason where the duration would be: the reason IS the outcome.
    let mut broken = call("Describe", 64, "");
    broken.error = Some("no answer from localhost:8731".into());
    let said = exchanges::meta_line(&broken, true);
    assert!(
        said.starts_with("qwen3-32b \u{b7} thinking \u{b7} "),
        "{said}"
    );
    assert!(said.contains("no answer from localhost:8731"), "{said}");
    assert!(
        !said.contains("0s \u{b7}"),
        "no fake duration beside a failure: {said}"
    );

    // (e) the same three things together in the page's own `<p class="meta">`, through the recorder rather
    // than the formatter alone — that paragraph is what a person opens the page to read.
    let tree = tree("s10-meta");
    let mut page = Page::start(&tree, "0307-142201", "Describe");
    page.record(&answered);
    let html = fs::read_to_string(tree.dir().join(page.rel())).unwrap();
    let meta = html
        .lines()
        .find(|line| line.contains("<p class=\"meta\">"))
        .expect("the section carries its meta paragraph");
    assert!(meta.contains("qwen3-32b"), "the model: {meta}");
    assert!(meta.contains("thinking"), "and the mode: {meta}");
    assert!(meta.contains("2m39s"), "and the duration: {meta}");
}

/// §7's send line counts BOTH things that went out — "451.4 kB of text and 0 image(s)" — and every other
/// check here sends text only, so the image half of that sentence and of "each message with inline images"
/// was never pinned. `Part::Image` contributes 0 to the byte count (a picture is not text) and 1 to the
/// image count, wherever in the messages it sits.
#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s11_the_send_line_counts_the_images_that_traveled_with_the_text(
) {
    // One message, two pictures: the bytes are the words' alone, the count is both pictures.
    let mut one = call("Describe", 462_234, "the slide lists four steps");
    one.messages = vec![Message {
        role: "user".into(),
        parts: vec![
            Part::Text("x".repeat(462_234)),
            Part::Image("data:image/jpeg;base64,AAAA".into()),
            Part::Image("data:image/jpeg;base64,BBBB".into()),
        ],
    }];
    assert_eq!(
        one.sent(),
        (462_234, 2),
        "a picture adds no text bytes but one to the count"
    );
    assert_eq!(
        exchanges::log_lines(&one)[0],
        ">>> Describe: 451.4 kB of text and 2 image(s) went to the LLM",
        "the send line says how many pictures traveled"
    );

    // Pictures split over TWO messages still count together, and the words add up across them too.
    let mut split = call("Describe", 100, "described");
    split.messages = vec![
        Message {
            role: "system".into(),
            parts: vec![Part::Text("y".repeat(1_024))],
        },
        Message {
            role: "user".into(),
            parts: vec![
                Part::Text("z".repeat(1_024)),
                Part::Image("data:image/jpeg;base64,CCCC".into()),
            ],
        },
        Message {
            role: "user".into(),
            parts: vec![
                Part::Image("data:image/jpeg;base64,DDDD".into()),
                Part::Image("data:image/jpeg;base64,EEEE".into()),
            ],
        },
    ];
    assert_eq!(
        split.sent(),
        (2_048, 3),
        "every message's words and pictures count, in any order"
    );

    // Text only keeps the SAME wording with a zero — there is no separate sentence for "no pictures".
    let plain = call("Describe", 512, "said");
    assert_eq!(plain.sent(), (512, 0));
    assert_eq!(
        exchanges::log_lines(&plain)[0],
        ">>> Describe: 0.5 kB of text and 0 image(s) went to the LLM"
    );

    // The page half of the same rule: one <img> per picture, in the section for THAT call.
    let tree = tree("s11-images");
    let mut page = Page::start(&tree, "0307-142201", "Describe");
    page.record(&one);
    let html = fs::read_to_string(tree.dir().join(page.rel())).unwrap();
    assert!(
        html.contains("<img src=\"data:image/jpeg;base64,AAAA\">"),
        "{html}"
    );
    assert!(
        html.contains("<img src=\"data:image/jpeg;base64,BBBB\">"),
        "{html}"
    );
    assert_eq!(
        html.matches("<img ").count(),
        2,
        "exactly the two pictures this call sent, nothing invented"
    );
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s3_cut_off_and_empty_reply_are_called_out_in_the_log()
{
    let mut cut = call("Cut", 2_048, "half an answer");
    cut.took_secs = 61;
    cut.cut_off = true;
    assert_eq!(
        exchanges::log_lines(&cut)[1],
        ">>> Cut: 14 B came back in 1m01s \u{2014} cut off at the model's token limit"
    );

    let empty = call("Cut", 2_048, "   ");
    assert_eq!(
        exchanges::log_lines(&empty),
        vec![
            ">>> Cut: 2.0 kB of text and 0 image(s) went to the LLM",
            ">>> Cut: 3 B came back in 0s",
            ">>> Cut: the model answered nothing at all",
        ]
    );

    let failed = Call {
        error: Some("connection refused".into()),
        ..call("Cut", 2_048, "")
    };
    assert_eq!(
        exchanges::log_lines(&failed),
        vec![
            ">>> Cut: 2.0 kB of text and 0 image(s) went to the LLM",
            ">>> Cut: the call failed after 0s: connection refused",
        ]
    );
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s4_the_reply_preview_skips_the_reasoning_and_the_ellipsis(
) {
    assert_eq!(
        exchanges::preview("think    hard</think> Yes,\n  split at 12 s"),
        "Yes, split at 12 s"
    );

    let long = "word ".repeat(200);
    let shown = exchanges::preview(&long);
    assert_eq!(shown.chars().count(), 111);
    assert!(shown.ends_with('\u{2026}'));
    assert!(shown.starts_with("word word word"));

    // The reasoning is in the page, never in the preview.
    let mut thought = call("Describe", 32, "think hard</think> Yes, split at 12 s");
    thought.messages = vec![Message {
        role: "user".into(),
        parts: text("look at these frames"),
    }];
    assert_eq!(
        exchanges::log_lines(&thought)[2],
        ">>>   the reply begins: Yes, split at 12 s"
    );
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s5_the_page_link_appears_once_per_run() {
    let tree = tree("s5");
    let mut page = Page::start(&tree, "0307-142201", "Describe");

    let first = page.record(&call("Describe", 32, "described"));
    // The send line once (said when the request opened), the link, the verdict and the reply's start.
    assert_eq!(first.len(), 4, "{first:?}");
    assert_eq!(
        first[1],
        ">>>   this run's exchanges, images included: llm/0307-142201-Describe.html"
    );

    let second = page.record(&call("Narrate", 32, "voiced"));
    assert_eq!(
        second.len(),
        3,
        "the send line once, the verdict, the reply: {second:?}"
    );
    assert!(
        !second
            .iter()
            .any(|line| line.contains("this run's exchanges")),
        "{second:?}"
    );
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s6_the_page_numbers_its_sections_and_folds_the_reasoning(
) {
    let tree = tree("s6");
    let mut page = Page::start(&tree, "0307-142201", "Describe");

    let mut first = call(
        "Describe",
        64,
        "<script>alert(1)</script> was not the answer",
    );
    first.mode = Mode::Thinking;
    first.reasoning = Some("the frame shows a slide".into());
    first.messages = vec![Message {
        role: "user".into(),
        parts: vec![
            Part::Text("<script>alert(1)</script>".into()),
            Part::Image("data:image/jpeg;base64,AAAA".into()),
        ],
    }];
    first.tool_calls = vec![ToolCall {
        name: "web_search".into(),
        args: "{\"q\":\"naivepost\"}".into(),
        result: "3 results".into(),
    }];
    page.record(&first);

    let mut second = call("Narrate", 64, "half a sentence");
    second.mode = Mode::Execute;
    second.took_secs = 120;
    second.cut_off = true;
    page.record(&second);
    let html = fs::read_to_string(tree.dir().join(page.rel())).unwrap();

    assert!(html.contains("<title>0307-142201-Describe.html -- Naivepost run</title>"));
    // The section title is an `h1` per §09-llm-and-tools.md §7's "an `h1` \"N. step\"" — the §03
    // text left the tag unspecified, and each message role is the `h2` below it.
    assert!(html.contains("<h1>1. Describe</h1>"));
    assert!(html.contains("<h1>2. Narrate</h1>"));
    assert!(html.contains("qwen3-32b"));
    assert!(html.contains("thinking"));
    assert!(html.contains("execute"));
    assert!(html.contains("<details><summary>reasoning</summary>"));
    assert!(html.contains("<img src=\"data:image/jpeg;base64,AAAA\">"));
    assert!(html.contains("web_search"));
    assert!(html.contains("cut off at the model's token limit"));
    assert!(html.ends_with("</body></html>\n"));
    // A message that is itself markup stays text.
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(!html.contains("<script>alert(1)</script>"));
}

#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s7_recording_never_fails_the_call() {
    // `llm` already exists as a file, so the folder cannot be made.
    let dir = temp_dir("s7");
    let project = dir.join("show.naivepost");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("llm"), "not a folder").unwrap();
    let tree = Tree::new(&project).unwrap();

    let mut page = Page::start(&tree, "0307-142201", "Describe");
    let lines = page.record(&call("Describe", 32, "described"));
    assert_eq!(lines.len(), 4, "{lines:?}");

    // The call still answered (the lines above); the page is simply not there.
    assert!(!project.join("llm/0307-142201-Describe.html").exists());
}

// §8 re-words two of §7's verdicts and asks for the page to appear as the call is
// made rather than only at the end. Both live in `Page::begin`/`stream`/`complete`.

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_s7_the_page_is_written_before_the_reply_arrives(
) {
    let tree = tree("s8-progressive");
    let mut page = Page::start(&tree, "0307-142201", "Describe");
    assert!(
        !tree.dir().join(page.rel()).exists(),
        "naming the page writes nothing"
    );

    let mut call = call("Describe", 64, "");
    call.took_secs = 5;
    let lines = page.begin(&call);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(
        lines[0],
        ">>> Describe: 0.1 kB of text and 0 image(s) went to the LLM"
    );
    assert_eq!(
        lines[1],
        ">>>   this run's exchanges, images included: llm/0307-142201-Describe.html"
    );

    // The prompt is on disk already — a run killed here still leaves what it asked.
    let written = fs::read_to_string(tree.dir().join(page.rel())).unwrap();
    assert!(written.contains("<h1>1. Describe</h1>"), "{written}");
    assert!(
        !written.contains("came back"),
        "no verdict before the reply"
    );

    page.stream("Split ").unwrap();
    page.stream("at 12 s").unwrap();
    let streamed = fs::read_to_string(tree.dir().join(page.rel())).unwrap();
    assert!(streamed.contains("Split at 12 s"), "{streamed}");

    call.reply = "Split at 12 s".into();
    let verdict = page.complete(&call);
    // The send line was said when the request opened; the answer starts with the verdict.
    assert_eq!(
        verdict[0], ">>> Describe: 13 B came back in 5s",
        "{verdict:?}"
    );
    let whole = fs::read_to_string(tree.dir().join(page.rel())).unwrap();
    assert_eq!(
        whole.matches("Split at 12 s").count(),
        1,
        "the streamed fragment is replaced, not repeated:\n{whole}"
    );
    assert!(!whole.contains("<!--streamed"), "the marker is internal");

    // Nothing is open any more, so a late chunk goes nowhere.
    assert_eq!(page.stream("late"), None);
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_s7_the_verdict_says_how_long_and_what_it_cost(
) {
    let mut long_thinker = call("Cut", 4_096, "cut at the word edges");
    long_thinker.took_secs = 182;
    long_thinker.thinking_secs = Some(62);
    assert_eq!(
        exchanges::log_lines(&long_thinker)[1],
        ">>> Cut: 21 B came back in 3m02s, after 1m02s of thinking"
    );

    // A model that does not separate the two gets the plain verdict.
    let plain = call("Cut", 4_096, "cut at the word edges");
    assert_eq!(
        exchanges::log_lines(&plain)[1],
        ">>> Cut: 21 B came back in 0s"
    );
}

#[test]
fn sec_03_shell_8_details_confirmed_against_the_code_verification_pass_s7_the_verdict_for_an_answer_of_nothing_and_a_failed_call(
) {
    let nothing = call("Narrate", 128, "   ");
    assert_eq!(
        exchanges::log_lines(&nothing),
        vec![
            ">>> Narrate: 0.1 kB of text and 0 image(s) went to the LLM",
            ">>> Narrate: 3 B came back in 0s",
            ">>> Narrate: the model answered nothing at all",
        ]
    );

    let mut failed = Call {
        error: Some("connection refused".into()),
        ..call("Narrate", 128, "")
    };
    failed.took_secs = 90;
    assert_eq!(
        exchanges::log_lines(&failed),
        vec![
            ">>> Narrate: 0.1 kB of text and 0 image(s) went to the LLM",
            ">>> Narrate: the call failed after 1m30s: connection refused",
        ]
    );

    // The page carries the same two notes.
    let tree = tree("s8-notes");
    let mut page = Page::start(&tree, "0307-142201", "Narrate");
    page.record(&nothing);
    page.record(&failed);
    let html = fs::read_to_string(tree.dir().join(page.rel())).unwrap();
    assert!(html.contains("the model answered nothing at all"), "{html}");
    assert!(html.contains("connection refused"), "{html}");
}

/// A reply made of tool calls alone has no text, and is still an answer: the log names the calls instead of saying the
/// model answered nothing (09-admin's cut read as a fault while it was placing segments).
#[test]
fn a_reply_of_tool_calls_alone_names_them_rather_than_nothing() {
    let tool = |name: &str| ToolCall {
        name: name.into(),
        args: "{}".into(),
        result: String::new(),
    };
    let called = Call {
        tool_calls: vec![tool("add_segment"), tool("add_segment"), tool("finish_cut")],
        ..call("cut", 1_024, "")
    };
    let lines = exchanges::log_lines(&called);
    assert_eq!(
        lines.last().map(String::as_str),
        Some(">>> cut: the model called add_segment \u{d7}2, finish_cut"),
        "{lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("answered nothing")),
        "{lines:?}"
    );
    let silent = exchanges::log_lines(&call("cut", 1_024, ""));
    assert_eq!(
        silent.last().map(String::as_str),
        Some(">>> cut: the model answered nothing at all"),
        "no text and no calls is still nothing"
    );
}
