//! §F6.1 for the cut's own per-clip jobs: the mode each ask is sent in.

/// The mode the §3.7 asks send: captions thinks, speed and decorations do not — pinned here so a change to the
/// loop's body builder cannot quietly flip it.
#[test]
fn f6_1_s2_the_modes_the_clip_passes_ask_in_are_the_ones_their_prompts_were_written_for() {
    let effects = naivepost::effects_ask::chat_body("m", "s", "u").expect("an effects body");
    assert!(
        effects.contains("\"enable_thinking\":false"),
        "decorations ask without thinking"
    );
    let speeds = naivepost::speeds_ask::chat_body("m", "s", "u").expect("a speeds body");
    assert!(
        speeds.contains("\"enable_thinking\":false"),
        "speeds ask without thinking"
    );
    // The captions ask builds its body inside the ask, so its flag is read from the settings-reading path by
    // `tests/f3_9_s3_a_…`; here the check is that the two Execute-mode passes did not drift to thinking.
}
