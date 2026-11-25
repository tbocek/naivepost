//! F3.10 S3 over a socket: a rate of about 1 is silence (ignored, not refused), and an empty SPEEDS list is a whole
//! answer, not a failure. One scenario per binary (see `captions_wire_harness.rs`).

use crate::suite::captions_wire_harness as harness;

use crate::common;
use common::three_clips;
use harness::*;
use naivepost::cut_speed_pass::{self, Answer, Call};
use naivepost::speeds_ask;

/// The SPEEDS document (`prompts/system.md`'s `speed` row) in the chat envelope a real server answers with.
fn speeds_json(speeds: &[(u32, f64)]) -> String {
    set_speeds_json(speeds)
}

/// No clip carries a caption, so nothing else could explain why no effect appeared.
fn captioned() -> Vec<(u32, usize)> {
    Vec::new()
}

fn batch() -> naivepost::tools::clips::Clips {
    naivepost::tools::clips::Clips::new(&[(1, 0.0, 20.0), (2, 20.0, 20.0), (3, 40.0, 20.0)])
}

#[test]
fn f3_10_s3_live_speeds_rate_near_one_is_silence_and_an_empty_answer_is_a_whole_answer() {
    let fixture = fixture("s3-neutral");
    // 1.0 and 1.005 are both inside `effects.neutralRateTolerance`, a hundredth either side of 1.
    let llm = FakeLlm::start(vec![speeds_json(&[(1, 1.0), (2, 1.005)])]);
    point_at(&llm.url());

    let asked = speeds_ask::ask_named(
        &fixture.tree,
        "Speed what drags.",
        &three_clips(),
        &captioned(),
        &[],
        1,
        &|| false,
    );
    assert!(!asked.failed, "the ask was answered: {:?}", asked.reason);
    // The ask reports the rates the model asked for; deciding a rate says nothing is the pass's judgement.
    assert_eq!(
        asked.calls,
        vec![
            Call { clip: 1, rate: 1.0 },
            Call {
                clip: 2,
                rate: 1.005
            }
        ]
    );

    let reply = cut_speed_pass::place(&batch(), &asked.calls);
    assert!(
        reply.fault.is_none(),
        "a rate of about 1 is not an unusable reply: {:?}",
        reply.fault
    );
    assert!(
        reply.effects.is_empty(),
        "and nothing is placed over it, got {:?}",
        reply.effects
    );
    assert_eq!(
        reply.answers,
        vec![Answer::Ignored, Answer::Ignored],
        "every one of them is IGNORED -- silence, not a refusal: {:?}",
        reply.answers
    );
    // Half as fast means something: the window sits around 1, not under it.
    assert!(
        !cut_speed_pass::is_neutral(0.5) && cut_speed_pass::is_neutral(1.005),
        "the neutral window is around 1, not everything below it"
    );

    // An empty list is a whole answer, not a failure; the pass's give-up line is the spec's own bytes.
    let empty = speeds_ask::parse_speeds(&envelope_of(r#"{"speeds":[]}"#));
    assert!(
        empty.is_empty(),
        "an empty SPEEDS document parses to no calls"
    );
    assert_eq!(
        cut_speed_pass::no_answer(),
        "!!! speed: no usable answer \u{2014} every clip plays at 1",
        "the give-up line, spelled by the module, em dash and all"
    );
}
