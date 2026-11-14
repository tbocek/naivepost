//! 05 F2.14 S2b (new): after a full stop the cut waits a beat before it leaves, where the recording has it.

use naivepost::suggest::{self, StopWord};
use naivepost::word_list::Word;

fn word(start: f64, end: f64, stop: bool) -> StopWord {
    StopWord { start, end, ends_sentence: stop }
}

#[test]
fn f2_14_s2b_a_cut_after_a_full_stop_waits_a_beat() {
    // 10-htlc: "… eingesetzt werden." ends at 74.11, the cut stood at 74.20, the recording runs to 77.46.
    let words = [word(73.31, 74.03, false), word(74.03, 74.11, true), word(82.45, 82.85, false)];
    let spans = [(0.0, 77.46), (81.0, 281.0)];
    let segs = [(1.69, 74.20), (82.33, 90.0)];
    let (out, moved) = suggest::breathe_after_stops(&segs, &words, &spans, 0.5);
    assert_eq!(moved, 1);
    assert!((out[0].1 - 74.70).abs() < 1e-9, "{out:?}");
    assert_eq!(out[1], segs[1], "the piece that ends in mid-sentence stays tight");
}

#[test]
fn f2_14_s2b_the_beat_is_only_what_the_recording_has() {
    let spans = [(0.0, 100.0)];
    // The speaker starts again 0.3 s after the full stop: the beat ends a word pad before that word.
    let words = [word(9.0, 10.0, true), word(10.3, 10.8, false), word(20.0, 21.0, false)];
    let (out, _) = suggest::breathe_after_stops(&[(0.0, 10.05), (20.0, 30.0)], &words, &spans, 0.5);
    assert!((out[0].1 - (10.3 - naivepost::edges::WORD_PAD)).abs() < 1e-9, "{out:?}");

    // The recording ends 0.2 s after the word: no further.
    let (out, _) = suggest::breathe_after_stops(&[(0.0, 10.05)], &[word(9.0, 10.0, true)], &[(0.0, 10.2)], 0.5);
    assert!((out[0].1 - 10.2).abs() < 1e-9, "{out:?}");

    // The next kept piece starts sooner than the beat: the two meet, they never overlap.
    let words = [word(9.0, 10.0, true), word(10.9, 11.0, false)];
    let (out, _) = suggest::breathe_after_stops(&[(0.0, 10.05), (10.2, 12.0)], &words, &spans, 0.5);
    assert!((out[0].1 - 10.2).abs() < 1e-9, "{out:?}");

    // A piece that already keeps the beat after its last word (dead air's own) is left alone.
    let (out, moved) = suggest::breathe_after_stops(&[(0.0, 10.6)], &[word(9.0, 10.0, true)], &spans, 0.5);
    assert_eq!((out[0].1, moved), (10.6, 0));

    // Not a sentence's end: nothing.
    let (out, moved) = suggest::breathe_after_stops(&[(0.0, 10.05)], &[word(9.0, 10.0, false)], &spans, 0.5);
    assert_eq!((out[0].1, moved), (10.05, 0));
}

#[test]
fn f2_14_s2b_a_sentence_ends_where_the_transcript_says() {
    for (written, stop) in [
        ("werden.", true),
        ("eingesetzt?", true),
        ("Ja!", true),
        ("gesagt.\u{201c}", true),
        ("(siehe Folie.)", true),
        ("und\u{2026}", true),
        ("heißt,", false),
        ("z.B", false),
        ("Swap", false),
        ("", false),
    ] {
        assert_eq!(suggest::ends_sentence(written), stop, "{written:?}");
    }
    let w = |written: &str, start: f64| Word {
        source: "a".into(),
        match_word: String::new(),
        written: written.into(),
        start,
        end: start + 0.4,
        stray: false,
        dropped: false,
    };
    // "Cross-Chain." is printed over two spoken words: the sentence ends on the second.
    let stops = suggest::stop_words(&[w("das", 0.0), w("Cross-Chain.", 1.0), w("", 1.5), w("Und", 3.0)]);
    let flags: Vec<bool> = stops.iter().map(|each| each.ends_sentence).collect();
    assert_eq!(flags, [false, false, true, false]);
    assert_eq!(
        suggest::breath_log(12, 0.5),
        ">>> cut by the words: 12 cut(s) after a full stop wait up to 0.5 s before they leave"
    );
}
