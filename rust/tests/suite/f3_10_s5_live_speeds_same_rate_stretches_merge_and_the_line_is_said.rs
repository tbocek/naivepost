//! F3.10 S4/S5 over a socket: two adjoining clips at one rate become one stretch (the app merges same-rate stretches
//! nearer than P.policy.speedGapSeconds; the model is not asked to), and the success line says so with the spec's own
//! bytes. One scenario per binary.

use crate::suite::captions_wire_harness as harness;

use crate::common;
use crate::common::params;
use common::three_clips;
use harness::*;
use naivepost::cut_speed_pass::{self, Call};
use naivepost::speeds_ask;

/// The SPEEDS document (`prompts/system.md`'s `speed` row) in the chat envelope a real server answers with.
fn speeds_json(speeds: &[(u32, f64)]) -> String {
    set_speeds_json(speeds)
}

/// No caption anywhere: both rates are ones the tool will apply, so the merge is the only thing left to test.
fn captioned() -> Vec<(u32, usize)> {
    Vec::new()
}

fn batch() -> naivepost::tools::clips::Clips {
    naivepost::tools::clips::Clips::new(&[(1, 0.0, 20.0), (2, 20.0, 20.0), (3, 40.0, 20.0)])
}

#[test]
fn f3_10_s5_live_speeds_same_rate_stretches_merge_and_the_line_is_said() {
    let fixture = fixture("s5-merged");
    // The same rate twice, on clips that touch: one stretch of 40 s, not two of 20 s.
    let llm = FakeLlm::start(vec![speeds_json(&[(1, 2.0), (2, 2.0)])]);
    point_at(&llm.url());

    let asked = speeds_ask::ask_named(
        &fixture.tree,
        "Run the waits fast.",
        &three_clips(),
        &captioned(),
        &[],
        1,
        &|| false,
    );
    assert!(!asked.failed, "the ask was answered: {:?}", asked.reason);
    assert_eq!(
        asked.calls,
        vec![Call { clip: 1, rate: 2.0 }, Call { clip: 2, rate: 2.0 }]
    );

    // The gap §10 catalogues, read from §05 §6.
    let gap = params::cut()
        .into_iter()
        .find(|row| row.id == "P.policy.speedGapSeconds")
        .expect("the gap is catalogued");
    assert_eq!(gap.spelled, "4", "// P.policy.speedGapSeconds");
    // Clips that adjoin leave 0 s between them: inside "nearer than" by definition.

    let clips = batch();
    let reply = cut_speed_pass::place(&clips, &asked.calls);
    assert!(
        reply.fault.is_none(),
        "a clean reply is usable: {:?}",
        reply.fault
    );
    assert_eq!(
        reply.effects.len(),
        1,
        "two same-rate adjoining stretches merged into one, got {:?}",
        reply.effects
    );
    let merged = &reply.effects[0];
    assert_eq!(merged.kind, "speed", "a proposed speed is a speed effect");
    assert_eq!(
        merged.t, 0.0,
        "the stretch starts at clip 1's own session second"
    );
    assert_eq!(merged.dur, 40.0, "and covers both clips: 20 + 20");
    assert_eq!(merged.rate, 2.0, "at the rate the tool reported applying");

    // S5's N counts clips running fast, judged at each clip's middle: a merged stretch reads as the two clips it sped.
    let footage = cut_speed_pass::footage_total(&clips);
    assert_eq!(
        footage, 60.0,
        "the footage total is the clips' own seconds before any rate shortens them"
    );
    let said = cut_speed_pass::runs_fast(&clips, &reply.effects, footage);
    assert!(
        said.starts_with(">>> speed: 2 clip(s) run fast \u{2014} "),
        "the success line, em dash and all, got {said:?}"
    );
    assert!(
        said.contains("of video from") && said.contains("of footage"),
        "both clocks are named: {said:?}"
    );
    // Each clip's length over the rate at its middle: clips 1 and 2 are 10 s each under ×2, clip 3 keeps its 20.
    let stretched = cut_speed_pass::merge(&reply.effects);
    assert_eq!(
        stretched.len(),
        1,
        "one stretch, read back through the merge rule itself"
    );
    let on_screen: f64 = clips
        .clips()
        .iter()
        .map(|clip| {
            let rate = naivepost::cut_speed::rate_at(&stretched, clip.start + clip.length / 2.0);
            clip.length / rate
        })
        .sum::<f64>();
    assert_eq!(
        on_screen, 40.0,
        "two sped clips at 10 s each plus the untouched third"
    );
    assert!(
        said.contains("00:40") && said.contains("01:00"),
        "the arithmetic the line reports: {said:?}"
    );
}
