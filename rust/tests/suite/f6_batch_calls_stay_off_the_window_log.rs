//! 09 §7 / review LLM #9 (2026-11-22): a batch step's calls (a fix block, a described stretch, a judged line, a join, a
//! translated batch) put nothing in the window log unless one failed or came back empty; the stage says what it did,
//! and every call stays on the exchange page. A step asked once per press (the cut, the narration) still says its
//! calls. The person's rule: stage changes and failures only, no per-request lines (a lecture's fix pass wrote three
//! lines a block, hundreds in all).

use naivepost::exchange_leg;
use naivepost::layout::Tree;

fn tree(tag: &str) -> Tree {
    let root = crate::common::temp_dir(&format!("batch-log-{tag}"));
    Tree::new(root.join("show.naivepost")).expect("a project folder")
}

fn body() -> String {
    serde_json::json!({
        "model": "qwen",
        "messages": [{"role": "user", "content": "fix this"}],
    })
    .to_string()
}

fn answer(content: &str) -> String {
    serde_json::json!({
        "choices": [{"message": {"role": "assistant", "content": content}, "finish_reason": "stop"}],
    })
    .to_string()
}

/// The window-log lines one finished call writes besides the run's page link, and whether its page was filed.
fn logged(step: &str, reply: &str, error: Option<&str>) -> (Vec<String>, bool) {
    let tree = tree(step);
    let log = std::cell::RefCell::new(Vec::new());
    let call = exchange_leg::call_of(
        step,
        "qwen",
        &body(),
        reply,
        "application/json",
        1,
        error.map(str::to_string),
    );
    exchange_leg::note_run_started();
    exchange_leg::record(&tree, step, &call, &|line| {
        log.borrow_mut().push(line.to_string())
    });
    exchange_leg::note_run_ended();
    exchange_leg::reset_run_for_test();
    let filed = std::fs::read_dir(tree.llm_dir()).is_ok_and(|mut pages| pages.next().is_some());
    // The run's page link is said once per run, whichever step opened it; it is not a request's line.
    let lines = log
        .into_inner()
        .into_iter()
        .filter(|line| !line.contains("this run's exchanges"))
        .collect();
    (lines, filed)
}

#[test]
fn f6_a_batch_steps_calls_say_nothing_in_the_window_log_unless_one_failed() {
    for step in naivepost::exchanges::BATCH_STEPS {
        let (lines, filed) = logged(step, &answer("fixed words"), None);
        assert!(
            lines.is_empty(),
            "{step}: a good call says nothing: {lines:?}"
        );
        assert!(filed, "{step}: but its page is filed");

        let (lines, _) = logged(step, "", Some("no answer from localhost:1"));
        assert_eq!(
            lines.len(),
            1,
            "{step}: a failed call is said once: {lines:?}"
        );
        assert!(lines[0].contains("the call failed after"), "{lines:?}");

        let (lines, _) = logged(step, &answer(""), None);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("answered nothing at all")),
            "{step}: an empty answer is said: {lines:?}"
        );
    }
    // A step asked once per press keeps its lines.
    let (lines, _) = logged("cut", &answer("SEGMENTS"), None);
    assert!(
        lines.len() >= 2,
        "the cut says what went out and what came back: {lines:?}"
    );
}
