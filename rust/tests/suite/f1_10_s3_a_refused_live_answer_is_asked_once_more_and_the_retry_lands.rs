//! F1.10 S3's live half over a socket: a refused answer is asked once more, and the retry lands.

use crate::suite::join_live_harness as harness;

use crate::suite::joined_answer;
use harness::*;
use joined_answer::{answer, chat};

#[test]
fn f1_10_s3_a_refused_live_answer_is_asked_once_more_and_the_retry_lands() {
    use naivepost::joins::{self, Outcome};
    use naivepost::seam_retries::{Asking, SEAM_RETRIES};
    use naivepost::tools::textedit::Join;

    let fixture = fixture("retry");
    // The fake answers every ask the same, so the retry really is a second ask.
    let llm = FakeLlm::start(vec![chat("network goes", "")]);
    point_at(&llm.url());
    let lines = press(&fixture.tree, &fixture.project);
    assert!(
        lines.iter().any(|line| line.contains("asking once more")),
        "the refusal says the join gets asked again: {lines:?}"
    );
    let first = llm.next_seen();
    let second = llm.next_seen();
    assert!(
        !first.body.contains("previous answer"),
        "the first ask carries no refusal"
    );
    assert!(
        second.body.contains(
            "Your previous answer at this join was refused: \\\"network goes\\\" is not how BEFORE ends"
        ),
        "the retry is told why: {}",
        clip(&second.body)
    );
    assert_eq!(llm.drained(), 0, "no third ask after the retry was refused");
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("nothing removed there"))
            .count(),
        1,
        "the join's end is said once: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line
                == "!!! text edit: 1 of 1 join(s) got no usable answer -- kept as recorded"),
        "the unanswered join is said: {lines:?}"
    );
    let mut asking = Asking::start(SEAM_RETRIES);
    let first_tail = asking.refused().expect("one retry is owed after a refusal");
    assert_eq!(first_tail, "asking once more");
    assert_ne!(
        naivepost::seam_retries::ask_slot("base", 0),
        naivepost::seam_retries::ask_slot("base", 1),
        "the retry keys elsewhere than the refusal it is retrying"
    );
    let mut join = Join::new(TAKE_A.as_ref(), TAKE_B.as_ref());
    let before: Vec<String> = TAKE_A.iter().map(|w| w.to_string()).collect();
    let after: Vec<String> = TAKE_B.iter().map(|w| w.to_string()).collect();
    match joins::answer_join(&mut join, &answer("is live today", ""), &before, &after) {
        Outcome::Applied {
            before: gone,
            after: 0,
            leave: 0,
        } => assert_eq!(gone, 3, "three off BEFORE"),
        other => panic!("the retry's answer must be applied, got {other:?}"),
    }
}
