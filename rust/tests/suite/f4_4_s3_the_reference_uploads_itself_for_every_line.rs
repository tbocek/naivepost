//! F4.4 S3 over a socket: the reference goes up again for every line, since a server path dies with a restart. One
//! scenario per binary.

use crate::common::TakeWav;
use crate::suite::speak_tts_wire_harness as harness;

use crate::common;

use common::wait_until;
use harness::*;

#[test]
fn f4_4_s3_the_reference_uploads_itself_for_every_line() {
    let fixture = fixture("s3");
    // A real WAV, whose header holds bytes no UTF-8 text can carry, so a lossy text copy would show.
    let reference = common::silent_wav_bytes(0.1);
    write_reference(&fixture, &reference);
    let audio = fake_audio(Script::healthy());
    point_at(&audio.url());

    // Two lines, two speaks, each putting the reference up on its own.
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

    // Wait for both lines' uploads to reach the server.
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
    // Each line's speech uses the path its own upload answered.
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
