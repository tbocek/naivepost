//! F6.2 §3's repair, second live scenario: the once-only rule over a wire.

use crate::suite::captions_wire_harness as harness;

use harness::*;

use naivepost::captions_ask;

/// Scales §3's real 2 s retry wait down to milliseconds; the log still names the seconds.
fn init() {
    unsafe { std::env::set_var("NAIVEPOST_RETRY_SCALE", "1000") };
}

/// §3's repair is first failure only: an answer that stays unusable costs two requests, then the step ends.
#[test]
fn f6_2_s3_e_a_second_unusable_answer_ends_the_step_without_another_repair() {
    init();
    let fixture = fixture("repair_once");
    let (clips, words) = two_clips_with_words();
    // Empty `content`, reasoning in its own field: §3's `noAnswer`, the only answer shape worth a repair.
    let stubborn =
        "{\"choices\":[{\"message\":{\"reasoning_content\":\"still thinking\",\"content\":\"\"}}]}"
            .to_string();
    let llm = FakeLlm::start(vec![stubborn.clone(), stubborn]);
    point_at(&llm.url());

    let asked = captions_ask::ask(
        &fixture.tree,
        "Caption every spoken line.",
        &clips,
        &words,
        0,
        &|| false,
    );
    assert!(
        asked.failed,
        "two unusable answers are the step's failure, not a loop"
    );
    assert!(
        asked.calls.is_empty(),
        "nothing was placed: {:?}",
        asked.calls
    );
    let seen = llm.drain();
    assert_eq!(
        seen.len(),
        2,
        "the repair was spent once and not again: {}",
        seen.len()
    );
    assert!(
        asked.reason.contains("asked again"),
        "the step says the repair was spent: {}",
        asked.reason
    );
    assert!(!asked.reason.is_empty(), "and never fails without a reason");
    assert!(
        naivepost::llm_repair_leg::repair_log("Captions", "why").contains("asked again"),
        "the repair line names what happened: {}",
        naivepost::llm_repair_leg::repair_log("Captions", "why")
    );
}
