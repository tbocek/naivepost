//! 05 F2.14 S2b: the breath after a full stop ends where a voice comes back, read off the recording's envelope.

use naivepost::edges::{AlignedWord, Edges};
use naivepost::wave::Wave;

const HZ: f64 = 200.0;

/// A recording at 200 Hz: a word (peak 200) from 1.0 to 1.5 s, then `after` from 1.5 s, over a room of 4.
fn recording(after: &[(f64, f64, u8)]) -> Edges {
    let mut peaks = vec![4u8; (4.0 * HZ) as usize];
    peaks[(1.0 * HZ) as usize..(1.5 * HZ) as usize].fill(200);
    for &(from, to, level) in after {
        peaks[(from * HZ) as usize..(to * HZ) as usize].fill(level);
    }
    Edges::new(
        Wave {
            hz: HZ,
            chans: vec![peaks],
        },
        0.0,
    )
}

fn word() -> AlignedWord {
    AlignedWord {
        word: String::new(),
        s: 1.0,
        e: 1.5,
    }
}

#[test]
fn a_voice_after_the_word_ends_the_breath_at_its_onset() {
    // A mumble 14 dB under the word (200 → 40), rising out of the room (4, its line at 12) through 20 first.
    let edges = recording(&[(1.70, 1.72, 20), (1.72, 2.0, 40)]);
    assert!((edges.quiet_until(&word(), 1.5, 2.0) - 1.70).abs() < 1e-9);
}

#[test]
fn breathing_and_the_room_stay_in_the_breath() {
    // A breath 26 dB under the word (200 → 10) is no voice: the breath runs to its limit.
    let edges = recording(&[(1.6, 1.9, 10)]);
    assert!((edges.quiet_until(&word(), 1.5, 2.0) - 2.0).abs() < 1e-9);
    // Silence throughout.
    assert!((recording(&[]).quiet_until(&word(), 1.5, 2.0) - 2.0).abs() < 1e-9);
}

#[test]
fn one_bucket_is_not_a_voice() {
    let edges = recording(&[(1.80, 1.805, 120)]);
    assert!((edges.quiet_until(&word(), 1.5, 2.0) - 2.0).abs() < 1e-9);
}

#[test]
fn outside_the_recording_nothing_is_waited_for() {
    assert!((recording(&[]).quiet_until(&word(), 9.0, 9.5) - 9.0).abs() < 1e-9);
}
