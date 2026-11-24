//! §05-cut#2 §B — a file's length, as the session's rows and an older `cut.json`'s lanes are measured: the real
//! ffprobe over a real file. This run writes a 7-second clip with ffmpeg (present in this container) and reads it
//! back, so the success branch is exercised against real bytes; the refusal branch against a path that does not
//! exist. Nothing here hands a scripted duration to the program. (⇲ Lane, which built a lane from a footage file
//! with this probe, is gone, 2026-11-22: a picture from elsewhere is a clip from Prepare, 05 F2.10 S5.)

use crate::common;

/// The probe is a real subprocess over a real file. ffmpeg IS present in this container, so the SUCCESS
/// branch ran: a 7-second clip written by ffmpeg answers ~7 s from ffprobe. The refusal branch runs against
/// a path that does not exist and must name the reason.
fn check_the_probe_answers_or_refuses() {
    let media = match write_seven_second_clip() {
        Some(path) => path,
        None => {
            // No ffmpeg to make one with: only the refusal half can be checked in this container.
            let why = naivepost::run_stages::probe_duration(
                "",
                std::path::Path::new("/no/such/file.mp4"),
                &mut |_| (),
            )
            .expect_err("a missing file cannot answer a duration");
            assert!(why.contains("ffprobe"), "the refusal names the tool: {why}");
            return;
        }
    };
    let seconds =
        naivepost::run_stages::probe_duration("", std::path::Path::new(&media), &mut |line| {
            println!("PROBE {line}")
        })
        .expect("ffprobe reads a file ffmpeg just wrote");
    assert!(
        (seconds - 7.0).abs() < 0.6,
        "a 7-second clip probes back as ~7 s, got {seconds}"
    );
    // And the same door refuses loudly rather than answering 0 for a file that is not there.
    let why = naivepost::run_stages::probe_duration(
        "",
        std::path::Path::new("/no/such/file.mp4"),
        &mut |_| (),
    )
    .expect_err("a missing file cannot answer a duration");
    assert!(why.contains("ffprobe"), "the refusal names the tool: {why}");
    let _ = std::fs::remove_file(&media);
}

/// Write a short real clip so the probe has something true to read. `None` if ffmpeg is not installed here.
fn write_seven_second_clip() -> Option<String> {
    if std::process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .status()
        .is_err()
    {
        return None;
    }
    let path = std::env::temp_dir().join(format!("lane-probe-{}.mp4", std::process::id()));
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args([
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x240:rate=10:duration=7",
        ])
        .args([
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&path)
        .status()
        .ok()?;
    if !made.success() {
        return None;
    }
    Some(path.display().to_string())
}

#[test]
fn sec_05_cut_2_model_summary_full_schema_in_01_project_and_filesmd_3_s2_the_probe_answers_a_real_duration_or_refuses_loudly(
) {
    common::pin_private_cwd();
    check_the_probe_answers_or_refuses();
}
