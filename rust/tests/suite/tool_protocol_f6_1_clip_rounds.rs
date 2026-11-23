//! §F6.1 for the cut's own per-clip jobs: the mode each ask is sent in.

/// The mode the §3.7 asks send: captions thinks, speed and decorations do not — pinned here so a change to the
/// loop's body builder cannot quietly flip it.
#[test]
fn f6_1_s2_the_modes_the_clip_passes_ask_in_are_the_ones_their_prompts_were_written_for() {
    // Built the way the two passes build theirs: `clip_pass_ask::conversation_body` over the step's own tool.
    use naivepost::clip_pass_ask::{conversation_body, offered_with, two_messages};
    use naivepost::tools::Tool;
    let body = |step: &str, tool: Tool| {
        conversation_body(
            step,
            "m",
            &two_messages("s", "u"),
            Some(&offered_with(tool)),
        )
        .expect("a body")
    };
    let effects = body(naivepost::effects_ask::STEP, Tool::AddEffect);
    assert!(
        effects.contains("\"enable_thinking\":false"),
        "decorations ask without thinking"
    );
    let speeds = body(naivepost::speeds_ask::STEP, Tool::SetClipSpeed);
    assert!(
        speeds.contains("\"enable_thinking\":false"),
        "speeds ask without thinking"
    );
    // The captions ask builds its body inside the ask, so its flag is read from the settings-reading path by
    // `tests/f3_9_s3_a_…`; here the check is that the two Execute-mode passes did not drift to thinking.
}
