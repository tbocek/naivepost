//! §F1.4 S2 / §F1.5 S2: quiet stretches are measured only when the recogniser or the aligner asks, once for both,
//! so a second ▶ Prepare over words already on disk reads no recording through silencedetect.

use std::os::unix::fs::PermissionsExt;

use naivepost::audio_task::QuietStretches;

fn counting_ffmpeg(dir: &std::path::Path, ran: &std::path::Path) -> String {
    let script = dir.join("ffmpeg");
    std::fs::write(
        &script,
        format!("#!/bin/sh\necho run >> '{}'\nexit 0\n", ran.display()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    script.display().to_string()
}

fn runs(ran: &std::path::Path) -> usize {
    std::fs::read_to_string(ran)
        .map(|text| text.lines().count())
        .unwrap_or(0)
}

#[test]
fn f1_4_s2_the_quiet_stretches_are_measured_once_and_only_when_asked() {
    let dir = crate::common::temp_dir("quiet-stretches");
    std::fs::create_dir_all(&dir).unwrap();
    let ran = dir.join("ran.txt");
    let quiet = QuietStretches::new(counting_ffmpeg(&dir, &ran), dir.join("voice16k.wav"));
    assert_eq!(runs(&ran), 0, "made, not measured");
    assert!(quiet.get().is_empty(), "the stand-in reports no silence");
    assert_eq!(runs(&ran), 1, "the first asker measures");
    let _ = quiet.get();
    assert_eq!(runs(&ran), 1, "the second asker reads the same measurement");
}
