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

#[test]
fn f1_17_s4_a_server_that_does_not_take_the_job_as_rife_is_refused_before_anything_goes_up() {
    // What the service answered on 2026-11-13 while it ran a job: RIFE, this stage's.
    let rife = r#"{"id": "6a51cdea3563", "name": "x.mkv", "size": 10724307, "mode": "rife", "state": "running", "settings": {"start": 0.0, "end": "", "fps": 60, "frames": 0, "repeats": 0.05}, "error": "", "received": 10724307, "done": 0, "total": 1, "last": "900/1343 frames, 223 interpolated, 356s, ~3 min left"}"#;
    let job = smooth::parse_job(rife).expect("a job");
    assert_eq!(job.mode, "rife");
    assert_eq!(
        smooth::not_interpolation("a", "http://video:9001", &job),
        None
    );

    // What the same address answered the same POST on 2026-11-20, by then a deblur-only service: no mode, its
    // own LTX settings. It ran a generative deblur over the job (and failed only for a missing ComfyUI node).
    let deblur = r#"{"id": "ebcbf1b41067", "name": "2026-11-20 09-27-49.mkv", "size": 9109456, "state": "uploading", "settings": {"start": 0.0, "end": "", "fps": 60, "short_side": 816, "strength": 1.4, "sigmas": "1.0, 0.975, 0.725, 0.421875, 0.0", "model": "ltx-2.5-22b-distilled-Q5_K_M.gguf"}, "created": 1795183550.3278363, "error": "", "received": 0}"#;
    let job = smooth::parse_job(deblur).expect("a job");
    let why = smooth::not_interpolation("2026-11-20 09-27-49", "http://video:9001", &job)
        .expect("refused");
    assert_eq!(
        why,
        "2026-11-20 09-27-49: the video server at http://video:9001 does not smooth video -- it took the job as a job \
         with no mode, not \"rife\", so nothing was sent; point Settings \u{b7} Video at a frame-interpolation server, \
         or clear it to skip smoothing"
    );
    let other = Job {
        id: "x".into(),
        mode: "deblur".into(),
        state: "queued".into(),
        ..Default::default()
    };
    assert!(smooth::not_interpolation("a", "b", &other)
        .expect("refused")
        .contains("took the job as a \"deblur\" job"));
}

/// The same refusal on the stage's own path: a fake server that answers the job as the deblur-only service at the
/// video address did on 2026-11-20. Nothing may go up and the recording stays as it is; the job is cancelled and
/// deleted on the server.
#[test]
fn f1_17_s4_a_deblur_server_gets_no_upload_and_the_recording_is_left_alone() {
    use std::io::{BufRead, BufReader, Read, Write};
    let root = std::env::temp_dir().join(format!("naivepost-f117-deblur-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("deblur.naivepost");
    std::fs::create_dir_all(dir.join("sources")).unwrap();
    let tree = naivepost::layout::Tree::new(&dir).unwrap();
    let video = dir.join("sources/take.mkv");
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=160x90:rate=30",
            "-t",
            "2",
        ])
        .arg(&video)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success());
    let before = std::fs::read(&video).unwrap();
    // F1.6 S7's measure, written after the recording so it is read rather than measured again: one repeat of 0.1 s
    // in 2 s is 30 a minute, well over the 3 that make a recording worth sending.
    let frames = tree.frames_dir("take");
    std::fs::create_dir_all(&frames).unwrap();
    std::fs::write(
        frames.join("holds.tsv"),
        format!("{}\n0.500\t0.100\trepeat\n", naivepost::holds::TSV_HEADER),
    )
    .unwrap();

    let deblur = r#"{"id": "ebcbf1b41067", "name": "take.mkv", "size": 1, "state": "uploading", "settings": {"start": 0.0, "end": "", "fps": 30, "short_side": 816, "strength": 1.4, "model": "ltx-2.5-22b-distilled-Q5_K_M.gguf"}, "error": "", "received": 0}"#;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let record = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            if reader.read_line(&mut first).is_err() {
                continue;
            }
            let mut length = 0usize;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                    break;
                }
                if let Some(rest) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = rest.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0u8; length];
            let _ = reader.read_exact(&mut body);
            let asked: Vec<&str> = first.split_whitespace().take(2).collect();
            let asked = asked.join(" ");
            let answer = if asked == "POST /api/jobs" {
                deblur
            } else {
                "{}"
            };
            record.lock().unwrap().push(asked);
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
        }
    });

    let mut conf = naivepost::settings::Conf::default();
    conf.video_server = url.clone();
    let refused = smooth::smooth_source(
        &tree,
        &conf,
        "project:sources/take.mkv",
        &mut |_| {},
        &mut |_, _| {},
    )
    .expect_err("a deblur server cannot smooth");
    assert!(refused.contains("does not smooth video"), "{refused}");
    let asked = seen.lock().unwrap().clone();
    assert!(
        !asked.iter().any(|line| line.starts_with("PUT")),
        "nothing went up: {asked:?}"
    );
    assert!(
        asked.contains(&"POST /api/jobs/ebcbf1b41067/cancel".to_string()),
        "{asked:?}"
    );
    assert!(
        asked.contains(&"DELETE /api/jobs/ebcbf1b41067".to_string()),
        "{asked:?}"
    );
    assert_eq!(
        std::fs::read(&video).unwrap(),
        before,
        "the recording is as it was"
    );
    let left: Vec<String> = std::fs::read_dir(dir.join("sources"))
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, ["take.mkv"], "no upload copy left behind");
    let _ = std::fs::remove_dir_all(&root);
}

/// Review Prepare #13: a download cut off mid-stream fails the stage, the job is deleted on the service, and no
/// `.part` stays beside the recording (first rewrite: the half-fetched result stayed, and the job stood on the server).
#[test]
fn f1_17_a_download_cut_short_leaves_no_part_and_no_job() {
    use std::io::{BufRead, BufReader, Read, Write};
    let root = std::env::temp_dir().join(format!("naivepost-f117-cut-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("cut.naivepost");
    std::fs::create_dir_all(dir.join("sources")).unwrap();
    let tree = naivepost::layout::Tree::new(&dir).unwrap();
    let video = dir.join("sources/take.mkv");
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=160x90:rate=30",
            "-t",
            "2",
        ])
        .arg(&video)
        .status()
        .expect("ffmpeg runs");
    assert!(made.success());
    let before = std::fs::read(&video).unwrap();
    let frames = tree.frames_dir("take");
    std::fs::create_dir_all(&frames).unwrap();
    std::fs::write(
        frames.join("holds.tsv"),
        format!("{}\n0.500\t0.100\trepeat\n", naivepost::holds::TSV_HEADER),
    )
    .unwrap();

    let job = |state: &str, received: u64| {
        format!(
            r#"{{"id": "j1", "name": "take.mkv", "size": 1, "state": "{state}", "mode": "rife", "error": "", "received": {received}}}"#
        )
    };
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let record = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            if reader.read_line(&mut first).is_err() {
                continue;
            }
            let mut length = 0usize;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                    break;
                }
                if let Some(rest) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = rest.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0u8; length];
            let _ = reader.read_exact(&mut body);
            let asked: Vec<&str> = first.split_whitespace().take(2).collect();
            let asked = asked.join(" ");
            record.lock().unwrap().push(asked.clone());
            if asked.ends_with("/download") {
                // Promises a megabyte and sends three bytes: the stream breaks mid-way.
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: 1000000\r\nConnection: close\r\n\r\nabc"
                );
                continue;
            }
            let answer = if asked == "POST /api/jobs" {
                job("uploading", 0)
            } else if asked.starts_with("PUT ") {
                job("queued", u64::MAX / 2)
            } else if asked == "GET /api/jobs/j1" {
                job("done", u64::MAX / 2)
            } else {
                "{}".to_string()
            };
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
        }
    });

    let mut conf = naivepost::settings::Conf::default();
    conf.video_server = url.clone();
    let failed = smooth::smooth_source(
        &tree,
        &conf,
        "project:sources/take.mkv",
        &mut |_| {},
        &mut |_, _| {},
    );
    assert!(failed.is_err(), "a download cut short is no smoothed video");
    let asked = seen.lock().unwrap().clone();
    assert!(
        asked.contains(&"DELETE /api/jobs/j1".to_string()),
        "the job was deleted on the service: {asked:?}"
    );
    assert_eq!(
        std::fs::read(&video).unwrap(),
        before,
        "the recording is as it was"
    );
    let left: Vec<String> = std::fs::read_dir(dir.join("sources"))
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, ["take.mkv"], "no part file left behind: {left:?}");
    let _ = std::fs::remove_dir_all(&root);
}
