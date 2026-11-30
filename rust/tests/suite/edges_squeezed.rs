//! 04 F1.11: a word the aligner squeezed is found at a cut edge, and timed again by what the speech recognizer heard.

use crate::common::word;
use naivepost::edges::{self, AlignedWord};
use naivepost::retime;
use serde_json::json;

/// Ten words at 0.07 s a letter, then "vierhunderteins" stretched over the start of "heißt" (squeezed to 80 ms).
fn session() -> Vec<AlignedWord> {
    let mut words = Vec::new();
    let mut at = 0.0;
    for text in [
        "eins", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun", "zehn",
    ] {
        let length = 0.07 * text.chars().count() as f64;
        words.push(word(text, at, at + length));
        at += length + 0.1;
    }
    words.push(word("vierhunderteins", 3.80, 4.95));
    words.push(word("heißt", 4.95, 5.03));
    words.push(word("offiziell", 5.03, 5.60));
    words
}

#[test]
fn the_pace_is_read_off_the_words_themselves() {
    let pace = edges::pace(&session(), 2.0).unwrap();
    assert!((pace - 0.07).abs() < 0.01, "{pace}");
}

#[test]
fn a_squeezed_word_counts_only_at_a_cut_edge() {
    let words = session();
    assert!(retime::squeezed(&words, 11), "heißt: 5 letters in 80 ms");
    assert!(!retime::squeezed(&words, 12));
    // heißt is removed, the word before it kept: an edge.
    let mut kept = vec![true; words.len()];
    kept[11] = false;
    kept[12] = false;
    assert_eq!(retime::at_edges(&words, &kept), vec![11]);
    assert!(retime::at_edges(&words, &vec![true; words.len()]).is_empty());
    // A short word at the aligner's step is not squeezed.
    let mut short = session();
    short.push(word("die", 5.60, 5.68));
    assert!(!retime::squeezed(&short, 13));
}

#[test]
fn the_recognizers_words_come_back_on_the_session_clock() {
    // Parakeet-TDT's answer at 27:57, heard from 2237.0 on.
    let answer = json!({"text": "Ungültiges JSON 401 heißt offiziell", "words": [
        {"word": "Ungültiges", "start_sample": 6400, "end_sample": 16640},
        {"word": "JSON401", "start_sample": 16640, "end_sample": 42240},
        {"word": "heißt", "start_sample": 42240, "end_sample": 47360},
        {"word": "offiziell", "start_sample": 47360, "end_sample": 53760}]});
    let heard = retime::heard_words(&answer, 2237.0);
    assert_eq!(heard.len(), 4);
    let (start, end) = retime::heard_at("heißt", "401", "offiziell", &heard, 2239.97).unwrap();
    assert!((start.unwrap() - 2239.64).abs() < 1e-6 && (end.unwrap() - 2239.96).abs() < 1e-6);
    // Glued to the word before it, only the side that is its own is known.
    assert_eq!(
        retime::heard_at("401", "JSON", "heißt", &heard, 2239.0)
            .map(|(s, e)| (s.is_some(), e.is_some())),
        Some((false, true))
    );
    // Not heard at all.
    assert_eq!(
        retime::heard_at("London", "gebunden", "und", &heard, 2239.0),
        None
    );
    // A heard word that only ends like it is another word: "herausfinden finden", heard as "herausfinden".
    let one = vec![("herausfinden".to_string(), 1626.9, 1627.55)];
    assert_eq!(
        retime::heard_at("finden", "herausfinden", "wie", &one, 1627.55),
        None
    );
}

#[test]
fn new_times_go_in_and_the_neighbours_make_room() {
    let sources = vec!["a".to_string(); 3];
    let mut times = vec![(3.80, 4.95), (4.95, 5.03), (5.03, 5.60)];
    retime::apply(&mut times, &sources, 1, Some(4.62), Some(4.96));
    assert_eq!(times, vec![(3.80, 4.62), (4.62, 4.96), (5.03, 5.60)]);
    // A neighbour in another recording is not touched.
    let sources = vec!["a".to_string(), "b".to_string(), "b".to_string()];
    let mut times = vec![(3.80, 4.95), (4.95, 5.03), (5.03, 5.60)];
    retime::apply(&mut times, &sources, 1, Some(4.62), None);
    assert_eq!(times[0], (3.80, 4.95));
}

#[test]
fn the_timing_check_box_chooses_the_model() {
    let model = |id: &str, family: &str, task: &str| naivepost::services::AudioModel {
        id: id.into(),
        family: family.into(),
        task: task.into(),
    };
    let served = vec![
        model("qwen3-asr", "qwen3_asr", "asr"),
        model("parakeet-tdt", "parakeet_tdt", "asr"),
    ];
    // Empty: any model of the Parakeet-TDT family, whatever its id.
    assert_eq!(
        retime::chosen("", &served),
        Ok(Some("parakeet-tdt".to_string()))
    );
    // A typed id served for asr is used as typed; one not served is said.
    assert_eq!(
        retime::chosen("qwen3-asr", &served),
        Ok(Some("qwen3-asr".to_string()))
    );
    assert!(retime::chosen("kroko", &served).is_err());
    // `none` turns the check off, in any case.
    assert_eq!(retime::chosen("None", &served), Ok(None));
    // Nothing of the family served: no model, which the Test answers as a success.
    assert_eq!(retime::chosen("", &served[..1]), Ok(None));
    assert!(retime::timing_verdict("", &served[..1])
        .unwrap()
        .contains("none is a success"));
    assert!(retime::timing_verdict("", &served)
        .unwrap()
        .starts_with("parakeet-tdt is served"));
}

/// 12-admin 0:58: the take stops after "…in unterricht.ost.ch," (said "…punkt ost punkt ch"); the aligner gave the
/// URL 0.72 s and put the removed "dort" 0.88 s early, inside the URL, so the cut kept only "unterricht".
fn url_take() -> (Vec<(f64, f64)>, Vec<String>, Vec<bool>) {
    let times = vec![
        (56.38, 56.86), // in
        (56.94, 57.66), // unterricht.ost.ch,
        (58.14, 58.54), // dort (removed from here)
        (58.54, 59.50), // stehen
        (59.50, 59.82), // immer
    ];
    let sources = vec!["2026-11-26 15-10-34".to_string(); times.len()];
    (times, sources, vec![true, true, false, false, false])
}

#[test]
fn the_first_removed_word_after_kept_speech_is_asked_about_squeezed_or_not() {
    let (_, sources, kept) = url_take();
    assert_eq!(retime::after_kept(&kept, &sources), vec![2]);
    // Where the next recording begins, the kept speech did not stop inside a word.
    let mut two = sources.clone();
    two[2] = "2026-11-26 15-11-40".to_string();
    assert!(retime::after_kept(&kept, &two).is_empty());
}

#[test]
fn a_removed_word_heard_much_later_than_aligned_moves_the_kept_word_s_end() {
    let (mut times, sources, _) = url_take();
    // Parakeet: "unterrichtost.ch," 56.94-59.02, "dort" from 59.02.
    assert_eq!(retime::heard_later(&mut times, &sources, 2, 59.02), Some(3));
    assert_eq!(
        times,
        vec![
            (56.38, 56.86),
            (56.94, 59.02),
            (59.02, 59.02),
            (59.02, 59.50),
            (59.50, 59.82)
        ],
        "the URL runs up to where \"dort\" is heard; the removed words start no earlier"
    );

    // Within the recognizers' own disagreement (up to 0.32 s at every other edge measured): nothing moves.
    let (mut times, sources, _) = url_take();
    let before = times.clone();
    assert_eq!(retime::heard_later(&mut times, &sources, 2, 58.46), None);
    assert_eq!(times, before);
    assert_eq!(retime::LATE_SECONDS, 0.4);
}

/// 04 F1.11: a word written with a dot, slash or digit inside is said in parts; the late-heard rule may run the kept
/// word on over its pauses (12-admin 0:58), where after any other word a trough ends it (11-cloud 42:56, an "ähm").
#[test]
fn f1_11_a_word_written_short_is_said_in_parts() {
    assert!(naivepost::retime::said_in_parts("unterricht.ost.ch,"));
    assert!(naivepost::retime::said_in_parts("x402"));
    assert!(naivepost::retime::said_in_parts("HTTP/1.1"));
    assert!(!naivepost::retime::said_in_parts("Seiten."));
    assert!(!naivepost::retime::said_in_parts("werden."));
}
