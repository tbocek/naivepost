//! 05 F2.5 S6a (new): the Cut preview plays a quiet recording louder, as far as its loudest peak allows.

use naivepost::preview_level::{self, Level};
use naivepost::wave_build;

#[test]
fn f2_5_s6a_a_quiet_recording_is_played_louder() {
    // Speech near 6 of 255 with one louder moment (10-htlc: mean -39 dB).
    let mut quiet = vec![6u8; 990];
    quiet.extend([0u8; 9]);
    quiet.push(40);
    let gain = wave_build::preview_gain(&quiet);
    // The speech, not the one peak, is what is brought to the level: 6 of 255 to 0.3 of full scale.
    let wanted = wave_build::PREVIEW_LEVEL * 255.0 / 6.0;
    assert!((gain - wanted).abs() < 0.5, "{gain} against {wanted}");

    // Two recordings at one speech level are raised alike, whatever their loudest moment was.
    let mut other = vec![6u8; 990];
    other.extend([0u8; 9]);
    other.push(47);
    assert!((wave_build::preview_gain(&other) - gain).abs() < 1e-9);

    // A recording at a normal level, and one that holds nothing, are played as they are.
    assert_eq!(wave_build::preview_gain(&[210u8; 100]), 1.0);
    assert_eq!(wave_build::preview_gain(&[0u8; 100]), 1.0);
    assert_eq!(wave_build::preview_gain(&[]), 1.0);
}

#[test]
fn f2_5_s6a_each_second_takes_the_gain_of_its_own_recording() {
    let levels = [
        Level {
            from: 0.0,
            to: 77.0,
            gain: 4.0,
        },
        Level {
            from: 81.0,
            to: 281.0,
            gain: 2.5,
        },
        Level {
            from: 280.0,
            to: 300.0,
            gain: 1.0,
        },
    ];
    assert_eq!(preview_level::gain_in(&levels, 10.0), 4.0);
    assert_eq!(
        preview_level::gain_in(&levels, 79.0),
        1.0,
        "between two recordings nothing is raised"
    );
    assert_eq!(preview_level::gain_in(&levels, 100.0), 2.5);
    assert_eq!(
        preview_level::gain_in(&levels, 280.5),
        1.0,
        "where two overlap, the one that started last"
    );
    assert_eq!(preview_level::gain_in(&[], 5.0), 1.0);
}
