//! 04 F1.11 (new) "on the recording's own level": the envelope a cut edge or a silence is read from is raised
//! to the recording's own loud level first, so a quiet recording is judged like a loud one.

use naivepost::wave_build;

/// 5 ms of a tone at `amp`, `buckets` times.
fn tone(amp: i16, buckets: usize) -> Vec<i16> {
    (0..buckets * wave_build::SAMPLES_PER_BUCKET)
        .map(|i| if i % 2 == 0 { amp } else { -amp })
        .collect()
}

#[test]
fn f1_11_a_quiet_recording_is_read_on_its_own_level() {
    // 10-htlc: speech peaking near 800 of 32767, its tails near 150, digital silence between.
    let mut quiet = tone(800, 100);
    quiet.extend(tone(150, 20));
    quiet.extend(tone(0, 100));
    let raw = wave_build::peaks_from_s16(&quiet);
    assert!(
        raw[0] <= 6 && raw[110] <= 1,
        "as stored, speech is 6 of 255 and its tail 1: {:?}",
        &raw[..3]
    );
    let levelled = wave_build::levelled_peaks_from_s16(&quiet);
    assert!(
        (199..=200).contains(&levelled[0]),
        "the loud level lands on the target: {}",
        levelled[0]
    );
    assert!(
        levelled[110] >= 30,
        "the tail is told from silence: {}",
        levelled[110]
    );
    assert_eq!(levelled[150], 0, "silence stays silence");

    // A recording already loud is left exactly as it is.
    let mut loud = tone(30000, 100);
    loud.extend(tone(0, 100));
    assert_eq!(
        wave_build::levelled_peaks_from_s16(&loud),
        wave_build::peaks_from_s16(&loud)
    );
    assert_eq!(wave_build::levelled_peaks(&[230, 0, 10]), vec![230, 0, 10]);

    // From stored bytes the same level is reached, only coarser.
    let from_bytes = wave_build::levelled_peaks(&raw);
    assert!(
        from_bytes[0] >= 190 && from_bytes[150] == 0,
        "{:?}",
        &from_bytes[..3]
    );
}

#[test]
fn f1_11_the_level_is_what_is_said_not_the_room() {
    // Mostly silence with a little speech: measured by the speech, not by the 98th percentile of nothing.
    let mut sparse = tone(0, 1000);
    sparse.extend(tone(4000, 5));
    let levelled = wave_build::levelled_peaks_from_s16(&sparse);
    assert!(levelled[1002] >= 200 && levelled[0] == 0);
    // And a recording of the room alone is not raised without end.
    assert!(wave_build::level_gain(&[3, 2, 3, 2]) <= wave_build::LEVEL_GAIN_MAX);
    assert_eq!(wave_build::level_gain(&[]), 1.0);
}
