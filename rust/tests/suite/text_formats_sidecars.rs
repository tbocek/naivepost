//! §01 §6 part 2: `requests.tsv`'s eighteen timed columns, the ASR sidecars, the short-take silence that asks no
//! server, `meta.env`, `.frames` and `scenes.tsv`.

use std::path::Path;

use crate::common;
use common::{project_tree as project, read_file_text as read};
use naivepost::requests::{self, Outcome, Request, SceneChange, Service, Word, WordsDoc};

fn plant(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// `first_byte_s` is a value §6's two decimals hold exactly, so a row read back equals the row written.
fn full() -> Request {
    Request {
        started: "2026-09-16 17:25:30.412".to_string(),
        run: "0916-172530".to_string(),
        step: "describe".to_string(),
        job: "batch 3".to_string(),
        service: Service::Llm,
        model: "gpt-x".to_string(),
        kind: "chat".to_string(),
        sent_bytes: Some(1200),
        images: Some(4),
        received_bytes: Some(9000),
        tokens_in: Some(10),
        tokens_out: Some(20),
        wait_s: Some(0.5),
        first_byte_s: Some(1.23),
        on_wire_s: Some(3.0),
        thinking_s: None,
        outcome: Outcome::Error("connection refused".to_string()),
        attempt: 2,
    }
}

#[test]
fn sec_01_project_and_files_6_text_formats_the_request_log_header_names_eighteen_columns() {
    let fields: Vec<&str> = requests::HEADER.split('\t').collect();
    assert_eq!(fields.len(), 18, "{}", requests::HEADER);
    // A column added later goes at the end, and an old row simply has nothing there.
    assert_eq!(
        fields,
        [
            "started",
            "run",
            "step",
            "job",
            "service",
            "model",
            "kind",
            "sent_bytes",
            "images",
            "received_bytes",
            "tokens_in",
            "tokens_out",
            "wait_s",
            "first_byte_s",
            "on_wire_s",
            "thinking_s",
            "outcome",
            "attempt"
        ]
    );
}

#[test]
fn sec_01_project_and_files_6_text_formats_a_request_is_written_as_eighteen_tab_separated_fields() {
    let line = requests::write_line(&full());
    assert!(line.ends_with('\n'));
    // The service lower-case, `error <reason>` as one field, every second at two decimals.
    assert_eq!(
        line.trim_end(),
        "2026-09-16 17:25:30.412\t0916-172530\tdescribe\tbatch 3\tllm\tgpt-x\tchat\t1200\t4\t\
         9000\t10\t20\t0.50\t1.23\t3.00\t\terror connection refused\t2"
    );

    assert_eq!(requests::parse_line(&line).unwrap(), full());
}

#[test]
fn sec_01_project_and_files_6_text_formats_a_cache_hit_has_no_time_on_the_wire() {
    let cache = Request {
        started: "2026-09-16 17:25:31.000".to_string(),
        step: "transcribe".to_string(),
        service: Service::Audio,
        kind: "asr".to_string(),
        outcome: Outcome::Cache,
        attempt: 1,
        ..Default::default()
    };
    let line = requests::write_line(&cache);
    // Empty fields, not zeros: no time taken and never on the wire are different facts.
    assert!(line.contains("\t\t\t\t\t\tcache\t1\n"), "{line}");

    let back = requests::parse_line(&line).unwrap();
    assert_eq!(back.on_wire_s, None);
    assert_eq!(back.wait_s, None);
    assert_eq!(back.first_byte_s, None);
    assert_eq!(back.thinking_s, None);
    assert_eq!(back.sent_bytes, None);
    assert_eq!(back.outcome, Outcome::Cache);

    let timed = Request {
        on_wire_s: Some(3.0),
        ..cache.clone()
    };
    assert!(requests::write_line(&timed).contains("\t3.00\t"));
}

#[test]
fn sec_01_project_and_files_6_text_formats_the_outcome_column_is_one_of_the_named_answers() {
    for (text, outcome) in [
        ("ok", Outcome::Ok),
        ("cache", Outcome::Cache),
        ("stalled", Outcome::Stalled),
        ("cancelled", Outcome::Cancelled),
        ("error 500", Outcome::Error("500".to_string())),
        (
            "error connection refused",
            Outcome::Error("connection refused".to_string()),
        ),
    ] {
        let parsed: Outcome = text.parse().expect(text);
        assert_eq!(parsed, outcome);
        assert_eq!(parsed.to_string(), text);
    }

    let err = "nope".parse::<Outcome>().unwrap_err();
    assert!(err.contains("not an outcome"), "{err}");
    let line = requests::write_line(&Request {
        outcome: Outcome::Stalled,
        ..Default::default()
    });
    plant(
        &project("bad-outcome").0.join("demo.naivepost/requests.tsv"),
        "whatever",
    );
    let bad = full();
    let mut bad = bad;
    bad.outcome = Outcome::Ok;
    let row = requests::write_line(&bad).replace("\tok\t", "\tnope\t");
    let err = requests::parse_line(&row).unwrap_err();
    assert!(err.contains("not an outcome"), "{err}");
    assert!(!line.is_empty());
}

#[test]
fn sec_01_project_and_files_6_text_formats_the_log_is_appended_to_and_never_rewritten() {
    let (_root, t) = project("append");
    let path = t.requests_tsv();

    requests::record(&t, &full()).unwrap();
    let text = read(&path);
    assert_eq!(text.lines().count(), 2, "{text}");
    assert_eq!(text.lines().next().unwrap(), requests::HEADER);

    requests::record(&t, &full()).unwrap();
    let text = read(&path);
    assert_eq!(text.matches(requests::HEADER).count(), 1, "{text}");
    assert_eq!(text.lines().count(), 3, "{text}");

    let mut retry = full();
    retry.attempt = 3;
    requests::record(&t, &retry).unwrap();
    let rows = requests::read(&t).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[2].attempt, 3);
    assert_eq!(rows[0], full());

    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o644
    );

    // Repairing a hand-written line would rewrite history the file is the only record of.
    let (_root, hand) = project("hand-edited");
    plant(&hand.requests_tsv(), "an old row\n");
    requests::record(&hand, &full()).unwrap();
    let text = read(&hand.requests_tsv());
    assert!(text.starts_with("an old row\n"), "{text}");
    assert_eq!(text.lines().count(), 3, "{text}");
    assert_eq!(text.lines().nth(1).unwrap(), requests::HEADER);
}

#[test]
fn sec_01_project_and_files_6_text_formats_a_new_project_starts_an_empty_log() {
    let (_root, t) = project("empty-log");
    assert!(requests::read(&t).unwrap().is_empty());
    assert!(!t.requests_tsv().exists());

    plant(&t.requests_tsv(), "");
    requests::record(&t, &full()).unwrap();
    assert_eq!(
        read(&t.requests_tsv()).lines().next().unwrap(),
        requests::HEADER
    );

    let (_root, old) = project("old-row");
    plant(
        &old.requests_tsv(),
        "2026-01-01 00:00:00.000\trun\tcut\t\tllm\tgpt-x\tchat\n",
    );
    let rows = requests::read(&old).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].step, "cut");
    assert_eq!(rows[0].service, Service::Llm);
    // A row from before retries existed was the first try.
    assert_eq!(rows[0].on_wire_s, None);
    assert_eq!(rows[0].attempt, 1);

    let (_root, broken) = project("broken-row");
    plant(&broken.requests_tsv(), "only\tthree\n");
    let err = requests::read(&broken).unwrap_err();
    assert!(err.contains("requests.tsv"), "{err}");

    let (_root, wrong) = project("wrong-service");
    plant(
        &wrong.requests_tsv(),
        "a\tb\tc\td\tvideo\te\tchat\t\t\t\t\t\t\t\t\t\tok\t1\n",
    );
    let err = requests::read(&wrong).unwrap_err();
    assert!(err.contains("not a service"), "{err}");
}

#[test]
fn sec_01_project_and_files_6_text_formats_started_is_local_time_with_milliseconds() {
    // The epoch, a negative offset, a millisecond before midnight at a year boundary and one before a leap day.
    assert_eq!(requests::format_started(0, 0), "1970-01-01 00:00:00.000");
    assert_eq!(
        requests::format_started(1_789_000_000_412, 7200),
        "2026-09-10 02:26:40.412"
    );
    assert_eq!(
        requests::format_started(1_700_000_000_123, -12600),
        "2023-11-14 18:43:20.123"
    );
    assert_eq!(
        requests::format_started(1_735_689_600_000, 0),
        "2025-01-01 00:00:00.000"
    );
    assert_eq!(
        requests::format_started(1_709_683_199_999, 0),
        "2024-03-05 23:59:59.999"
    );
    assert_eq!(
        requests::format_started(-86_400_001, 0),
        "1969-12-30 23:59:59.999"
    );
}

#[test]
fn sec_01_project_and_files_6_text_formats_words_json_is_the_asr_servers_own_document() {
    let (_root, t) = project("words");
    let doc = WordsDoc {
        text: "we start".to_string(),
        words: vec![
            Word {
                word: "we".to_string(),
                start_sample: 0,
                end_sample: 8000,
            },
            Word {
                word: "start".to_string(),
                start_sample: 8000,
                end_sample: 17000,
            },
        ],
    };
    requests::write_words(&t, "lecture", &doc).unwrap();

    let text = read(&t.words_json("lecture"));
    assert!(text.contains("\"text\":\"we start\""), "{text}");
    assert!(text.contains("\"word\":\"we\""), "{text}");
    assert!(text.contains("\"start_sample\":0"), "{text}");
    assert!(text.contains("\"end_sample\":17000"), "{text}");
    assert_eq!(
        requests::read_words(&t, "lecture").unwrap(),
        Some(doc.clone())
    );

    let aligned = requests::AlignedDoc {
        words: doc.words.clone(),
    };
    requests::write_aligned(&t, "lecture", &aligned).unwrap();
    let text = read(&t.words_aligned_json("lecture"));
    assert!(text.starts_with("{\"words\":["), "{text}");
    assert!(!text.contains("\"text\":"), "{text}");
    assert_eq!(
        requests::read_aligned(&t, "lecture").unwrap(),
        Some(aligned)
    );
}

#[test]
fn sec_01_project_and_files_6_text_formats_turns_and_chunks_are_bare_arrays() {
    let (_root, t) = project("arrays");
    let turns = [requests::Turn {
        start_sample: 100,
        end_sample: 9000,
        speaker_id: 1,
    }];
    requests::write_turns(&t, "lecture", &turns).unwrap();

    let text = read(&t.turns_json("lecture"));
    assert!(text.starts_with('['), "{text}");
    assert!(text.contains("\"speaker_id\":1"), "{text}");
    assert_eq!(requests::read_turns(&t, "lecture").unwrap(), turns);

    let chunks = [requests::Chunk {
        s: 0.0,
        e: 30.0,
        text: "the first thirty seconds".to_string(),
    }];
    requests::write_chunks(&t, "lecture", &chunks).unwrap();
    let text = read(&t.asrchunks_json("lecture"));
    assert!(text.starts_with("[{"), "{text}");
    for key in ["\"s\":", "\"e\":", "\"text\":"] {
        assert!(text.contains(key), "{key} missing from {text}");
    }
    assert_eq!(requests::read_chunks(&t, "lecture").unwrap(), chunks);

    requests::write_turns(&t, "silent", &[]).unwrap();
    assert_eq!(read(&t.turns_json("silent")), "[]");
    assert!(requests::read_turns(&t, "never-ran").unwrap().is_empty());
    assert!(requests::read_chunks(&t, "never-ran").unwrap().is_empty());
    assert_eq!(requests::read_words(&t, "never-ran").unwrap(), None);
}

#[test]
fn sec_01_project_and_files_6_text_formats_a_recording_under_the_short_take_bound_is_written_as_silence(
) {
    // P.policy.minTakeSeconds: a shorter recording is written up as silence with no server asked (§6).
    assert_eq!(requests::MIN_TAKE_SECONDS, 2.0);
    assert!(requests::is_short(1.999, requests::MIN_TAKE_SECONDS));
    // Exactly the bound is a take.
    assert!(!requests::is_short(2.0, requests::MIN_TAKE_SECONDS));
    assert!(!requests::is_short(30.0, requests::MIN_TAKE_SECONDS));

    let (_root, t) = project("silence");
    requests::write_silence(&t, "blip").unwrap();

    // A lone newline: the file exists so every later step resumes rather than re-asking.
    assert_eq!(read(&t.transcript_txt("blip")), "\n");
    // An empty `words` array would be a second way to say nothing was heard.
    assert_eq!(read(&t.words_json("blip")), r#"{"text":""}"#);
    assert_eq!(read(&t.turns_json("blip")), "[]");
    // No ASR request was made, so no asrchunks.json.
    assert!(!t.asrchunks_json("blip").exists());

    let words = requests::read_words(&t, "blip").unwrap().expect("written");
    assert_eq!(words.text, "");
    assert!(words.words.is_empty());
    assert!(requests::read_turns(&t, "blip").unwrap().is_empty());

    use std::os::unix::fs::PermissionsExt;
    for path in [
        t.transcript_txt("blip"),
        t.words_json("blip"),
        t.turns_json("blip"),
    ] {
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o644,
            "{}",
            path.display()
        );
    }
}

#[test]
fn sec_01_project_and_files_6_text_formats_the_frames_marker_holds_the_grid_and_the_scene_threshold(
) {
    let (_root, t) = project("frames");
    requests::write_frames_marker(&t, "lecture", 0.25, 0.35).unwrap();

    // Frames are always the video's own size (§6), so the marker holds only the grid and the scene threshold.
    assert_eq!(read(&t.frames_marker("lecture")), "0.25|0.35\n");
    assert_eq!(
        requests::read_frames_marker(&t, "lecture").unwrap(),
        Some((0.25, 0.35))
    );

    assert_eq!(
        t.frames_marker("lecture"),
        t.frames_dir("lecture").join(".frames")
    );

    assert_eq!(requests::read_frames_marker(&t, "never").unwrap(), None);

    plant(&t.frames_marker("lecture"), "0.25\n");
    let err = requests::read_frames_marker(&t, "lecture").unwrap_err();
    assert!(err.contains("grid"), "{err}");
}

#[test]
fn sec_01_project_and_files_6_text_formats_scenes_tsv_is_a_time_and_a_score_per_scene_change() {
    let (_root, t) = project("scenes");
    requests::write_scenes(
        &t,
        "lecture",
        &[
            SceneChange {
                time: 34.7,
                score: 0.42,
            },
            SceneChange {
                time: 65.0,
                score: 1.0,
            },
        ],
    )
    .unwrap();

    assert_eq!(read(&t.scenes_tsv("lecture")), "34.70\t0.42\n65.00\t1\n");
    let back = crate::common::read_scenes(&t, "lecture");
    assert_eq!(back.len(), 2);
    assert_eq!((back[0].time, back[0].score), (34.7, 0.42));
    assert_eq!((back[1].time, back[1].score), (65.0, 1.0));

    assert!(crate::common::read_scenes(&t, "never").is_empty());
    requests::write_scenes(&t, "oneshot", &[]).unwrap();
    assert_eq!(read(&t.scenes_tsv("oneshot")), "");
    assert!(crate::common::read_scenes(&t, "oneshot").is_empty());
}
