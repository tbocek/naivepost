//! tool:set_policy over the wire (§3.11): a bad call comes back to the model as the tool result naming the
//! invented field, not only as a paraphrase in the next round's user text.

use crate::suite::policy_live_harness as harness;

use harness::*;
use naivepost::project::MarkingPass;

#[test]
fn tool_set_policy_s1_live_tool_result_carries_the_error() {
    let fixture = fixture("toolres");
    // Round one invents a field; round two is the model reading the verdict back and saying nothing more.
    let llm = FakeLlm::start(vec![
        set_policy("markingStyle", "joins", "I meant the marking pass"),
        chat("understood \u{2014} nothing else to set"),
    ]);
    point_at(&llm.url());

    let run = derive_lively(&fixture, &fixture.context);

    let first = llm.next_seen();
    // The refused proposal makes `policy::derive` re-ask; only the tool result names the refused field.
    let second = llm.next_seen();
    assert_eq!(llm.drained(), 1, "exactly two requests went out");
    assert!(
        !first.body.contains("is not a policy field"),
        "the first ask carried no verdict yet: {}",
        clip(&first.body)
    );
    assert!(
        second.body.contains("is not a policy field") && second.body.contains("markingStyle"),
        "the refusal came back as the call's own tool result: {}",
        clip(&second.body)
    );
    assert_eq!(
        run.policy.marking_pass.value,
        MarkingPass::Retakes,
        "the refused call changed no field"
    );
    // S3's other door still works alongside it: the same sentence is in the refusals the loop keeps.
    assert!(
        run.derived
            .refusals
            .iter()
            .any(|say| say.contains("markingStyle")),
        "{:?}",
        run.derived.refusals
    );
}
