//! F4.4 S3 over a socket: the reference goes up again for EVERY line, because a server path dies
//! with a restart — so nothing may be remembered between speaks. One scenario per binary; see the
//! harness.

use crate::common::TakeWav;
use crate::suite::speak_tts_wire_harness as harness;

use crate::common;

use common::wait_until;
use harness::*;

#[test]
fn f4_4_s3_the_reference_uploads_itself_for_every_line() {
    let fixture = fixture("s3");
    // A real WAV, whose header holds bytes no UTF-8 text can carry: the leg once sent a lossy text copy of the
    // reference, which an ASCII stand-in here could never show.
    let reference = common::silent_wav_bytes(0.1);
    write_reference(&fixture, &reference);
    let audio = fake_audio(Script::healthy());
    point_at(&audio.url());

    // Two lines, two speaks. Each must put the reference up on its own.
    let first = speak_tagged(&fixture, "calm", "en", "one");
    assert!(
        first.wav().is_some(),
        "the first line was spoken: {:?}",
        first.refused()
    );
    let second = speak_tagged(&fixture, "calm", "en", "two");
    assert!(
        second.wav().is_some(),
        "the second line was spoken: {:?}",
        second.refused()
    );

    // Wait on the CONDITION: both lines' uploads actually reached the server.
    wait_until("both lines' uploads reaching the fake server", || {
        audio
            .seen()
            .iter()
            .filter(|seen| seen.path == "/v1/ui/upload")
            .count()
            >= 2
    });
    let seen = audio.seen();
    let uploads: Vec<&Seen> = seen
        .iter()
        .filter(|seen| seen.path == "/v1/ui/upload")
        .collect();
    assert_eq!(
        uploads.len(),
        2,
        "S3 uploads for every line, never once and remembers: {} requests total",
        seen.len()
    );
    for upload in &uploads {
        assert_eq!(upload.method, "POST", "the upload is a POST");
        assert_eq!(
            upload.header("x-audiocpp-filename"),
            Some("voice_ref.wav"),
            "the raw body names the file it carries: {:?}",
            upload.headers
        );
        assert_eq!(
            upload.bytes, reference,
            "the body is the reference's own bytes, not a path and not a text copy"
        );
    }
    // And each line asked for speech after its own upload — the path used was the one that upload
    // answered, not one carried over from before.
    let speeches: Vec<&Seen> = seen
        .iter()
        .filter(|seen| seen.path == "/v1/audio/speech")
        .collect();
    assert_eq!(speeches.len(), 2, "each line posted its own speech call");
    let first_body: serde_json::Value =
        serde_json::from_str(&speeches[0].body).expect("the speech body is JSON");
    let second_body: serde_json::Value =
        serde_json::from_str(&speeches[1].body).expect("the second speech body is JSON");
    assert_eq!(
        first_body["voice_ref"],
        serde_json::json!("/tmp/uploaded/voice_ref.wav"),
        "the first line named the path its upload returned"
    );
    assert_ne!(
        first_body["input"], second_body["input"],
        "two different lines went out, each with its own fresh upload behind it"
    );
}
