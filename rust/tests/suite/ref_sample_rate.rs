//! §10 P.eng.refSampleRate — the voice reference is written at 48 kHz: above it ffmpeg writes a
//! `WAVE_FORMAT_EXTENSIBLE` header the audio server refuses, and `loudnorm` leaves 192 kHz behind it.

use crate::common::params;
use naivepost::narrate_data;
use naivepost::separate;
use naivepost::transcribe;

use crate::common;
use common::all_rows;

/// `params::find` only searches `prepare()`; this row lives on the Narrate page.
fn row_for(id: &str) -> params::Param {
    all_rows()
        .into_iter()
        .find(|param| param.id == id)
        .unwrap_or_else(|| panic!("{id} is not catalogued"))
}

#[test]
fn p_eng_refsamplerate_s1_the_rate_is_48000_and_catalogued_once() {
    let row = row_for("P.eng.refSampleRate");
    assert_eq!(
        row.from, "narrate_data::REF_SAMPLE_RATE",
        "a row must name the constant its rule reads (the prototype called it refRate)"
    );
    assert_eq!(row.spelled, "48000");
    assert_eq!(row.spelled.parse::<f64>().unwrap(), 48_000.0);
    assert!(
        !row.spelled.contains('.'),
        "no decimal point in an ffmpeg rate: {}",
        row.spelled
    );

    assert_eq!(
        params::family("P.eng.refSampleRate"),
        params::Family::Eng,
        "§10 files it among the engineering constants"
    );

    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.refSampleRate")
            .count(),
        1,
        "P.eng.refSampleRate catalogued more than once"
    );
}

#[test]
fn p_eng_refsamplerate_s2_at_the_ceiling_with_every_higher_rate_over_it() {
    assert_eq!(
        narrate_data::REF_SAMPLE_RATE.parse::<f64>().unwrap(),
        48_000.0,
        "exactly the ceiling"
    );

    // 88.2, 96 and loudnorm's 192 kHz would earn the extensible header; below 48 kHz throws bandwidth away.
    assert!(
        narrate_data::REF_SAMPLE_RATE.parse::<f64>().unwrap() <= 48_000.0,
        "the chosen value never crosses into the refused band"
    );
}

#[test]
fn p_eng_refsamplerate_s3_never_a_resample_down_from_any_source() {
    let ceiling = narrate_data::REF_SAMPLE_RATE.parse::<f64>().unwrap();

    assert!(
        ceiling > transcribe::SAMPLE_RATE as f64,
        "above the ASR's 16 kHz: {} > {}",
        ceiling,
        transcribe::SAMPLE_RATE
    );
    // The separation models run at 44.1 kHz stereo, the nearest source rate to the ceiling.
    let sep = separate::SAMPLE_RATE.parse::<f64>().unwrap();
    assert!(
        ceiling >= sep,
        "at or above the separation rate: {} >= {}",
        ceiling,
        sep
    );

    // The reference is the voice: samples thrown away make the clone duller than the speaker.
    assert!(
        ceiling - sep < 4_000.0,
        "the gap over the highest source rate is small: {}",
        ceiling - sep
    );
    assert!(
        ceiling / transcribe::SAMPLE_RATE as f64 == 3.0,
        "exactly three times the ASR rate, so that path is a clean integer upsample"
    );
}

#[test]
fn p_eng_refsamplerate_s4_three_rates_three_rules_none_interchangeable() {
    // 16 kHz for the ASR, 44.1 kHz for separation, 48 kHz for the reference: distinct, each its own module's.
    let asr_rate = transcribe::SAMPLE_RATE as f64;
    let sep_rate = separate::SAMPLE_RATE.parse::<f64>().unwrap();
    let ref_rate = narrate_data::REF_SAMPLE_RATE.parse::<f64>().unwrap();
    assert_eq!(asr_rate, 16_000.0);
    assert_eq!(sep_rate, 44_100.0);
    assert_eq!(ref_rate, 48_000.0);
    assert!(
        asr_rate < sep_rate && sep_rate < ref_rate,
        "three distinct rates"
    );

    // A 16 kHz clone source would give the voice half the speaker's top end.
    assert_ne!(
        narrate_data::REF_SAMPLE_RATE,
        transcribe::SAMPLE_RATE.to_string(),
        "the clone source is not written at transcription quality"
    );
    assert_ne!(
        narrate_data::REF_SAMPLE_RATE,
        separate::SAMPLE_RATE,
        "nor at the separation model's rate"
    );

    let loudness = row_for("P.eng.loudness");
    assert_eq!(loudness.from, "produce_render::LOUDNORM");
    assert!(
        naivepost::produce_render::LOUDNORM.contains("loudnorm"),
        "{}",
        naivepost::produce_render::LOUDNORM
    );
    assert!(
        naivepost::produce_render::LOUDNORM.contains("LRA=11"),
        "the render's own target, not the reference's: {}",
        naivepost::produce_render::LOUDNORM
    );
    assert_ne!(
        loudness.from, "narrate_data::REF_SAMPLE_RATE",
        "the mix's rule and the reference's write rate have different homes"
    );
}

#[test]
fn p_eng_refsamplerate_s5_a_usable_ffmpeg_argument_that_round_trips() {
    assert!(
        narrate_data::REF_SAMPLE_RATE
            .chars()
            .all(|c| c.is_ascii_digit()),
        "digits only: {}",
        narrate_data::REF_SAMPLE_RATE
    );
    assert_eq!(
        narrate_data::REF_SAMPLE_RATE.len(),
        5,
        "five characters: 48000"
    );
    assert_eq!(
        narrate_data::REF_SAMPLE_RATE.parse::<u32>().unwrap(),
        48_000
    );

    assert_eq!(
        format!("ar={}", narrate_data::REF_SAMPLE_RATE),
        "ar=48000",
        "what ffmpeg would actually be handed"
    );

    // Stored with no decimal point, so nothing downstream strips one before quoting it.
    assert!(!narrate_data::REF_SAMPLE_RATE.contains('.'));
    assert!(narrate_data::REF_SAMPLE_RATE.parse::<f64>().is_ok());
    assert_eq!(
        format!("{}", narrate_data::REF_SAMPLE_RATE.parse::<f64>().unwrap()),
        narrate_data::REF_SAMPLE_RATE
    );
    assert!(!format!("{}", narrate_data::REF_SAMPLE_RATE.parse::<f64>().unwrap()).contains('.'));

    // The pin prevents a format refusal: a 192 kHz write would earn the extensible header.
    assert!(
        192_000.0 > narrate_data::REF_SAMPLE_RATE.parse::<f64>().unwrap(),
        "an unpinned 192 kHz write would exceed the ceiling"
    );
    assert!(
        narrate_data::REF_SAMPLE_RATE.parse::<f64>().unwrap() <= 48_000.0,
        "pinned, it never does"
    );
}
