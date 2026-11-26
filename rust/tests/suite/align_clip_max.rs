//! §10-parameters · P.eng.alignClipMaxSeconds (120 s): a bare `start` past this ceiling is samples an aligner did
//! not label, so it is divided by the sample rate. Checked through `align::parse_words` (`align::time` is private).

use crate::common::params;
use naivepost::align;
use naivepost::transcribe::{self, SAMPLE_RATE};
use serde_json::json;

use crate::common;
use common::all_rows;

/// `end` is pinned at 1.0 s: `parse_words` skips an entry that lacks either time.
fn starting_at(value: f64) -> serde_json::Value {
    json!({ "word": "a", "start": value, "end": 1.0 })
}

fn start_secs(entry: serde_json::Value) -> f64 {
    let body = json!({ "words": [entry] });
    let words = align::parse_words(&body).expect("one word with a start");
    transcribe::seconds(words[0].start_sample)
}

#[test]
fn p_eng_alignclipmaxseconds_s1_the_ceiling_is_120_and_catalogued_once() {
    assert_eq!(align::PLAIN_AS_SAMPLES, 120.0);

    let row = params::prepare()
        .into_iter()
        .find(|param| param.id == "P.eng.alignClipMaxSeconds")
        .expect("the ceiling must be catalogued for Prepare, whose align pass reads it");
    assert_eq!(
        row.from, "align::PLAIN_AS_SAMPLES",
        "a row must name the constant its rule reads (the prototype called it alignClipMax)"
    );
    assert_eq!(row.spelled, "120");
    assert_eq!(row.spelled.parse::<f64>().unwrap(), 120.0);

    assert_eq!(
        params::family("P.eng.alignClipMaxSeconds"),
        params::Family::Eng,
        "§10 files it among the engineering constants"
    );

    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.alignClipMaxSeconds")
            .count(),
        1,
        "P.eng.alignClipMaxSeconds catalogued more than once"
    );
}

#[test]
fn p_eng_alignclipmaxseconds_s2_past_the_ceiling_the_number_was_samples() {
    // 32000 and 48000 read as samples, 2.0 s and 3.0 s; as seconds they would sit eight hours in.
    let word = align::parse_words(&json!({
        "words": [{ "word": "a", "start": 32000.0, "end": 48000.0 }]
    }))
    .expect("a mislabelled sample count still parses");
    assert_eq!(
        transcribe::seconds(word[0].start_sample),
        2.0,
        "start read as samples"
    );
    assert_eq!(
        transcribe::seconds(word[0].end_sample),
        3.0,
        "end read as samples"
    );
    assert_eq!(word[0].start_sample, 32_000);
    assert_eq!(word[0].end_sample, 48_000);

    // Each key is judged on its own size.
    let mixed = align::parse_words(&json!({
        "words": [{ "word": "a", "start": 5.0, "end": 32000.0 }]
    }))
    .expect("mixed units parse");
    assert_eq!(
        transcribe::seconds(mixed[0].start_sample),
        5.0,
        "the small one stayed seconds"
    );
    assert_eq!(
        transcribe::seconds(mixed[0].end_sample),
        2.0,
        "the large one became samples"
    );
}

/// S3: at and below the ceiling a bare number is seconds; the comparison is strict.
#[test]
fn p_eng_alignclipmaxseconds_s3_at_or_below_the_ceiling_it_means_seconds() {
    assert_eq!(start_secs(starting_at(1.0)), 1.0, "a plain second");
    assert_eq!(
        start_secs(starting_at(60.0)),
        60.0,
        "60 s is well inside the ceiling and is NOT divided"
    );

    assert_eq!(
        start_secs(starting_at(120.0)),
        120.0,
        "exactly the ceiling is not past it"
    );
    // 120.1 is rounded to whole samples on the way in (`to_sample`): 120 samples, read back as exactly 0.0075 s.
    let crossed = start_secs(starting_at(120.1));
    assert_eq!(
        crossed,
        120.0 / SAMPLE_RATE as f64,
        "divided by the rate, rounded to a sample"
    );
    assert!(
        (crossed - 0.0075).abs() < 1e-12,
        "0.0075 s after sample rounding: got {crossed}"
    );
    assert_ne!(crossed, 120.1, "it was not kept as seconds");

    assert!(
        (120.0 / crossed) > 10_000.0,
        "at 120.0 vs 120.1 the readings diverge hugely: {} vs {}",
        120.0,
        crossed
    );
}

/// S4: the ceiling sits above every legitimate value and is checked only on the bare key.
#[test]
fn p_eng_alignclipmaxseconds_s4_no_legitimate_second_reaches_the_ceiling() {
    // The longest clip sent is `WINDOW` (60 s), half the ceiling.
    assert_eq!(align::WINDOW, 60.0);
    assert_eq!(align::MIN_PIECE, 15.0);
    const {
        assert!(
            align::WINDOW < align::PLAIN_AS_SAMPLES,
            "the longest clip is under the ceiling: … < …"
        )
    };
    const {
        assert!(
            align::MIN_PIECE < align::PLAIN_AS_SAMPLES,
            "and so is the halved floor"
        )
    };
    assert_eq!(
        align::PLAIN_AS_SAMPLES / align::WINDOW,
        2.0,
        "exactly double the longest clip"
    );

    assert_eq!(start_secs(starting_at(align::WINDOW)), 60.0);

    // A key that says "sample" is divided unconditionally: 1_920_000 samples read as 120 s.
    let stated_samples = align::parse_words(&json!({
        "words": [{ "word": "a", "start_sample": 1_920_000u64, "end_sample": 1_920_001u64 }]
    }))
    .expect("stated samples parse");
    assert!(
        (transcribe::seconds(stated_samples[0].start_sample) - 120.0).abs() < 1e-9,
        "a stated sample count is divided regardless of size"
    );
    let stated_ms = align::parse_words(&json!({
        "words": [{ "word": "a", "start_ms": 120_000.0, "end_ms": 121_000.0 }]
    }))
    .expect("stated millis parse");
    assert!(
        (transcribe::seconds(stated_ms[0].start_sample) - 120.0).abs() < 1e-9,
        "120000 ms reads as 120 s without the ceiling"
    );
    assert_ne!(
        start_secs(starting_at(120_000.0)),
        120.0,
        "the same number written bare is treated as samples"
    );

    // The ceiling rescues a mislabelled number, not a missing one.
    let missing = align::parse_words(&json!({ "words": [{ "word": "a" }] }));
    assert_eq!(
        missing.unwrap_err(),
        "no words in the answer",
        "a missing time is not rescued"
    );
}

#[test]
fn p_eng_alignclipmaxseconds_s5_neighbours_by_home_not_by_proximity() {
    // `P.machine.alignChunkMaxSeconds` caps the clip sent; this caps the number returned.
    let chunk_max =
        params::find("P.machine.alignChunkMaxSeconds").expect("alignChunkMaxSeconds is catalogued");
    assert_eq!(chunk_max.from, "align::WINDOW");
    assert_eq!(chunk_max.spelled, "60");
    assert_ne!(
        chunk_max.from, "align::PLAIN_AS_SAMPLES",
        "distinct homes for distinct rules"
    );
    const { assert!(align::WINDOW < align::PLAIN_AS_SAMPLES) };

    assert_eq!(align::PAD, 0.25);
    assert_eq!(align::CUT_SEEK, 4.0);
    let pad = align::PAD;
    let seek = align::CUT_SEEK;
    assert!(pad < seek, "the pad is smaller than the reach");
    let ceiling = align::PLAIN_AS_SAMPLES;
    assert!(
        seek < ceiling,
        "and both are dwarfed by the ceiling: {seek} << {ceiling}"
    );

    // The ceiling decides that a number is samples; `P.eng.asrSampleRate` decides how many seconds they are.
    let rate = params::find("P.eng.asrSampleRate").expect("asrSampleRate is catalogued");
    assert_eq!(rate.from, "transcribe::SAMPLE_RATE");
    assert_eq!(SAMPLE_RATE, 16_000);
    // Round trip: 32000 written bare -> 2.0 s -> 32000 samples.
    let rescued = align::parse_words(
        &json!({ "words": [{ "word": "a", "start": 32000.0, "end": 32001.0 }] }),
    )
    .expect("rescued");
    let as_seconds = transcribe::seconds(rescued[0].start_sample);
    assert_eq!(
        as_seconds,
        32_000.0 / SAMPLE_RATE as f64,
        "divided by the rate"
    );
    assert_eq!(
        rescued[0].start_sample, 32_000,
        "and lands back on the original sample count"
    );

    // A bare 16000 (one second of samples) is past the ceiling and reads as 1.0 s.
    assert!(
        SAMPLE_RATE as f64 > align::PLAIN_AS_SAMPLES,
        "one second's worth of samples always trips the ceiling"
    );
    assert_eq!(start_secs(starting_at(16_000.0)), 1.0);
}
