//! What the app does with answers that are not what was asked for: empty, truncated, wrong shape, or noise.
//! Every reader here must come back with "nothing" or a refusal, never a panic and never a made-up value.

use naivepost::{align, describe, holds, joins, smooth};
use proptest::prelude::*;
use serde_json::json;

#[test]
fn a_join_answer_without_its_object_is_no_answer() {
    assert_eq!(joins::parse_quotes(""), None);
    assert_eq!(
        joins::parse_quotes("I would remove the repeated words."),
        None
    );
    assert_eq!(joins::parse_quotes("{"), None);
    assert_eq!(joins::parse_quotes("} drop {"), None);
    assert_eq!(joins::parse_quotes(r#"{"something": "else"}"#), None);
    // A fence or prose around a real object is tolerated.
    assert_eq!(
        joins::parse_quotes("```json\n{\"drop_before\": \"and the\"}\n```"),
        Some(("and the".to_string(), String::new()))
    );
}

#[test]
fn describe_prose_with_no_label_records_nothing() {
    let stamps = [0.0, 2.0, 4.0, 6.0];
    assert!(describe::prose_calls("", &stamps).is_empty());
    assert!(describe::prose_calls("The slide shows a table.", &stamps).is_empty());
    // A label in mid-line is the model thinking aloud, not an answer.
    assert!(describe::prose_calls("**Drafting EVENT:** the slide", &stamps).is_empty());
}

#[test]
fn an_aligner_answer_with_no_words_is_refused_not_guessed() {
    let places_nothing = |body: serde_json::Value| {
        align::parse_words(&body)
            .map(|words| words.is_empty())
            .unwrap_or(true)
    };
    assert!(places_nothing(json!(null)));
    assert!(places_nothing(json!("words")));
    assert!(places_nothing(json!({"words": "not a list"})));
}

#[test]
fn a_video_job_answer_that_is_not_a_job_is_none() {
    assert!(smooth::parse_job("").is_none());
    assert!(smooth::parse_job("<html>502 Bad Gateway</html>").is_none());
    assert!(
        smooth::parse_job(r#"{"id": "j1"}"#).is_none(),
        "a job without its state says nothing about it"
    );
    assert!(smooth::parse_job(r#"{"id": "j1", "state": 3}"#).is_none());
    assert!(
        smooth::parse_job(r#"{"state": "running"}"#).is_none(),
        "a job without an id cannot be asked about again"
    );
    assert_eq!(smooth::frame_rate(""), None);
    assert_eq!(smooth::frame_rate("0/0"), None);
}

#[test]
fn a_scan_or_hold_file_with_junk_lines_keeps_only_whole_rows() {
    let scan =
        "frame:0 pts:0 pts_time:0\nlavfi.signalstats.YMAX=nonsense\nlavfi.signalstats.YMAX=5\n";
    assert!(
        holds::parse_scan(scan).is_empty(),
        "a value with no time before it is dropped"
    );
    let file = "# freezes 2\n0.100\t0.150\trepeat\nnot a row\n1.0\n2.000\tx\n3.000\t0.200\tlate\n";
    let read = holds::parse_tsv(file);
    assert_eq!(read.len(), 2);
    assert_eq!(
        (read[1].at, read[1].seconds, read[1].late),
        (3.0, 0.2, true)
    );
}

proptest! {
    /// No string makes a reader panic.
    #[test]
    fn no_text_makes_a_reader_panic(text in ".{0,200}") {
        let _ = joins::parse_quotes(&text);
        let _ = describe::prose_calls(&text, &[0.0, 1.0]);
        let _ = holds::parse_scan(&text);
        let _ = holds::parse_tsv(&text);
        let _ = smooth::parse_job(&text);
        let _ = smooth::frame_rate(&text);
    }
}
