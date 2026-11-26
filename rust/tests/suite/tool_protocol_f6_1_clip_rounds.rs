//! §F6.1 for the cut's own per-clip jobs: the mode each ask is sent in.

/// Captions thinks, speed and decorations do not (§3.7).
#[test]
fn f6_1_s2_the_modes_the_clip_passes_ask_in_are_the_ones_their_prompts_were_written_for() {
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
    // The captions ask builds its body inside the ask; its flag is checked on the settings-reading path.
}
