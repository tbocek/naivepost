//! §10 P.eng.refLoudness — the voice reference is levelled ("I −16, TP −1.5, LRA 7") before the model hears it,
//! because a clone is only as loud as its source.

use crate::common::params;
use naivepost::narrate_data;
use naivepost::produce_render;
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

fn knobs(filter: &str) -> Vec<(String, f64)> {
    let tail = filter.split("loudnorm=").nth(1).unwrap_or_default();
    tail.split(':')
        .filter_map(|pair| {
            let mut halves = pair.splitn(2, '=');
            let key = halves.next()?.to_string();
            let value = halves.next()?.parse::<f64>().ok()?;
            Some((key, value))
        })
        .collect()
}

fn knob(filter: &str, name: &str) -> f64 {
    knobs(filter)
        .into_iter()
        .find(|(key, _)| key == name)
        .unwrap_or_else(|| panic!("{filter} sets no {name}"))
        .1
}

#[test]
fn p_eng_refloudness_s1_the_target_is_i16_tp15_lra7_and_catalogued_once() {
    assert_eq!(narrate_data::REF_LOUDNESS, "loudnorm=I=-16:TP=-1.5:LRA=7");

    let row = row_for("P.eng.refLoudness");
    assert_eq!(
        row.from, "narrate_data::REF_LOUDNESS",
        "a row must name the constant its rule reads (the prototype called it refLoud)"
    );
    // ASCII hyphen-minus, as the filter needs; §10's typographic minus is presentation only.
    assert_eq!(row.spelled, "I -16, TP -1.5, LRA 7");
    assert!(
        !row.spelled.contains('\u{2212}'),
        "no unicode minus in a generated row"
    );

    assert_eq!(
        params::family("P.eng.refLoudness"),
        params::Family::Eng,
        "§10 files it among the engineering constants"
    );

    assert_eq!(
        all_rows()
            .iter()
            .filter(|param| param.id == "P.eng.refLoudness")
            .count(),
        1,
        "P.eng.refLoudness catalogued more than once"
    );
}

#[test]
fn p_eng_refloudness_s2_three_knobs_read_back_out_of_the_constant() {
    let parsed = knobs(narrate_data::REF_LOUDNESS);
    assert_eq!(parsed.len(), 3, "exactly three pairs: {parsed:?}");
    assert_eq!(
        knob(narrate_data::REF_LOUDNESS, "I"),
        -16.0,
        "integrated loudness"
    );
    assert_eq!(
        knob(narrate_data::REF_LOUDNESS, "TP"),
        -1.5,
        "true peak ceiling"
    );
    assert_eq!(
        knob(narrate_data::REF_LOUDNESS, "LRA"),
        7.0,
        "loudness range"
    );

    let spelled = row_for("P.eng.refLoudness").spelled;
    assert!(spelled.contains("I -16"), "{spelled}");
    assert!(spelled.contains("TP -1.5"), "{spelled}");
    assert!(spelled.contains("LRA 7"), "{spelled}");
    // In the filter's order: the row is generated from the string.
    assert_eq!(
        spelled,
        parsed
            .iter()
            .map(|(key, value)| format!("{key} {value}"))
            .collect::<Vec<_>>()
            .join(", "),
        "the row is the filter, respaced"
    );
}

#[test]
fn p_eng_refloudness_s3_two_decibels_quieter_than_the_mix_and_a_tighter_range() {
    let reference = narrate_data::REF_LOUDNESS;
    let mix = produce_render::LOUDNORM;
    assert_ne!(reference, mix, "two targets, two rules");

    // 2 dB under the mix leaves it headroom to bring the narration up without leaning on the limiter.
    assert_eq!(knob(reference, "I"), -16.0);
    assert_eq!(knob(mix, "I"), -14.0);
    assert_eq!(
        knob(mix, "I") - knob(reference, "I"),
        2.0,
        "the reference sits exactly 2 dB under the mix's integrated target"
    );

    // Same true-peak ceiling, so neither clips however the material is later turned up.
    assert_eq!(
        knob(reference, "TP"),
        knob(mix, "TP"),
        "identical peak headroom"
    );
    assert_eq!(knob(reference, "TP"), -1.5);

    // Four units tighter: one steady voice tells the model "one speaker".
    assert_eq!(knob(reference, "LRA"), 7.0);
    assert_eq!(knob(mix, "LRA"), 11.0);
    assert_eq!(
        knob(mix, "LRA") - knob(reference, "LRA"),
        4.0,
        "the reference's range is 4 units tighter than the mix's"
    );

    assert_eq!(row_for("P.eng.loudness").from, "produce_render::LOUDNORM");
    assert_eq!(
        row_for("P.eng.refLoudness").from,
        "narrate_data::REF_LOUDNESS"
    );
    assert_ne!(
        row_for("P.eng.loudness").from,
        row_for("P.eng.refLoudness").from,
        "two loudness targets, two owners"
    );
}

#[test]
fn p_eng_refloudness_s4_no_rate_work_in_the_filter() {
    // The mix resamples first; the reference does not: loudnorm works at 192 kHz, and a WAV at that rate gets the
    // extensible header the audio server refuses, so the rate is pinned separately.
    assert!(
        !narrate_data::REF_LOUDNESS.contains("aresample"),
        "the reference filter leaves the rate alone: {}",
        narrate_data::REF_LOUDNESS
    );
    assert!(
        produce_render::LOUDNORM.contains("aresample"),
        "the mix's filter does its own resample: {}",
        produce_render::LOUDNORM
    );

    assert_eq!(narrate_data::REF_SAMPLE_RATE, "48000");
    assert!(
        narrate_data::REF_SAMPLE_RATE.parse::<f64>().unwrap() < 192_000.0,
        "pinned well under loudnorm's internal rate"
    );

    let rate_row = row_for("P.eng.refSampleRate");
    let loud_row = row_for("P.eng.refLoudness");
    assert!(
        rate_row.from.starts_with("narrate_data::"),
        "{}",
        rate_row.from
    );
    assert!(
        loud_row.from.starts_with("narrate_data::"),
        "{}",
        loud_row.from
    );
    assert_ne!(rate_row.id, loud_row.id, "different rows");
    assert_ne!(rate_row.from, loud_row.from, "different constants");
}

#[test]
fn p_eng_refloudness_s5_neighbours_by_home_not_by_number() {
    // The clip limiter caps peaks rather than aiming at an integrated level: none of the three knobs.
    let limiter = row_for("P.eng.clipLimiter");
    assert_eq!(limiter.from, "produce_render::LIMITER");
    assert!(
        produce_render::LIMITER.contains("alimiter") || produce_render::LIMITER.contains("limit="),
        "a limiter control: {}",
        produce_render::LIMITER
    );
    assert!(
        knobs(produce_render::LIMITER).is_empty(),
        "the limiter sets no loudnorm knobs, so it cannot be confused with a loudness target: {:?}",
        knobs(produce_render::LIMITER)
    );
    assert_ne!(
        limiter.from,
        row_for("P.eng.refLoudness").from,
        "different homes"
    );
    assert_ne!(
        limiter.from,
        row_for("P.eng.loudness").from,
        "and different from the mix's"
    );

    // The two sample rates: transcription quality versus clone quality.
    let asr_rate = row_for("P.eng.asrSampleRate");
    let ref_rate = row_for("P.eng.refSampleRate");
    assert_eq!(asr_rate.from, "transcribe::SAMPLE_RATE");
    assert_eq!(ref_rate.from, "narrate_data::REF_SAMPLE_RATE");
    assert_ne!(asr_rate.from, ref_rate.from, "two rates, two owners");
    assert!(
        narrate_data::REF_SAMPLE_RATE.parse::<f64>().unwrap() > transcribe::SAMPLE_RATE as f64,
        "the reference is written well above transcription quality"
    );

    assert_ne!(
        row_for("P.eng.refLoudness").id,
        row_for("P.eng.loudness").id,
        "reference levelling and the final mix are separate ledger items"
    );
    assert_eq!(row_for("P.eng.refLoudness").id, "P.eng.refLoudness");
    assert_eq!(row_for("P.eng.loudness").id, "P.eng.loudness");
}
