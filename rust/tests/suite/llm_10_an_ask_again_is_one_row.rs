//! §09 §10 (review LLM #10): an ask-again round is ONE request and gets ONE row in `requests.tsv`. The retry is
//! dialled through `llm_retry_leg::chat`, which writes its timed row as every request does; the first rewrite
//! then wrote a second row for it by hand, so a repaired answer cost three rows for two requests.

use crate::suite::sec_06_effects_3_flows_s1_shared as shared;

use naivepost::captions_ask;
use shared::{add_captions_json, caption_json, clips, fixture, point_at, rows_paid, FakeLlm};

#[test]
fn llm_10_a_repaired_captions_answer_pays_one_row_per_request() {
    let fixture = fixture("ask-again-rows");
    // A document first (not a call: asked again), then the calls.
    let llm = FakeLlm::start(vec![
        caption_json(&[(1, &[(1.0, 4.0, "a document, not a call")])]),
        add_captions_json(&[(1, 1.0, 4.0, "The network is live")]),
    ]);
    point_at(&llm.url());
    let answer = captions_ask::ask(
        &fixture.tree,
        "Caption every spoken line.",
        &clips(),
        &[],
        1,
        &|| false,
    );
    assert!(
        !answer.failed,
        "the repaired answer is the answer: {:?}",
        answer.reason
    );
    assert_eq!(llm.drain().len(), 2, "two requests went out");
    assert_eq!(
        rows_paid(&fixture),
        2,
        "two requests, two rows: {}",
        std::fs::read_to_string(fixture.tree.requests_tsv()).unwrap_or_default()
    );
}
