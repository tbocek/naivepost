//! F4.4 S2 over a socket, case B: a healthy server serving no model that can clone a voice is refused in the verdict's
//! own words, with no upload and no speech call. One scenario per binary.

use crate::suite::speak_tts_wire_harness as harness;

use harness::*;

#[test]
fn f4_4_s2_a_model_that_cannot_clone_is_named_and_no_line_is_asked_of_it() {
    let fixture = fixture("s2-noclone");
    write_reference(&fixture, b"RIFF fake reference");
    // Healthy and answering, but only models with no cloning ability.
    let audio = fake_audio(Script::healthy().models_with(vec![Reply::status(
        200,
        r#"{"data":[{"id":"whisper-large","family":"whisper","task":"asr"}]}"#,
    )]));
    point_at(&audio.url());

    let outcome = speak(&fixture, "calm", "en");
    let refused = outcome
        .refused()
        .expect("a server serving only ASR models cannot narrate");
    assert!(
        refused.contains("clone") || refused.contains("whisper-large"),
        "the refusal says why in the verdict's own words: {refused}"
    );

    // Health and models were asked; the upload and the speech call never were.
    let paths: Vec<String> = audio
        .rest()
        .into_iter()
        .map(|seen| format!("{} {}", seen.method, seen.path))
        .collect();
    assert!(
        paths.iter().any(|p| p.ends_with("/health")),
        "S2 asked /health: {paths:?}"
    );
    assert!(
        paths.iter().any(|p| p.ends_with("/v1/models")),
        "S2 asked /v1/models: {paths:?}"
    );
    assert!(
        !paths.iter().any(|p| p.ends_with("/v1/ui/upload")),
        "an unclonable server was never uploaded to: {paths:?}"
    );
    assert!(
        !paths.iter().any(|p| p.ends_with("/v1/audio/speech")),
        "and never asked to speak: {paths:?}"
    );
}
