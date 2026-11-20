//! 04 F1.17 (new): a choppy recording is sent to the frame-interpolation service and its pictures replaced.

use naivepost::smooth::{self, Job};
use std::path::Path;

#[test]
fn f1_17_the_job_is_asked_for_as_the_service_reads_it() {
    let body: serde_json::Value =
        serde_json::from_str(&smooth::job_request("a b.mkv", 1234, 60.0)).unwrap();
    assert_eq!(body["name"], "a b.mkv");
    assert_eq!(body["size"], 1234);
    assert_eq!(body["mode"], "rife");
    assert_eq!(body["settings"]["fps"], 60.0);
    assert_eq!(body["settings"]["start"], 0);
    assert_eq!(body["settings"]["end"], "");

    assert_eq!(smooth::frame_rate("60/1\n"), Some(60.0));
    assert_eq!(smooth::frame_rate("30000/1001"), Some(29.97));
    assert_eq!(smooth::frame_rate("0/0"), None);
}

#[test]
fn f1_17_the_services_answers_are_read() {
    // What the service answered on 2026-11-13 while it ran a job.
    let running = r#"{"id": "6a51cdea3563", "name": "x.mkv", "size": 10724307, "mode": "rife", "state": "running", "settings": {"start": 0.0, "end": "", "fps": 60, "frames": 0, "repeats": 0.05}, "error": "", "received": 10724307, "done": 0, "total": 1, "last": "900/1343 frames, 223 interpolated, 356s, ~3 min left"}"#;
    let job = smooth::parse_job(running).expect("a job");
    assert_eq!(
        (job.id.as_str(), job.state.as_str(), job.received),
        ("6a51cdea3563", "running", 10724307)
    );
    assert_eq!(smooth::progress_words(&job), "900/1343 frames");
    assert!((smooth::progress_fraction(&job) - 900.0 / 1343.0).abs() < 1e-9);

    let queued = Job {
        state: "queued".into(),
        ..Default::default()
    };
    assert_eq!(smooth::progress_words(&queued), "queued");
    assert_eq!(smooth::progress_fraction(&queued), 0.0);
    assert!(smooth::parse_job("{}").is_none(), "no state, no job");
    assert!(smooth::parse_job("<html>").is_none());
}

#[test]
fn f1_17_the_result_keeps_the_recordings_own_sound_and_length() {
    let args = smooth::mux_args(
        Path::new("r.mp4"),
        Path::new("o.mkv"),
        Path::new("n.mkv"),
        22.3334,
    );
    let line = args.join(" ");
    assert!(line.contains("-i r.mp4 -i o.mkv"), "{line}");
    assert!(
        line.contains("-map 0:v:0 -map 1:a?"),
        "the result's pictures, the original's sound: {line}"
    );
    assert!(line.contains("-c copy"), "nothing is encoded again: {line}");
    assert!(
        line.contains("-t 22.333"),
        "cut to the recording's own length: {line}"
    );
    assert!(line.ends_with("n.mkv"));
    let up = smooth::picture_only_args(Path::new("o.mkv"), Path::new("u.mp4")).join(" ");
    assert!(
        up.contains("-map 0:v:0 -an -c copy") && up.ends_with("u.mp4"),
        "the picture alone goes up: {up}"
    );
    assert_eq!(
        smooth::done_log("13-57-03", 22, 1),
        ">>> [13-57-03] smoothed: 22 visible freeze(s) before, 1 now"
    );
    // No server set: nothing is planned, so a project is prepared as it always was.
    assert_eq!(smooth::test("", ""), Err("no video server set".to_string()));
}
