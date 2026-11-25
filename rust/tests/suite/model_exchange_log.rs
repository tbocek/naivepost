//! §03-shell#7 the model exchange log: one HTML page per run under `llm/`, two log lines per call, a page link
//! once per run.

use std::fs;

use crate::common;
use common::temp_dir_created as temp_dir;
use naivepost::exchanges::{self, Call, Message, Mode, Page, Part, ToolCall};
use naivepost::layout::Tree;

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

    // No call, no page; checked first since §8 writes the page as the request goes out.
    let _quiet = Page::start(&tree, "0307-142201", "Describe");
    assert!(!tree.dir().join("llm").exists());

    let mut second = call("Narrate", 10, "voiced");
    second.took_secs = 7;
    page.record(&second);
    assert_eq!(page.rel(), "llm/0307-142201-Describe.html");
}

/// §09 §2: the log and the page name a call by its step, never its prompt key; a space in a page's name is `-`.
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
            preview.as_str(),
        ]
    );
}

/// §7's meta line, whole: model · mode · duration, and what replaces the duration when there is none.
#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s10_the_meta_line_names_model_mode_and_duration() {
    let mut answered = call("Describe", 64, "the slide lists four steps");
    answered.took_secs = 159;
    assert_eq!(
        exchanges::meta_line(&answered, true),
        "qwen3-32b \u{b7} thinking \u{b7} 2m39s"
    );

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

    // (c) no answer yet: the pending marker replaces the whole duration (a `0s` would read as instant).
    let waiting = exchanges::meta_line(&call("Describe", 64, ""), false);
    assert_eq!(
        waiting,
        format!(
            "qwen3-32b \u{b7} thinking \u{b7} {}",
            exchanges::REPLY_PENDING
        ),
        "the pending marker replaces the duration entirely"
    );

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

    // (e) the same line in the page's `<p class="meta">`, through the recorder.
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

/// §7's send line counts text bytes and images: a `Part::Image` adds 0 bytes and 1 image, wherever it sits.
#[test]
fn sec_03_shell_7_the_model_exchange_log_llm_s11_the_send_line_counts_the_images_that_traveled_with_the_text(
) {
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

    let plain = call("Describe", 512, "said");
    assert_eq!(plain.sent(), (512, 0));
    assert_eq!(
        exchanges::log_lines(&plain)[0],
        ">>> Describe: 0.5 kB of text and 0 image(s) went to the LLM"
    );

    // The page half: one <img> per picture, in that call's section.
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
    // The section title is an `h1` (§09 §7), each message role an `h2` below it.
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

    assert!(!project.join("llm/0307-142201-Describe.html").exists());
}

// §8: two re-worded verdicts, and the page written as the call is made (`Page::begin`/`stream`/`complete`).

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

    let tree = tree("s8-notes");
    let mut page = Page::start(&tree, "0307-142201", "Narrate");
    page.record(&nothing);
    page.record(&failed);
    let html = fs::read_to_string(tree.dir().join(page.rel())).unwrap();
    assert!(html.contains("the model answered nothing at all"), "{html}");
    assert!(html.contains("connection refused"), "{html}");
}

/// A reply of tool calls alone is still an answer: the log names the calls rather than "answered nothing".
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
