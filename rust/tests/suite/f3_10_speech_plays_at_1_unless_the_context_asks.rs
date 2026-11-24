// §06 F3.10 / §10 P.policy.captionsPass: a speed pass the User Context never asked for leaves speech at 1, and the
// captions pass is off unless the context asks for captions. 11-news (2026-11-21), a news segment with no context:
// five clips of speech sped up 1.5 to 3, and 26 captions burned over the clips.

use naivepost::tools::clips::Clips;

#[test]
fn f3_10_a_clip_with_speech_is_not_sped_up() {
    let mut batch = Clips::new(&[(1, 0.0, 30.0), (2, 30.0, 30.0)]);
    batch.mark_spoken(&[1]);
    let spoken = batch.set_clip_speed(1, 2.0);
    assert!(
        spoken.contains("error") && spoken.contains("speech"),
        "{spoken}"
    );
    let silent = batch.set_clip_speed(2, 2.0);
    assert!(
        !silent.contains("error"),
        "a clip with nobody speaking still may: {silent}"
    );
    let slow = batch.set_clip_speed(1, 0.5);
    assert!(
        !slow.contains("error"),
        "slow motion is not a speed-up: {slow}"
    );
}

#[test]
fn f3_10_unmarked_clips_keep_the_old_rule() {
    let mut batch = Clips::new(&[(1, 0.0, 30.0)]);
    assert!(
        !batch.set_clip_speed(1, 2.0).contains("error"),
        "a context that asks for speed is not refused"
    );
}

#[test]
fn p_policy_captions_pass_is_off_by_default() {
    let project = naivepost::project::Project::default();
    assert!(
        !project.policy.captions_pass.value,
        "no captions unless the context asks for them"
    );
}

/// The log names a refused call with its reason, and says nothing for a call that was answered: the exchange page holds
/// every call. First rewrite: every call was logged as its `[tool call …]` note.
#[test]
fn f3_11_only_a_refused_call_is_a_log_line() {
    let mut batch = Clips::new(&[(1, 0.0, 30.0), (2, 30.0, 30.0)]);
    batch.mark_spoken(&[1]);
    let call = |name: &str, args: serde_json::Value| naivepost::exchanges::ToolCall {
        name: name.into(),
        args: args.to_string(),
        result: String::new(),
    };
    let lines = naivepost::clip_rules_tools_leg::refused_calls(
        "speed",
        &[
            call(
                "set_clip_speed",
                serde_json::json!({"clip": 1, "rate": 2.0}),
            ),
            call(
                "set_clip_speed",
                serde_json::json!({"clip": 2, "rate": 2.0}),
            ),
        ],
        &mut batch,
    );
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with(">>> speed: set_clip_speed refused -- clip 1 has speech"),
        "{lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("[tool call")),
        "{lines:?}"
    );
}
