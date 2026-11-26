//! F0.7 S2 over the wire: a server that is not there gives an error and every field keeps its §2 default.

use crate::suite::policy_live_harness as harness;

use harness::*;
use naivepost::project::{CutMode, MarkingPass, Origin};

/// Port 1 is privileged, so nothing binds it: a dial is refused at once rather than accepted and left silent.
const NOTHING_THERE: &str = "http://127.0.0.1:1";

#[test]
fn f0_7_s2_a_down_llm_is_reported_and_names_the_model() {
    // Shortens the retry's patience through the seam `llm_retry_leg` reads, so it costs milliseconds.
    scale_the_patience();
    let fixture = fixture("down");
    point_at(NOTHING_THERE);

    let run = derive_lively(&fixture, &fixture.context);

    assert_eq!(run.policy.marking_pass.value, MarkingPass::Retakes); // P.policy.markingPass
    assert_eq!(run.policy.cut_mode.value, CutMode::Model); // P.policy.cutMode
    for origin in [
        run.policy.marking_pass.origin,
        run.policy.cut_mode.origin,
        run.policy.captions_pass.origin,
        run.policy.speed_pass.origin,
        run.policy.decorations_pass.origin,
    ] {
        assert_eq!(
            origin,
            Origin::Default,
            "nothing claimed to have been derived: {origin:?}"
        );
    }
    // Said once: one dead server is one fault, not one per round.
    assert_eq!(run.derived.applied.len(), 0, "{:?}", run.derived.applied);
    assert_eq!(run.derived.refusals.len(), 1, "{:?}", run.derived.refusals);
    let said = &run.derived.refusals[0];
    assert!(
        said.contains("policy-model"),
        "the sentence names the model: {said}"
    );
    assert!(
        said.contains("not answering") || said.contains("no answer"),
        "and the fault: {said}"
    );
    assert_eq!(
        run.derived.status(),
        *said,
        "the status line says who was missing"
    );
    // The row holds the address that refused and the OS's own words for it.
    let tsv = read(&fixture.tree.requests_tsv());
    assert!(tsv.contains("policy"), "the ask is logged: {tsv}");
    assert!(
        tsv.contains("127.0.0.1:1"),
        "naming the address it tried: {tsv}"
    );
    assert!(tsv.contains("refused"), "with the fault it met: {tsv}");
}
